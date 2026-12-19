//! `egress-run` lines that run in place, as Compose starts them (`sh -c <wrapped line>`): the
//! wrap's `exec` puts the launcher where Compose's shell was, so the worker ends at the same depth
//! as without the wrap; `--unrouted` runs without any assignments file or worker name, and is
//! refused (exit 78, recorded for `assignments::list`) when the file has an assignment for its
//! worker other than one listing it in `egress.unroutable`, or when the file its wrap names is
//! there and cannot be read; a routed worker's launcher waits for a file that records the routes'
//! state folder it finds.
//!
//! The tests that show a fix print `netns-run-check: <what>` as they reach the check that decides
//! it, and `netns-run-passed: <name>` at their end, for the CI proof that runs them against the
//! launcher before the fix too.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use tailscale::launcher::wrap::{wrap_own_run_line, wrap_run_line, wrap_unrouted_run_line};

const LAUNCHER: &str = env!("CARGO_BIN_EXE_tailscale");

/// The unrouted wrap, taking the assignments file whether it names it (as it does now) or not
/// (as it did before): the CI proof builds this file against the launcher before the fix too.
trait UnroutedWrap<Form> {
    fn wrap(self, launcher: &str, assignments: &Path, line: &str) -> String;
}
enum NamesTheFile {}
enum GuessesIt {}
impl<F: Fn(&str, &Path, &str) -> String> UnroutedWrap<NamesTheFile> for F {
    fn wrap(self, launcher: &str, assignments: &Path, line: &str) -> String {
        self(launcher, assignments, line)
    }
}
impl<F: Fn(&str, &str) -> String> UnroutedWrap<GuessesIt> for F {
    fn wrap(self, launcher: &str, _: &Path, line: &str) -> String {
        self(launcher, line)
    }
}
fn unrouted_wrap(assignments: &Path, line: &str) -> String {
    wrap_unrouted_run_line.wrap(LAUNCHER, assignments, line)
}

/// A path where no file is.
fn nowhere() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "ts-nowhere-{}/egress-assignments.json",
        std::process::id()
    ))
}

/// Runs `line` as Compose does, with nothing of the egress setup in its environment, and returns
/// the pid Compose started and what the line printed.
fn as_compose(line: &str) -> (u32, String, Option<i32>) {
    let child = Command::new("/bin/sh")
        .arg("-c")
        .arg(line)
        .env_remove("III_WORKER_NAME")
        .env_remove("III_TAILSCALE_EGRESS_ASSIGNMENTS")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let output = child.wait_with_output().unwrap();
    (
        pid,
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
        output.status.code(),
    )
}

#[test]
fn a_wrapped_line_run_in_place_is_where_compose_started_it() {
    // The run line prints its shell's pid: with the wrap's exec and the launcher's, that shell
    // is the very process Compose started, as `sh -c '<run line>'` alone would be.
    for wrapped in [
        unrouted_wrap(&nowhere(), "echo $$; exit 7"),
        wrap_own_run_line(LAUNCHER, "echo $$; exit 7"),
    ] {
        let (pid, out, code) = as_compose(&wrapped);
        assert_eq!(out.trim(), pid.to_string(), "{wrapped}");
        assert_eq!(code, Some(7), "{wrapped}");
    }
}

#[test]
fn an_unrouted_line_needs_no_assignments_file_or_worker_name() {
    let line = unrouted_wrap(&nowhere(), "echo started");
    let (_, out, code) = as_compose(&line);
    assert_eq!((out.trim(), code), ("started", Some(0)), "{line}");
    // Without it, the same line is refused at once for want of the file.
    let (_, out, code) = as_compose(&format!("exec '{LAUNCHER}' egress-run -- 'echo started'"));
    assert_eq!(code, Some(64), "{out}");
    assert!(!out.contains("started\n"), "{out}");
}

