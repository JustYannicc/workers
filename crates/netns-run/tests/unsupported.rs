//! Off Linux there is no namespace to make: `run` and the command line refuse, and the child
//! never runs.
#![cfg(not(target_os = "linux"))]

use std::ffi::OsString;
use std::path::PathBuf;

fn marker(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("netns-run-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn run_is_unsupported_and_runs_nothing() {
    let ran = marker("library");
    let argv: Vec<OsString> = ["sh", "-c", &format!("touch {}", ran.display())]
        .map(OsString::from)
        .to_vec();
    let error = netns_run::run(&netns_run::NetnsSpec::default(), &argv, &[]).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
    assert!(error.to_string().contains("needs Linux"), "{error}");
    assert!(!ran.exists());
}

#[test]
fn the_command_line_exits_unsupported_and_runs_nothing() {
    let ran = marker("cli");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_netns-run"))
        .args(["--forward", "127.0.0.1:8080=tcp:127.0.0.1:9", "--"])
        .args(["sh", "-c", &format!("touch {}", ran.display())])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(i32::from(netns_run::cli::EXIT_UNSUPPORTED))
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("nothing was run"));
    assert!(!ran.exists());
}

#[test]
fn the_inner_half_refuses_to_run_off_linux() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_netns-run"))
        .args([netns_run::INNER_ARG, "--", "true"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(i32::from(netns_run::EXIT_SETUP)));
}
