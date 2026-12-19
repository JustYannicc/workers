//! The command line's own refusals, the same everywhere: wrong arguments exit 64 (EX_USAGE)
//! before anything is looked at.

use std::process::Command;

fn exits(args: &[String]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_netns-run"))
        .args(args)
        .args(["--", "true"])
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn forward(port: u16) -> [String; 2] {
    [
        "--forward".to_string(),
        format!("127.0.0.1:{port}=tcp:127.0.0.1:9"),
    ]
}

#[test]
fn a_port_forwarded_twice_or_too_many_forwards_is_a_usage_error() {
    let (code, said) = exits(&[forward(9), forward(9)].concat());
    println!("netns-run-check: usage-exit");
    assert_eq!(code, Some(i32::from(netns_run::cli::EXIT_USAGE)), "{said}");
    assert!(said.contains("forwarded twice"), "{said}");
    let many: Vec<String> = (1..=netns_run::MAX_FORWARDS as u16 + 1)
        .flat_map(forward)
        .collect();
    let (code, said) = exits(&many);
    assert_eq!(code, Some(i32::from(netns_run::cli::EXIT_USAGE)), "{said}");
    println!("netns-run-passed: a_port_forwarded_twice_or_too_many_forwards_is_a_usage_error");
}