/// An assignments file, as the tailscale worker writes it, that routes `scraper` and nobody else.
fn routing_scraper(name: &str) -> std::path::PathBuf {
    use tailscale::egress::assignments::file::{self, AssignmentsFile};
    let dir = std::env::temp_dir().join(format!("ts-unrouted-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("egress-assignments.json");
    let parsed: AssignmentsFile = serde_json::from_value(serde_json::json!({
        "written_at": 1,
        "state_root": dir,
        "routes": { "home": { "socks5_port": 1055, "http_port": 1056 } },
        "assignments": { "scraper": { "route": "home" } }
    }))
    .unwrap();
    file::write(&path, &parsed).unwrap();
    path
}

/// Runs the unrouted wrap of `echo started` as Compose does, as worker `worker`, with
/// `--assignments <file>` given to the launcher.
fn unrouted_as(worker: &str, assignments: &std::path::Path) -> (String, Option<i32>) {
    run_as(
        worker,
        &format!(
            "exec '{LAUNCHER}' egress-run --unrouted --assignments '{}' -- 'echo started'",
            assignments.display()
        ),
        &[],
    )
}

/// Runs `line` as Compose does, as worker `worker`, with `env` set.
fn run_as(worker: &str, line: &str, env: &[(&str, &str)]) -> (String, Option<i32>) {
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(line)
        .env("III_WORKER_NAME", worker)
        .env_remove("III_TAILSCALE_EGRESS_ASSIGNMENTS")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
        output.status.code(),
    )
}

#[test]
fn an_unrouted_line_whose_worker_the_file_routes_is_refused_and_recorded() {
    use tailscale::egress::assignments::traffic;
    let path = routing_scraper("refused");
    let (out, code) = unrouted_as("scraper", &path);
    assert_eq!(code, Some(78), "{out}");
    assert!(!out.contains("started\n"), "it ran: {out}");
    assert!(
        out.contains("--unrouted") && out.contains("egress route `home`"),
        "the conflict is named: {out}"
    );
    let recorded = traffic::refusal(&path, "scraper").expect("the refusal is recorded");
    assert!(recorded.contains("--unrouted"), "{recorded}");
    assert_eq!(traffic::running(&path, "scraper"), None);

    // A worker the file does not route runs in place; the routed one, once unassigned, runs
    // and clears its refusal.
    let (out, code) = unrouted_as("cache", &path);
    assert_eq!((out.trim(), code), ("started", Some(0)));
    let mut unassigned = tailscale::egress::assignments::file::read(&path)
        .unwrap()
        .unwrap();
    unassigned.assignments.clear();
    tailscale::egress::assignments::file::write(&path, &unassigned).unwrap();
    let (out, code) = unrouted_as("scraper", &path);
    assert_eq!((out.trim(), code), ("started", Some(0)));
    assert_eq!(traffic::refusal(&path, "scraper"), None);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// Writes `json` as the tailscale worker writes the file (this user's, mode `0600`) into a folder
/// of its own named for `name`, and returns its path.
fn written(name: &str, json: &serde_json::Value) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ts-in-place-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("egress-assignments.json");
    rewrite(&path, json);
    path
}

/// Replaces the file at `path` with `json` in one step, as the tailscale worker does.
fn rewrite(path: &Path, json: &serde_json::Value) {
    use std::os::unix::fs::PermissionsExt;
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, json.to_string()).unwrap();
    std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::rename(&temp, path).unwrap();
}

