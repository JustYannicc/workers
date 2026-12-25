//! Real checkouts with a bare repository as the remote, and a stand-in for the
//! other workers. The remote has the address of a host all the same: a script
//! takes the place of `ssh` and answers from a folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;

use super::wire::{Next, Seen, Stop, StopCode};
use super::*;

mod hosts;
mod steps;
mod stops;
mod surface;
mod untouched;

/// A git that means the same on every machine, as the worker's does in a test.
pub(super) fn command(dir: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    git.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    git
}

/// Runs git the way a person would, and gives what it says.
pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    let output = command(dir, args).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

pub(super) fn write(dir: &Path, name: &str, content: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

pub(super) fn script(path: &Path, lines: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{lines}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

type Answer = Box<dyn Fn(&Value) -> Result<Value, Error> + Send + Sync>;

/// The other workers. One nobody set up doesn't run.
#[derive(Default)]
pub(super) struct Others {
    answers: Mutex<HashMap<&'static str, Answer>>,
    calls: Mutex<Vec<(String, Value)>>,
}

impl Others {
    pub fn on(
        &self,
        function: &'static str,
        answer: impl Fn(&Value) -> Result<Value, Error> + Send + Sync + 'static,
    ) {
        self.answers
            .lock()
            .unwrap()
            .insert(function, Box::new(answer));
    }

    /// What `function` was called with, in order.
    pub fn asked(&self, function: &str) -> Vec<Value> {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter(|(called, _)| called == function)
            .map(|(_, payload)| payload.clone())
            .collect()
    }

    /// The `github` worker with these pull requests, and one more once one is
    /// opened.
    pub fn github(&self, pull_requests: Value) {
        self.on("github::exec", move |_| {
            Ok(json!({ "exit_code": 0, "stdout": pull_requests.to_string(), "stderr": "" }))
        });
        self.on("github::pr::create", |_| {
            Ok(json!({ "output": "https://github.com/acme/shop/pull/7" }))
        });
    }
}

#[async_trait]
impl Workers for Others {
    async fn call(&self, function: &str, payload: Value, _: Duration) -> Result<Value, Error> {
        self.calls
            .lock()
            .unwrap()
            .push((function.to_string(), payload.clone()));
        match self.answers.lock().unwrap().get(function) {
            Some(answer) => answer(&payload),
            None => Err(remote_error("function_not_found", "no such function")),
        }
    }
}

pub(super) fn remote_error(code: &str, message: &str) -> Error {
    Error::Remote {
        code: code.to_string(),
        message: message.to_string(),
        stacktrace: None,
    }
}

/// Everything observers were told.
#[derive(Default)]
pub(super) struct Told(Mutex<Vec<Value>>);

impl Told {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }
}

#[async_trait]
impl Listener for Told {
    async fn changed(&self, status: &PublishStatus) {
        let event = serde_json::to_value(status).unwrap();
        self.0.lock().unwrap().push(event);
    }
}

pub(super) struct World {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    /// A clone of `acme/shop` on `feat/x`, with nothing changed.
    pub shop: PathBuf,
    pub others: Arc<Others>,
    pub told: Arc<Told>,
    pub publisher: Publisher,
}

impl World {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let at = root.join("hosts").display().to_string();
        script(
            &root.join("ssh.sh"),
            &format!(
                "for last; do :; done\ncd '{at}' || exit 1\n\
                 exec sh -c \"$(printf '%s' \"$last\" | sed \"s# '/# '#\")\""
            ),
        );
        let (others, told) = (Arc::new(Others::default()), Arc::new(Told::default()));
        let world = Self {
            _tmp: tmp,
            shop: root.join("shop"),
            publisher: Publisher::new(others.clone(), told.clone()),
            root,
            others,
            told,
        };
        world.bare("acme/shop");
        world.clone_of("git@github.com:acme/shop.git");
        world
    }

    /// The bare repository `scope` on every host.
    pub fn bare(&self, scope: &str) -> PathBuf {
        let bare = self.root.join("hosts").join(format!("{scope}.git"));
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "--quiet", "--bare", "-b", "main"]);
        bare
    }

    pub fn hosted(&self, scope: &str) -> PathBuf {
        self.root.join("hosts").join(format!("{scope}.git"))
    }

    fn clone_of(&self, address: &str) {
        let shop = &self.shop;
        std::fs::create_dir(shop).unwrap();
        git(shop, &["init", "--quiet", "-b", "main"]);
        let ssh = self.root.join("ssh.sh").display().to_string();
        for (key, value) in [
            ("core.sshCommand", ssh.as_str()),
            ("ssh.variant", "ssh"),
            ("user.name", "Mona"),
            ("user.email", "mona@example.invalid"),
            ("commit.gpgsign", "false"),
        ] {
            git(shop, &["config", key, value]);
        }
        git(shop, &["remote", "add", "origin", address]);
        write(shop, "a.txt", "one\n");
        git(shop, &["add", "a.txt"]);
        git(shop, &["commit", "--quiet", "-m", "one"]);
        git(shop, &["push", "--quiet", "-u", "origin", "main"]);
        git(shop, &["remote", "set-head", "origin", "main"]);
        git(shop, &["switch", "--quiet", "-c", "feat/x"]);
        self.pushed_before("origin");
    }

    /// As if this worker had pushed to `remote` before.
    pub fn pushed_before(&self, remote: &str) {
        let shop = &self.shop;
        let to = git(shop, &["remote", "get-url", "--push", remote]);
        let to = address::Address::read(&to).shown;
        git(shop, &["config", &settings::pushed_to(remote), &to]);
    }

    /// What is staged, and what of it differs from the last commit.
    pub fn index(&self) -> (String, String) {
        (
            git(&self.shop, &["ls-files", "--stage"]),
            git(&self.shop, &["diff", "--cached"]),
        )
    }

    /// Somebody else commits to `branch` on `acme/shop`.
    pub fn ada_pushes(&self, branch: &str, file: &str) {
        let hers = self.root.join(format!("hers-{file}"));
        let from = self.hosted("acme/shop").display().to_string();
        git(
            &self.root,
            &["clone", "--quiet", &from, hers.to_str().unwrap()],
        );
        git(&hers, &["config", "user.name", "Ada"]);
        git(&hers, &["config", "user.email", "ada@example.invalid"]);
        git(&hers, &["config", "commit.gpgsign", "false"]);
        let there = git(&hers, &["branch", "--remotes", "--format=%(refname:short)"]);
        if there.lines().any(|name| name == format!("origin/{branch}")) {
            git(&hers, &["switch", "--quiet", branch]);
        } else {
            git(&hers, &["switch", "--quiet", "-c", branch]);
        }
        write(&hers, file, "hers\n");
        git(&hers, &["add", file]);
        git(&hers, &["commit", "--quiet", "-m", "from Ada"]);
        git(&hers, &["push", "--quiet", "origin", branch]);
    }

    pub async fn next(&self) -> NextResponse {
        self.next_in(&self.shop).await
    }

    pub async fn next_in(&self, dir: &Path) -> NextResponse {
        let req = NextRequest {
            path: dir.display().to_string(),
            fs_scope: None,
        };
        self.publisher.next(cfg(), req).await.unwrap()
    }

    /// What the button sends: what was seen, and a message.
    pub async fn request(&self) -> PublishRequest {
        self.request_in(&self.shop).await
    }

    pub async fn request_in(&self, dir: &Path) -> PublishRequest {
        let seen = self.next_in(dir).await;
        PublishRequest {
            path: dir.display().to_string(),
            seen: Some(Seen {
                branch: seen.branch,
                head: seen.head,
                fingerprint: seen.changes.fingerprint,
                address: seen.remote.map(|remote| remote.address),
                opens_into: seen.opens_into,
            }),
            steps: None,
            files: None,
            message: Some("feat: totals with tax".to_string()),
            title: Some("Totals with tax".to_string()),
            body: Some("They are right now.".to_string()),
            new_branch: None,
            allow: Vec::new(),
            session_id: None,
            fallback_model: None,
            fs_scope: None,
        }
    }

    pub async fn start(&self, req: PublishRequest) -> String {
        self.publisher.publish(cfg(), req, false).await.unwrap().id
    }

    pub async fn run(&self, req: PublishRequest) -> PublishStatus {
        let id = self.start(req).await;
        self.end_of(&id).await
    }

    pub async fn end_of(&self, id: &str) -> PublishStatus {
        for _ in 0..3_000 {
            let status = self.publisher.runs.by_id(id).unwrap();
            if status.state != State::Running {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the run doesn't end");
    }

    pub fn head(&self) -> String {
        git(&self.shop, &["rev-parse", "HEAD"])
    }

    /// Commits what is there by hand.
    pub fn commits(&self, message: &str) {
        git(&self.shop, &["add", "--all"]);
        git(&self.shop, &["commit", "--quiet", "-m", message]);
    }

    /// The commit `branch` has on `scope`, if it is there.
    pub fn there(&self, scope: &str, branch: &str) -> Option<String> {
        let name = format!("refs/heads/{branch}");
        let list = git(
            &self.hosted(scope),
            &["for-each-ref", "--format=%(objectname)", &name],
        );
        (!list.is_empty()).then_some(list)
    }
}

pub(super) fn cfg() -> Arc<ShellConfig> {
    Arc::new(ShellConfig::default())
}

pub(super) fn codes(stops: &[Stop]) -> Vec<StopCode> {
    stops.iter().map(|stop| stop.code).collect()
}

/// Lines of a script that wait for a file, but not for ever.
pub(super) fn until(file: &Path) -> String {
    format!(
        "i=0; while [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done",
        file.display()
    )
}

/// The stop a run ended with.
pub(super) fn stop_of(status: &PublishStatus) -> &Stop {
    status.stop.as_ref().unwrap_or_else(|| panic!("{status:?}"))
}
