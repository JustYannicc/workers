use std::path::PathBuf;

use super::*;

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
    std::fs::write(&path, json.to_string()).unwrap();
    (path, Gone(dir))
}

fn assigned() -> serde_json::Value {
    serde_json::json!({
        "written_at": 1,
        "routes": {
            "home": { "socks5_port": 1055, "http_port": 1056,
                      "direct": { "socks5_port": 1057, "http_port": 1058 } }
        },
        "assignments": {
            "scraper": { "route": "home", "on_down": "fail" },
            "fetcher": { "route": "home", "on_down": "direct" },
            "lost": { "route": "gone" }
        }
    })
}

#[test]
fn an_unassigned_worker_runs_in_place() {
    let (path, _gone) = file_with(assigned());
    assert_eq!(plan(None, &path), Plan::Exec);
    assert_eq!(plan(Some(""), &path), Plan::Exec);
    assert_eq!(plan(Some("other"), &path), Plan::Exec);
    assert_eq!(
        plan(Some("scraper"), &path.with_file_name("none.json")),
        Plan::Exec
    );
}

#[test]
fn an_assigned_worker_gets_its_routes_gates() {
    let (path, _gone) = file_with(assigned());
    let gates = |socks5_port, http_port| Ports {
        socks5_port,
        http_port,
    };
    assert_eq!(
        plan(Some("scraper"), &path),
        Plan::Route {
            route: "home".into(),
            ports: gates(1055, 1056)
        }
    );
    assert_eq!(
        plan(Some("fetcher"), &path),
        Plan::Route {
            route: "home".into(),
            ports: gates(1057, 1058)
        }
    );
}

#[test]
fn a_missing_route_or_a_damaged_file_refuses() {
    let (path, _gone) = file_with(assigned());
    assert_eq!(
        plan(Some("lost"), &path),
        Plan::Refuse("egress route `gone` does not exist; refusing to start lost unrouted".into())
    );
    std::fs::write(&path, "{ not json").unwrap();
    let Plan::Refuse(reason) = plan(Some("scraper"), &path) else {
        panic!("a damaged file must refuse");
    };
    assert!(reason.contains("refusing to start scraper"), "{reason}");
    // The worker that writes the file starts whatever it holds.
    assert_eq!(plan(Some("tailscale"), &path), Plan::Exec);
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
fn the_proxies_are_the_gates_and_the_engine_stays_direct() {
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
fn one_argument_is_a_shell_line_several_are_a_program() {
    let line = command_for(&["node dist/index.js --flag".into()]);
    assert_eq!(line.get_program(), "/bin/sh");
    let args: Vec<_> = line.get_args().collect();
    assert_eq!(args, ["-c", "node dist/index.js --flag"]);

    let argv = command_for(&["node".into(), "dist/index.js".into(), "--flag".into()]);
    assert_eq!(argv.get_program(), "node");
    let args: Vec<_> = argv.get_args().collect();
    assert_eq!(args, ["dist/index.js", "--flag"]);
}