#[test]
fn an_unrouted_line_whose_assignment_cannot_be_followed_is_refused_unless_it_is_unroutable() {
    use tailscale::egress::assignments::traffic;
    let path = written(
        "unfollowable",
        &serde_json::json!({
            "written_at": 1,
            "state_root": "/state",
            "routes": { "home": { "socks5_port": 1055, "http_port": 1056 } },
            "assignments": {
                "scraper": { "route": "home",
                             "error": "egress.assignments.scraper: egress route `home` is held back: its port 1055 is still kept",
                             "error_kind": "held_back" },
                "mailer": { "route": "gone",
                            "error": "egress.assignments.mailer: egress route `gone` does not exist",
                            "error_kind": "no_such_route" },
                "cache": { "route": "home",
                           "error": "egress.assignments.cache: `cache` is listed in egress.unroutable (serves loopback); it cannot be routed",
                           "error_kind": "unroutable" },
                "older": { "route": "home",
                           "error": "egress.assignments.older: `older` is listed in egress.unroutable (serves loopback); it cannot be routed" }
            }
        }),
    );
    // A held-back route: a worker that would run straight out if started.
    let (out, code) = unrouted_as("scraper", &path);
    println!("netns-run-check: unrouted-unfollowable");
    assert_eq!(code, Some(78), "a held-back route: {out}");
    assert!(!out.contains("started\n"), "it ran: {out}");
    assert!(
        out.contains("cannot be followed") && out.contains("is held back"),
        "{out}"
    );
    let recorded = traffic::refusal(&path, "scraper").expect("the refusal is recorded");
    assert!(recorded.contains("--unrouted"), "{recorded}");
    // A removed route, and an error written before its kind was: refused alike.
    for worker in ["mailer", "older"] {
        let (out, code) = unrouted_as(worker, &path);
        assert_eq!(code, Some(78), "{worker}: {out}");
        assert!(!out.contains("started\n"), "{worker} ran: {out}");
    }
    // Listed in egress.unroutable, by its kind: the pairing --unrouted is for.
    let (out, code) = unrouted_as("cache", &path);
    assert_eq!((out.trim(), code), ("started", Some(0)));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!(
        "netns-run-passed: an_unrouted_line_whose_assignment_cannot_be_followed_is_refused_unless_it_is_unroutable"
    );
}

#[test]
fn the_unrouted_wrap_names_the_file_the_routed_wraps_name() {
    let path = routing_scraper("wrap");
    let named = format!("--assignments '{}'", path.display());
    let routed = wrap_run_line(LAUNCHER, &path, &[], "echo started");
    let unrouted = unrouted_wrap(&path, "echo started");
    println!("netns-run-check: unrouted-wrap-file");
    assert!(routed.contains(&named), "{routed}");
    assert!(
        unrouted.contains(&named),
        "the unrouted wrap names no file, and its launcher guesses one: {unrouted}"
    );
    // The guess would find nothing: the file the wrap names routes the worker, and refuses it.
    let decoy = nowhere();
    let (out, code) = run_as(
        "scraper",
        &unrouted,
        &[("III_TAILSCALE_EGRESS_ASSIGNMENTS", decoy.to_str().unwrap())],
    );
    assert_eq!(code, Some(78), "{out}");
    assert!(!out.contains("started\n"), "it ran: {out}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!("netns-run-passed: the_unrouted_wrap_names_the_file_the_routed_wraps_name");
}

#[test]
fn an_unrouted_launcher_refuses_a_file_it_cannot_read_at_the_path_it_was_given() {
    use std::os::unix::fs::PermissionsExt;
    let path = routing_scraper("unreadable");
    let dir = path.parent().unwrap().to_path_buf();
    let good = std::fs::read_to_string(&path).unwrap();
    let damaged = dir.join("damaged.json");
    std::fs::write(&damaged, "{ not json").unwrap();
    std::fs::set_permissions(&damaged, std::fs::Permissions::from_mode(0o600)).unwrap();
    let open = dir.join("open.json");
    std::fs::write(&open, &good).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.join("link.json");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    println!("netns-run-check: unrouted-explicit-file");
    for (case, file) in [
        ("damaged", &damaged),
        ("mode 0644", &open),
        ("a symlink", &link),
    ] {
        let (out, code) = unrouted_as("cache", file);
        assert_eq!(code, Some(78), "{case}: {out}");
        assert!(!out.contains("started\n"), "{case}: it ran: {out}");
        assert!(out.contains("--unrouted --assignments"), "{case}: {out}");
    }
    // A lost file never holds up the boot.
    let (out, code) = unrouted_as("cache", &dir.join("lost.json"));
    assert_eq!((out.trim(), code), ("started", Some(0)), "a lost file");
    // A file found only by the guess, not named, is not held to it.
    let guessed = format!("exec '{LAUNCHER}' egress-run --unrouted -- 'echo started'");
    let (out, code) = run_as(
        "cache",
        &guessed,
        &[(
            "III_TAILSCALE_EGRESS_ASSIGNMENTS",
            damaged.to_str().unwrap(),
        )],
    );
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("started\n"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
    println!(
        "netns-run-passed: an_unrouted_launcher_refuses_a_file_it_cannot_read_at_the_path_it_was_given"
    );
}

/// The device and inode of the folder at `path`, as the tailscale worker records it.
fn identity(path: &Path) -> serde_json::Value {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).unwrap();
    serde_json::json!({ "dev": meta.dev(), "ino": meta.ino() })
}

/// A file that routes `scraper` through `home`, with the routes' state folder `state_root` and,
/// when given, its recorded identity.
fn routing_with_state(state_root: &Path, id: Option<serde_json::Value>) -> serde_json::Value {
    let mut json = serde_json::json!({
        "written_at": 1,
        "state_root": state_root,
        "routes": { "home": { "socks5_port": 1055, "http_port": 1056 } },
        "assignments": { "scraper": { "route": "home" } }
    });
    if let Some(id) = id {
        json["state_root_id"] = id;
    }
    json
}

/// Runs the routed wrap of `echo started` as Compose does, as `scraper`, waiting up to `wait`
/// seconds for the file; the engine's address is a port this test holds. Returns what it printed
/// on its standard output, then on its standard error, and its exit code.
fn routed_as_scraper(path: &Path, wait: u64) -> (String, String, Option<i32>) {
    let engine = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://127.0.0.1:{}", engine.local_addr().unwrap().port());
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(wrap_run_line(LAUNCHER, path, &[], "echo started"))
        .env("III_WORKER_NAME", "scraper")
        .env("III_URL", url)
        .env("III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS", wait.to_string())
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

#[test]
fn a_routed_launcher_waits_out_a_file_from_before_the_state_folder_was_recorded() {
    let path = written("upgrade", &serde_json::json!({}));
    let root = path.parent().unwrap().join("routes");
    std::fs::create_dir(&root).unwrap();
    // As an upgrade leaves it: the file an older tailscale worker wrote, with no state_root_id,
    // which the new one writes again as it starts.
    rewrite(&path, &routing_with_state(&root, None));
    let writer = {
        let (path, root) = (path.clone(), root.clone());
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(1));
            rewrite(&path, &routing_with_state(&root, Some(identity(&root))));
        })
    };
    let (out, err, code) = routed_as_scraper(&path, 20);
    writer.join().unwrap();
    println!("netns-run-check: state-id-upgrade");
    assert!(
        !err.contains("older tailscale worker"),
        "refused at once instead of waiting for the file to be written again: {err}"
    );
    if cfg!(target_os = "linux") {
        // Started in its namespaces, with the file the tailscale worker wrote.
        assert_eq!((out.trim(), code), ("started", Some(0)), "{err}");
    } else {
        // Past the folder's check, to the one thing it cannot do here.
        assert_eq!(code, Some(78), "{err}");
        assert!(err.contains("needs Linux"), "{err}");
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!(
        "netns-run-passed: a_routed_launcher_waits_out_a_file_from_before_the_state_folder_was_recorded"
    );
}

