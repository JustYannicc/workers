//! `egress-run` lines that run in place, as Compose starts them (`sh -c <wrapped line>`): the
//! wrap's `exec` puts the launcher where Compose's shell was, so the worker ends at the same depth
//! as without the wrap; `--unrouted` runs without any assignments file or worker name, and is
//! refused (exit 78, recorded for `assignments::list`) when the file assigns its worker a route.
#![cfg(unix)]

use std::process::Command;

use tailscale::launcher::wrap::{wrap_own_run_line, wrap_unrouted_run_line};

const LAUNCHER: &str = env!("CARGO_BIN_EXE_tailscale");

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
        wrap_unrouted_run_line(LAUNCHER, "echo $$; exit 7"),
        wrap_own_run_line(LAUNCHER, "echo $$; exit 7"),
    ] {
        let (pid, out, code) = as_compose(&wrapped);
        assert_eq!(out.trim(), pid.to_string(), "{wrapped}");
        assert_eq!(code, Some(7), "{wrapped}");
    }
}

#[test]
fn an_unrouted_line_needs_no_assignments_file_or_worker_name() {
    let line = wrap_unrouted_run_line(LAUNCHER, "echo started");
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
    let line = format!(
        "exec '{LAUNCHER}' egress-run --unrouted --assignments '{}' -- 'echo started'",
        assignments.display()
    );
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(&line)
        .env("III_WORKER_NAME", worker)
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
