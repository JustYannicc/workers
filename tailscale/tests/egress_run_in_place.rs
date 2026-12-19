//! `egress-run` lines that run in place, as Compose starts them (`sh -c <wrapped line>`): the
//! wrap's `exec` puts the launcher where Compose's shell was, so the worker ends at the same depth
//! as without the wrap; `--unrouted` runs without any assignments file or worker name.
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