#[test]
fn a_routed_launcher_whose_file_never_records_the_folder_it_finds_exits_75_and_says_why() {
    use tailscale::egress::assignments::traffic;
    let path = written("other-folder", &serde_json::json!({}));
    let root = path.parent().unwrap().join("routes");
    std::fs::create_dir(&root).unwrap();
    // Another folder than the one there now: made again, or a device number that changed.
    let other = serde_json::json!({ "dev": 1, "ino": 1 });
    rewrite(&path, &routing_with_state(&root, Some(other)));
    let started = std::time::Instant::now();
    let (out, err, code) = routed_as_scraper(&path, 2);
    println!("netns-run-check: state-id-mismatch");
    assert_eq!(code, Some(75), "{err}");
    assert!(
        started.elapsed() >= std::time::Duration::from_secs(2),
        "it waited"
    );
    assert!(!out.contains("started"), "it ran: {out}");
    assert!(
        err.contains("is not the one the assignments file was written for"),
        "the reason is named: {err}"
    );
    let recorded = traffic::refusal(&path, "scraper").expect("the refusal is recorded");
    assert!(
        recorded.contains("is not the one the assignments file was written for"),
        "{recorded}"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!(
        "netns-run-passed: a_routed_launcher_whose_file_never_records_the_folder_it_finds_exits_75_and_says_why"
    );
}

#[test]
fn a_file_with_an_error_kind_from_a_newer_worker_is_still_read() {
    // As after a rollback: a newer worker wrote a kind this launcher does not know.
    let path = written(
        "newer-kind",
        &serde_json::json!({
            "written_at": 1,
            "state_root": "/state",
            "routes": { "home": { "socks5_port": 1055, "http_port": 1056 } },
            "assignments": {
                "cache": { "route": "home",
                           "error": "egress.assignments.cache: a reason from a later worker",
                           "error_kind": "from_a_later_worker" }
            }
        }),
    );
    let (out, code) = unrouted_as("plain", &path);
    println!("netns-run-check: unknown-kind");
    assert_eq!(
        (out.trim(), code),
        ("started", Some(0)),
        "a worker the file does not assign is held up by a kind it does not know"
    );
    let (out, code) = unrouted_as("cache", &path);
    assert_eq!(code, Some(78), "the unknown kind is refused: {out}");
    assert!(!out.contains("started\n"), "it ran: {out}");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!("netns-run-passed: a_file_with_an_error_kind_from_a_newer_worker_is_still_read");
}

#[test]
fn a_file_that_vanishes_during_the_wait_reports_the_whole_wait() {
    let path = written("vanishes", &serde_json::json!({}));
    let root = path.parent().unwrap().join("routes");
    std::fs::create_dir(&root).unwrap();
    rewrite(
        &path,
        &routing_with_state(&root, Some(serde_json::json!({ "dev": 1, "ino": 1 }))),
    );
    let remover = {
        let path = path.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            std::fs::remove_file(&path).unwrap();
        })
    };
    let (out, err, code) = routed_as_scraper(&path, 3);
    remover.join().unwrap();
    println!("netns-run-check: wait-reported");
    assert_eq!(code, Some(75), "{err}");
    assert!(!out.contains("started"), "it ran: {out}");
    assert!(
        err.contains("does not exist after 3 s"),
        "the time waited is not the whole wait: {err}"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!("netns-run-passed: a_file_that_vanishes_during_the_wait_reports_the_whole_wait");
}

