//! Which process a conversation's session is: the one that Claude Code's service
//! notes for it in `daemon/roster.json`, read anew for each connection. Not its
//! children, and not the service: a hook or a command of a project is another
//! process.
//!
//! Claude Code doesn't document that file. Whatever is missing in it, or is not
//! as in 2.1.357, lets nobody in.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iii_chat_tools::door::Expected;
use iii_connection_owner::Process;
use serde_json::Value;

/// How long a connection waits for a session that is just starting: it connects
/// before `claude --bg` has said its id.
const START_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });
/// How long it waits for the service to note a session that has started: on a
/// busy computer the note comes late.
const NOTED_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
const PAUSE: Duration = Duration::from_millis(50);

#[derive(Clone)]
pub(super) struct Session(Arc<Mutex<Known>>);

#[derive(Clone)]
struct Known {
    /// Claude Code is being started: its id is still to come.
    starting: bool,
    /// The folder whose service runs the background session, and its id.
    session: Option<(PathBuf, String)>,
    program: PathBuf,
}

impl Session {
    pub(super) fn starting(program: PathBuf) -> Self {
        Self(Arc::new(Mutex::new(Known {
            starting: true,
            session: None,
            program,
        })))
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn starts(&self, folder: &Path, bg: &str) {
        self.known().session = Some((folder.to_path_buf(), bg.to_string()));
    }

    pub(super) fn started(&self) {
        self.known().starting = false;
    }

    /// For the door: exactly this session's process, once it is known.
    pub(super) fn expected(&self) -> Expected {
        let session = self.clone();
        Arc::new(move || {
            let session = session.clone();
            Box::pin(async move { session.process().await.into_iter().collect() })
        })
    }

    async fn process(&self) -> Option<Process> {
        let since = Instant::now();
        loop {
            let known = self.known().clone();
            let noted = known.session.and_then(|(folder, bg)| noted(&folder, &bg));
            if let Some(process) = noted {
                return is_the_program(&process, &known.program).then_some(process);
            }
            let within = if known.starting {
                START_WITHIN
            } else {
                NOTED_WITHIN
            };
            if since.elapsed() >= within {
                return None;
            }
            tokio::time::sleep(PAUSE).await;
        }
    }
}

/// The process the service of `folder` noted for the background session `bg`, if
/// it still runs: by its number and its start.
fn noted(folder: &Path, bg: &str) -> Option<Process> {
    let roster = fs::read(folder.join("daemon/roster.json")).ok()?;
    let roster: Value = serde_json::from_slice(&roster).ok()?;
    let worker = &roster["workers"][bg];
    let pid = worker["replPid"].as_u64()?;
    let started = worker["replProcStart"].as_str()?;
    let process = Process::now(u32::try_from(pid).ok()?)?;
    process.started.is_said_as(started).then_some(process)
}

/// One more check, which says little by itself: anybody can start the same
/// program. Where Claude Code's command is a script that starts the program,
/// there is nothing to compare.
fn is_the_program(process: &Process, program: &Path) -> bool {
    let mut start = [0u8; 2];
    let script = fs::File::open(program)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| &start == b"#!");
    script || process.runs(program)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use serde_json::json;

    use super::*;

    fn me() -> Process {
        Process::now(std::process::id()).unwrap()
    }

    /// This process's start as `/proc` has it.
    fn my_start() -> String {
        let stat = fs::read_to_string("/proc/self/stat").unwrap();
        let fields = stat.rsplit_once(')').unwrap().1;
        fields.split_whitespace().nth(19).unwrap().to_string()
    }

    fn note(folder: &Path, workers: Value) {
        fs::create_dir_all(folder.join("daemon")).unwrap();
        let roster = json!({ "supervisorPid": 1, "workers": workers }).to_string();
        fs::write(folder.join("daemon/roster.json"), roster).unwrap();
    }

    fn started(folder: &Path, program: PathBuf) -> Session {
        let session = Session::starting(program);
        session.starts(folder, "ab12");
        session.started();
        session
    }

    #[tokio::test]
    async fn only_the_process_the_service_noted_is_the_session() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let own = std::env::current_exe().unwrap();
        let session = started(folder, own.clone());
        assert_eq!(session.process().await, None, "no roster");
        let (pid, start) = (std::process::id(), my_start());
        for (what, workers) in [
            (
                "another session",
                json!({ "ff00": { "replPid": pid, "replProcStart": start } }),
            ),
            ("no start", json!({ "ab12": { "replPid": pid } })),
            (
                "an earlier one",
                json!({ "ab12": { "replPid": pid, "replProcStart": "1" } }),
            ),
            (
                "its host",
                json!({ "ab12": { "pid": pid, "procStart": start } }),
            ),
            ("words", json!("x")),
        ] {
            note(folder, workers);
            assert_eq!(session.process().await, None, "{what}");
        }
        let right = json!({ "ab12": { "replPid": pid, "replProcStart": start } });
        note(folder, right);
        assert_eq!(session.process().await, Some(me()));
        let other = started(folder, "/bin/sh".into());
        assert_eq!(other.process().await, None, "another program");
        let script = folder.join("claude");
        fs::write(&script, "#!/bin/sh\n").unwrap();
        assert_eq!(started(folder, script).process().await, Some(me()));
    }

    // Prevents: a session refused because it connects before `claude --bg` said
    // which one it is, or before the service noted it.
    #[tokio::test]
    async fn a_session_that_just_starts_is_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let session = Session::starting(std::env::current_exe().unwrap());
        let later = async {
            tokio::time::sleep(NOTED_WITHIN + Duration::from_millis(300)).await;
            session.starts(folder.path(), "ab12");
            session.started();
            tokio::time::sleep(Duration::from_millis(200)).await;
            let process = json!({ "replPid": std::process::id(), "replProcStart": my_start() });
            note(folder.path(), json!({ "ab12": process }));
        };
        assert_eq!(tokio::join!(session.process(), later).0, Some(me()));
    }
}
