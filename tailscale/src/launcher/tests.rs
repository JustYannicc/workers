use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::*;
use crate::egress::assignments::WhenDown;
use crate::egress::assignments::file::Ports;

fn file_with(json: serde_json::Value) -> (PathBuf, impl Drop) {
    struct Gone(PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ts-launch-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("egress-assignments.json");
    private(&path, &json.to_string());
    (path, Gone(dir))
}

/// Writes `text` at `path` as the tailscale worker writes the file: this user's, mode 0600.
fn private(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

fn assigned() -> serde_json::Value {
    serde_json::json!({
        "written_at": 1,
        "state_root": "/state",
        "routes": {
            "home": { "socks5_port": 1055, "http_port": 1056,
                      "direct": { "socks5_port": 1057, "http_port": 1058 } }
        },
        "assignments": {
            "scraper": { "route": "home", "on_down": "fail", "allow_direct": ["db.internal:5432"] },
            "fetcher": { "route": "home", "on_down": "direct" },
            "lost": { "route": "gone" },
            "dangling": { "route": "home", "error": "egress.assignments.dangling: listed in egress.unroutable" }
        }
    })
}

fn read(path: &std::path::Path) -> AssignmentsFile {
    wait_for_file(path, Duration::ZERO).unwrap()
}

#[test]
fn an_unassigned_worker_runs_in_place() {
    let (path, _gone) = file_with(assigned());
    assert_eq!(plan("other", &read(&path)), Plan::Exec);
    assert_eq!(plan("tailscale", &read(&path)), Plan::Exec);
}

#[test]
fn an_assigned_worker_gets_its_routes_gates_and_allowances() {
    let (path, _gone) = file_with(assigned());
    let file = read(&path);
    let gates = |socks5_port, http_port| Ports {
        socks5_port,
        http_port,
    };
    assert_eq!(
        plan("scraper", &file),
        Plan::Route(WayOut {
            route: "home".into(),
            on_down: WhenDown::Fail,
            ports: gates(1055, 1056),
            allow_direct: vec!["db.internal:5432".into()],
        })
    );
    assert_eq!(
        plan("fetcher", &file),
        Plan::Route(WayOut {
            route: "home".into(),
            on_down: WhenDown::Direct,
            ports: gates(1057, 1058),
            allow_direct: vec![],
        })
    );
}

#[test]
fn a_missing_route_a_dangling_assignment_or_a_damaged_file_refuses() {
    let (path, _gone) = file_with(assigned());
    let file = read(&path);
    assert_eq!(
        plan("lost", &file),
        Plan::Refuse("egress route `gone` does not exist; refusing to start lost unrouted".into())
    );
    assert_eq!(
        plan("dangling", &file),
        Plan::Refuse(
            "egress.assignments.dangling: listed in egress.unroutable; refusing to start dangling unrouted"
                .into()
        )
    );
    private(&path, "{ not json");
    let Err(NoFile::Damaged(reason)) = wait_for_file(&path, Duration::ZERO) else {
        panic!("a damaged file must refuse");
    };
    assert!(reason.contains("is not an assignments file"), "{reason}");
}

#[test]
fn a_missing_file_is_waited_for_and_then_refused() {
    let (path, _gone) = file_with(assigned());
    let absent = path.with_file_name("none.json");
    let started = Instant::now();
    let Err(NoFile::Missing(reason)) = wait_for_file(&absent, Duration::from_millis(300)) else {
        panic!("a missing file must refuse");
    };
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert!(reason.contains("none.json does not exist"), "{reason}");

    // Written while the launcher waits: it reads it.
    let late = path.with_file_name("late.json");
    let writer = {
        let late = late.clone();
        let file = read(&path);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            crate::egress::assignments::file::write(&late, &file).unwrap();
        })
    };
    assert!(wait_for_file(&late, Duration::from_secs(5)).is_ok());
    writer.join().unwrap();
}

#[test]
fn the_engine_must_be_on_loopback() {
    assert_eq!(engine_port(None), Ok(49134));
    assert_eq!(engine_port(Some("ws://127.0.0.1:49200")), Ok(49200));
    assert_eq!(engine_port(Some("ws://localhost:5000")), Ok(5000));
    assert!(engine_port(Some("ws://10.0.0.5:49134")).is_err());
    assert!(engine_port(Some("not a url")).is_err());
}

#[test]
fn the_proxies_are_the_front_and_the_engine_stays_direct() {
    let env: std::collections::HashMap<_, _> = proxy_env(1055, 1056).into_iter().collect();
    assert_eq!(env["ALL_PROXY"], "socks5h://127.0.0.1:1055");
    assert_eq!(env["all_proxy"], "socks5h://127.0.0.1:1055");
    for name in ["HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy"] {
        assert_eq!(env[name], "http://127.0.0.1:1056", "{name}");
    }
    assert_eq!(env["NO_PROXY"], "127.0.0.1,localhost");
    assert_eq!(env["no_proxy"], "127.0.0.1,localhost");
    assert_eq!(env["NODE_USE_ENV_PROXY"], "1");
    assert_eq!(env.len(), 9);
}

#[test]
fn the_run_line_is_one_argument_run_by_the_shell() {
    let line = command_for("node dist/index.js --flag");
    assert_eq!(line.get_program(), "sh", "from PATH, as Compose runs it");
    let args: Vec<_> = line.get_args().collect();
    assert_eq!(args, ["-c", "node dist/index.js --flag"]);

    assert_eq!(one_line(&["a && b".into()]), Ok("a && b"));
    let several = one_line(&["node".into(), "dist/index.js".into()]).unwrap_err();
    assert!(
        several.contains("ONE argument") && several.contains("'\\''"),
        "{several}"
    );
}

#[test]
fn a_working_folder_that_is_a_mask_or_under_one_is_found() {
    let masks = [PathBuf::from("/tmp-x"), PathBuf::from("/srv/state")];
    assert_eq!(under_mask(Path::new("/tmp-x"), &masks), Some(&masks[0]));
    assert_eq!(
        under_mask(Path::new("/srv/state/home"), &masks),
        Some(&masks[1])
    );
    assert_eq!(
        under_mask(Path::new("/srv/stateful"), &masks),
        None,
        "a sibling, not under"
    );
    assert_eq!(under_mask(Path::new("/srv"), &masks), None);
}

/// The launcher records its refusal, then reads the file once more: a file written in between
/// (here, between the two steps, by the recording itself) lets the worker start.
#[cfg(unix)]
#[test]
fn a_file_written_between_the_refusal_and_the_second_read_lets_the_worker_start() {
    use super::unrouted::{Decision, after_refusal, decide};
    use crate::egress::assignments::traffic;
    use std::os::unix::fs::PermissionsExt;
    let (path, _gone) = file_with(assigned());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let Decision::Refuse(reason) = decide(&path, "plain", true) else {
        panic!("a file that is not 0600 is refused");
    };
    let decision = after_refusal(&path, "plain", true, || {
        traffic::refused(&path, "plain", &reason).unwrap();
        // The tailscale worker writes the file again, after it looked for refusals.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    });
    assert_eq!(decision, Decision::Run);
    assert_eq!(
        traffic::refusal(&path, "plain").as_deref(),
        Some(reason.as_str())
    );
    // Unchanged in between: refused again.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(
        after_refusal(&path, "plain", true, || {}),
        Decision::Refuse(_)
    ));
}