#[test]
fn a_routed_launcher_records_its_refusal_of_a_file_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt;
    use tailscale::egress::assignments::traffic;
    let path = routing_scraper("routed-unreadable");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let (out, err, code) = routed_as_scraper(&path, 1);
    assert_eq!(code, Some(78), "{err}");
    assert!(!out.contains("started"), "it ran: {out}");
    println!("netns-run-check: routed-damaged-recorded");
    let recorded = traffic::refusal(&path, "scraper");
    assert!(
        recorded.as_deref().is_some_and(|r| r.contains("not 0600")),
        "the refusal is not recorded: {recorded:?}"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    println!("netns-run-passed: a_routed_launcher_records_its_refusal_of_a_file_it_cannot_read");
}

#[test]
fn an_unrouted_launcher_started_without_its_file_clears_an_earlier_refusal() {
    use tailscale::egress::assignments::traffic;
    let dir = std::env::temp_dir().join(format!("ts-in-place-{}-lost-file", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("egress-assignments.json");
    traffic::refused(&path, "cache", "a file it could not read").unwrap();
    let (out, code) = unrouted_as("cache", &path);
    assert_eq!((out.trim(), code), ("started", Some(0)), "{out}");
    println!("netns-run-check: missing-file-clears");
    assert_eq!(
        traffic::refusal(&path, "cache"),
        None,
        "the refusal outlives the start"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    println!(
        "netns-run-passed: an_unrouted_launcher_started_without_its_file_clears_an_earlier_refusal"
    );
}

#[test]
fn a_worker_name_that_is_no_worker_name_records_nothing_outside_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let path = routing_scraper("name-path");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let dir = path.parent().unwrap().to_path_buf();
    let (out, code) = unrouted_as("../escape", &path);
    assert_eq!(code, Some(78), "the decision is unchanged: {out}");
    assert!(!out.contains("started\n"), "it ran: {out}");
    println!("netns-run-check: worker-name-path");
    assert!(
        !dir.join("escape.json").exists(),
        "a record was written outside the folder: {out}"
    );
    assert!(out.contains("is not a worker name"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
    println!(
        "netns-run-passed: a_worker_name_that_is_no_worker_name_records_nothing_outside_the_folder"
    );
}
