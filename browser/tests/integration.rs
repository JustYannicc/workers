//! End-to-end tests: spawn the `iii` engine + the worker binary, drive the
//! `browser::*` surface via iii-sdk as a client. Self-skip when `iii` or a
//! Chromium executable is absent, so CI hosts without either stay green.
//! Each test boots its own engine on its own port and its own data dir, so
//! they can run in parallel and never share a Chromium profile.

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iii_sdk::{
    CallRequest, Capture, IIIClient, InitOptions, ObserverHandle, ObserverOptions,
    RegisterFunction, Source, register_worker,
};
use serde_json::json;
use tokio::time::{sleep, timeout};

#[path = "support/private_home.rs"]
mod private_home;
#[path = "support/required.rs"]
mod required;

struct Harness {
    iii: Child,
    worker: Child,
    engine_ws: String,
    config_path: PathBuf,
    data_dir: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        // SIGTERM first: the worker then closes its Chromium. A plain kill
        // would orphan the browser process (and its profile lock) on every
        // failing run.
        // SAFETY: plain libc call on the child pid we spawned.
        unsafe {
            libc::kill(self.worker.id() as i32, libc::SIGTERM);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if matches!(self.worker.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.worker.kill();
        let _ = self.worker.wait();
        let _ = self.iii.kill();
        let _ = self.iii.wait();
        let _ = std::fs::remove_file(&self.config_path);
        let _ = std::fs::remove_dir_all(&self.data_dir);
    }
}

/// Waits until the observer is active: its function is registered and the
/// worker accepted it. The worker emits nothing for an event nobody
/// observes, so a test observes before it acts.
async fn await_active(observer: &ObserverHandle) {
    timeout(Duration::from_secs(30), observer.ready())
        .await
        .expect("observer not active in time")
        .expect("observer refused");
}

/// Whether the worker would find a Chromium to launch. Its own resolver
/// decides (the install locations and `PATH` names this list used to
/// hard-code, plus the managed download and Playwright/Puppeteer copies), so
/// a lane skips exactly when sessions could not start.
fn chromium_present() -> bool {
    required::required(
        browser::chromium::resolve_executable(&browser::config::WorkerConfig::default()),
        "a Chromium",
    )
    .is_some()
}

/// Which engine a lane boots the worker on. `Lightpanda` needs the binary
/// on PATH or `BROWSER_TEST_LIGHTPANDA=<path>`, `Obscura` on PATH or
/// `BROWSER_TEST_OBSCURA=<path>`; the lane self-skips otherwise.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    Chromium,
    Lightpanda,
    Obscura,
    /// `engine: obscura` with no binary anywhere: the worker downloads it.
    /// Runs only with `BROWSER_TEST_OBSCURA_INSTALL=1` (a ~70 MB download).
    ObscuraInstall,
}

fn obscura_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BROWSER_TEST_OBSCURA") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    which::which("obscura").ok()
}

fn lightpanda_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BROWSER_TEST_LIGHTPANDA") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    which::which("lightpanda").ok()
}

/// A loopback HTTP server answering every request with `html`, for engines
/// that refuse `file://` (Lightpanda). Lives as long as the test process.
fn serve_html(html: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}/")
}

async fn boot() -> Option<Harness> {
    boot_lane(Lane::Chromium).await
}

/// A Chromium lane whose worker starts from `seed` (YAML under `browser:`).
async fn boot_seeded(seed: &str) -> Option<Harness> {
    boot_with(Lane::Chromium, Some(seed.to_string())).await
}

async fn boot_lane(lane: Lane) -> Option<Harness> {
    boot_with(lane, None).await
}

async fn boot_with(lane: Lane, chromium_seed: Option<String>) -> Option<Harness> {
    boot_in(lane, chromium_seed, &[]).await
}

/// `boot_with`, and `env` in the worker's environment.
async fn boot_in(
    lane: Lane,
    chromium_seed: Option<String>,
    env: &[(&str, &str)],
) -> Option<Harness> {
    let iii_bin = required::required(which::which("iii").ok(), "`iii` on PATH")?;
    // The worker seeds its configuration from `--config` when no
    // configuration worker is around (the case here): the Lightpanda lane
    // points `engine`/`executable` at the binary through it.
    let seed = match lane {
        Lane::Chromium => {
            if !chromium_present() {
                return None;
            }
            chromium_seed
        }
        Lane::Lightpanda => {
            let bin = lightpanda_binary()?;
            Some(format!(
                "browser:\n  engine: lightpanda\n  executable: {}\n",
                serde_json::to_string(&bin.to_string_lossy()).ok()?
            ))
        }
        Lane::ObscuraInstall => {
            std::env::var_os("BROWSER_TEST_OBSCURA_INSTALL")?;
            Some("browser:\n  engine: obscura\n".to_string())
        }
        Lane::Obscura => {
            let bin = obscura_binary()?;
            Some(format!(
                "browser:\n  engine: obscura\n  executable: {}\n",
                serde_json::to_string(&bin.to_string_lossy()).ok()?
            ))
        }
    };
    if !private_home::in_child() {
        return None;
    }

    let port = TcpListener::bind("127.0.0.1:0")
        .ok()?
        .local_addr()
        .ok()?
        .port();
    let engine_ws = format!("ws://127.0.0.1:{port}");
    let config_path = std::env::temp_dir().join(format!(
        "browser-integration-{}.yaml",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::write(
        &config_path,
        format!(
            // No `modules:` key: the engine then injects its builtin workers
            // (the configuration store among them). The worker itself needs
            // no stream worker: live views and crawl items are calls of its
            // own event functions.
            "workers:\n  - name: iii-worker-manager\n    config:\n      host: 127.0.0.1\n      port: {port}\n"
        ),
    )
    .ok()?;

    // The worker keeps its profile and tab list under `data_dir`, relative
    // to the compose dir: give each run a fresh one so tests never share a
    // Chromium profile or inherit another run's tabs. The engine runs from
    // it too: its builtin configuration store writes `./config/<id>.yaml`
    // under its own cwd, and a value one lane registers (the Lightpanda seed)
    // would otherwise outlive the run in the package dir and be handed to
    // every later boot ahead of that boot's own seed.
    let data_dir = std::env::temp_dir().join(format!(
        "browser-integration-data-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&data_dir).ok()?;
    // Written before the engine starts, so failing here leaks no process.
    let seed_path = data_dir.join("browser-seed.yaml");
    if let Some(seed) = &seed {
        std::fs::write(&seed_path, seed).ok()?;
    }

    let mut iii = Command::new(&iii_bin)
        .args(["--config", config_path.to_str()?, "--no-update-check"])
        .current_dir(&data_dir)
        // The engine writes an `iii ps` marker under $HOME/.iii/run.
        .env("HOME", &data_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    sleep(Duration::from_millis(800)).await;
    // `BROWSER_TEST_WORKER_LOG=<file>` captures the worker's debug log for
    // a failing run; by default it stays quiet.
    let worker_log = std::env::var_os("BROWSER_TEST_WORKER_LOG")
        .and_then(|path| std::fs::File::create(path).ok());
    let mut worker_cmd = Command::new(env!("CARGO_BIN_EXE_browser"));
    worker_cmd
        .arg("--url")
        .arg(&engine_ws)
        .env("III_COMPOSE_DIR", &data_dir)
        // The worker writes its `iii ps` marker under $HOME/.iii/run.
        .env("HOME", &data_dir)
        .envs(env.iter().copied());
    if lane == Lane::ObscuraInstall {
        // A cold cache of its own, so the download really happens.
        worker_cmd.env(browser::chromium::CACHE_DIR_ENV, data_dir.join("cache"));
    }
    if seed.is_some() {
        worker_cmd.arg("--config").arg(&seed_path);
    }
    match worker_log {
        // tracing writes to stdout; keep stderr too for panics.
        Some(file) => {
            let err = file
                .try_clone()
                .ok()
                .map(Stdio::from)
                .unwrap_or(Stdio::null());
            worker_cmd.env("RUST_LOG", "debug").stdout(file).stderr(err)
        }
        None => worker_cmd.stdout(Stdio::null()).stderr(Stdio::null()),
    };
    let worker = match worker_cmd.spawn() {
        Ok(w) => w,
        Err(_) => {
            // The Harness Drop that reaps `iii` never runs (it was never
            // constructed), so clean up the already-started engine here.
            let _ = iii.kill();
            let _ = iii.wait();
            let _ = std::fs::remove_file(config_path);
            return None;
        }
    };

    // Boot includes three configuration::get retries with backoff when no
    // configuration worker is around, so registration lands ~1s in.
    sleep(Duration::from_millis(3000)).await;

    Some(Harness {
        iii,
        worker,
        engine_ws,
        config_path,
        data_dir,
    })
}

#[tokio::test]
async fn session_lifecycle_console_and_snapshot() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    // start a session on about:blank; console traffic is injected below via
    // browser::evaluate, so no outbound navigation is needed
    let started = call("browser::sessions::start", json!({}), 25_000).await;
    let session_id = started["session_id"]
        .as_str()
        .expect("session_id in start response")
        .to_string();

    // list shows the session
    let listed = call("browser::sessions::list", json!({}), 10_000).await;
    let ids: Vec<&str> = listed["sessions"]
        .as_array()
        .expect("sessions array")
        .iter()
        .filter_map(|s| s["session_id"].as_str())
        .collect();
    assert!(ids.contains(&session_id.as_str()), "{ids:?}");

    // evaluate runs in the page
    let evaluated = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "1 + 2" }),
        15_000,
    )
    .await;
    assert_eq!(evaluated["ok"], true, "{evaluated}");
    assert_eq!(evaluated["value"], 3, "{evaluated}");

    // console capture sees a console.log emitted now
    let _ = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "console.error('boom-marker'); true" }),
        15_000,
    )
    .await;
    sleep(Duration::from_millis(500)).await;
    let console = call(
        "browser::console::read",
        json!({ "session_id": session_id, "pattern": "boom-marker" }),
        10_000,
    )
    .await;
    let entries = console["entries"].as_array().expect("entries array");
    assert!(
        entries.iter().any(|e| e["level"] == "error"),
        "console did not capture the marker: {console}"
    );

    // snapshot returns a tree
    let snapshot = call(
        "browser::snapshot",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    assert!(snapshot["tree"].is_string(), "{snapshot}");

    // dom tree gives element refs
    let dom = call(
        "browser::dom::read",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    let body_ref = dom["root"]["children"]
        .as_array()
        .and_then(|kids| {
            kids.iter()
                .flat_map(|k| {
                    std::iter::once(k).chain(k["children"].as_array().into_iter().flatten())
                })
                .find(|n| n["tag"] == "body")
        })
        .and_then(|n| n["ref"].as_str())
        .expect("body node in dom tree")
        .to_string();

    // computed styles for the body, then a live inline edit round-trips
    let styles = call(
        "browser::styles::read",
        json!({ "session_id": session_id, "ref": body_ref }),
        15_000,
    )
    .await;
    assert!(
        styles["properties"]
            .as_array()
            .is_some_and(|p| !p.is_empty()),
        "{styles}"
    );
    let written = call(
        "browser::styles::write",
        json!({
            "session_id": session_id,
            "ref": body_ref,
            "property": "background-color",
            "value": "rgb(1, 2, 3)"
        }),
        15_000,
    )
    .await;
    assert!(
        written["inline_style"]
            .as_str()
            .unwrap_or_default()
            .contains("background-color"),
        "{written}"
    );

    // history reload keeps the session alive
    let reloaded = call(
        "browser::history",
        json!({ "session_id": session_id, "action": "reload" }),
        20_000,
    )
    .await;
    assert_eq!(reloaded["ok"], true, "{reloaded}");

    // doctor reports a usable environment (Chromium is present; we launched)
    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["ok"], true, "{doctor}");
    assert!(doctor["chromium_path"].is_string(), "{doctor}");

    // attach is gated off by default (allow_attach false): both attach
    // functions must refuse rather than reach the real profile
    let attach = client
        .call(CallRequest {
            function_id: "browser::sessions::attach".into(),
            payload: json!({ "cdp_url": "http://127.0.0.1:9222" }),
            action: None,
            timeout_ms: Some(10_000),
        })
        .await;
    assert!(
        attach.is_err(),
        "attach must be refused when allow_attach is false: {attach:?}"
    );
    let tabs = client
        .call(CallRequest {
            function_id: "browser::tabs::list".into(),
            payload: json!({ "cdp_url": "http://127.0.0.1:9222" }),
            action: None,
            timeout_ms: Some(10_000),
        })
        .await;
    assert!(
        tabs.is_err(),
        "tabs::list must be refused when allow_attach is false: {tabs:?}"
    );
    // stop is idempotent
    let stopped = call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    assert_eq!(stopped["was_running"], true, "{stopped}");
    let stopped_again = call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    assert_eq!(stopped_again["was_running"], false, "{stopped_again}");

    client.shutdown_async().await;
}

/// The browser model: an incognito tab is listed as such, a page that fails
/// to load is reported (not thrown) with the tab still usable, history moves
/// back across that, and clearing all browser data puts the profile away.
#[tokio::test]
async fn tabs_incognito_soft_errors_and_clear_browser_data() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    // A regular tab and a private one share the browser process, not data.
    let regular = call("browser::sessions::start", json!({}), 60_000).await;
    let regular_id = regular["session_id"].as_str().expect("id").to_string();
    assert_eq!(regular["incognito"], false, "{regular}");
    let private = call(
        "browser::sessions::start",
        json!({ "incognito": true }),
        60_000,
    )
    .await;
    let private_id = private["session_id"].as_str().expect("id").to_string();
    assert_eq!(private["incognito"], true, "{private}");

    let listed = call("browser::sessions::list", json!({}), 10_000).await;
    let tabs = listed["sessions"].as_array().expect("sessions array");
    let find = |id: &str| tabs.iter().find(|t| t["session_id"] == id).cloned();
    let regular_row = find(&regular_id).expect("regular tab listed");
    let private_row = find(&private_id).expect("private tab listed");
    assert_eq!(regular_row["incognito"], false, "{regular_row}");
    assert_eq!(regular_row["active"], true, "{regular_row}");
    assert_eq!(private_row["incognito"], true, "{private_row}");

    // Like a browser: a refused connection leaves Chromium's error page in
    // the tab and is reported, and the tab keeps working.
    let dead = call(
        "browser::navigate",
        json!({ "session_id": regular_id, "url": "http://127.0.0.1:9/" }),
        30_000,
    )
    .await;
    assert_eq!(dead["ok"], false, "{dead}");
    assert!(
        dead["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("net::ERR_")),
        "{dead}"
    );
    let evaluated = call(
        "browser::evaluate",
        json!({ "session_id": regular_id, "expression": "location.href" }),
        15_000,
    )
    .await;
    assert_eq!(evaluated["ok"], true, "{evaluated}");

    // The worker's own back/forward stack: two local pages, then back.
    let pages_dir = std::env::temp_dir().join(format!(
        "browser-integration-pages-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pages_dir).expect("pages dir");
    for name in ["one", "two"] {
        std::fs::write(
            pages_dir.join(format!("{name}.html")),
            format!("<!doctype html><title>{name}</title><h1>{name}</h1><button>{name}</button>"),
        )
        .expect("page file");
        let nav = call(
            "browser::navigate",
            json!({
                "session_id": regular_id,
                "url": format!("file://{}/{name}.html", pages_dir.display()),
            }),
            30_000,
        )
        .await;
        assert_eq!(nav["ok"], true, "{nav}");
    }
    let back = call(
        "browser::history",
        json!({ "session_id": regular_id, "action": "back" }),
        30_000,
    )
    .await;
    assert_eq!(back["moved"], true, "{back}");
    assert!(
        back["url"].as_str().unwrap_or_default().contains("one"),
        "{back}"
    );
    let before_sleep = call(
        "browser::elements",
        json!({ "session_id": regular_id }),
        15_000,
    )
    .await;
    let old_ref = before_sleep["elements"][0]["ref"]
        .as_str()
        .expect("the page's button")
        .to_string();
    let button_ref = |snapshot: &serde_json::Value| {
        snapshot["tree"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .find(|l| l.contains("button \"one\""))
            .and_then(|l| l.split("[ref=").nth(1))
            .and_then(|rest| rest.split(']').next())
            .map(str::to_string)
            .unwrap_or_else(|| panic!("button in snapshot: {snapshot}"))
    };
    let old_snapshot_ref = button_ref(
        &call(
            "browser::snapshot",
            json!({ "session_id": regular_id }),
            15_000,
        )
        .await,
    );

    // Clearing everything closes the pages and the browser; the regular tab
    // stays listed asleep, the private one is gone for good.
    let cleared = call("browser::clear-browser-data", json!({}), 60_000).await;
    assert_eq!(cleared["ok"], true, "{cleared}");
    let listed = call("browser::sessions::list", json!({}), 10_000).await;
    let tabs = listed["sessions"].as_array().expect("sessions array");
    let regular_row = tabs
        .iter()
        .find(|t| t["session_id"] == regular_id)
        .expect("regular tab survives clearing");
    assert_eq!(regular_row["active"], false, "{regular_row}");
    assert!(
        !tabs.iter().any(|t| t["session_id"] == private_id),
        "private tab must not survive clearing: {listed}"
    );
    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    // Any call wakes the sleeping tab at the page it remembered.
    let woke = call(
        "browser::evaluate",
        json!({ "session_id": regular_id, "expression": "document.title" }),
        60_000,
    )
    .await;
    assert_eq!(woke["value"], "one", "{woke}");

    // An `n` ref read before the tab slept never names a control after it
    // woke into a fresh page, even once that page is read.
    let after_wake = call(
        "browser::elements",
        json!({ "session_id": regular_id }),
        15_000,
    )
    .await;
    assert_ne!(after_wake["elements"][0]["ref"], old_ref, "{after_wake}");
    let stale = client
        .call(CallRequest {
            function_id: "browser::act".into(),
            payload: json!({ "session_id": regular_id, "action": "click", "ref": old_ref }),
            action: None,
            timeout_ms: Some(15_000),
        })
        .await
        .expect_err("a ref from before the tab slept must not resolve");
    assert!(stale.to_string().contains("unknown ref"), "{stale}");
    // Snapshot refs too: the woken page's snapshot numbers on from before.
    let new_snapshot_ref = button_ref(
        &call(
            "browser::snapshot",
            json!({ "session_id": regular_id }),
            15_000,
        )
        .await,
    );
    assert_ne!(new_snapshot_ref, old_snapshot_ref);
    let stale = client
        .call(CallRequest {
            function_id: "browser::act".into(),
            payload: json!({ "session_id": regular_id, "action": "click", "ref": old_snapshot_ref }),
            action: None,
            timeout_ms: Some(15_000),
        })
        .await
        .expect_err("a snapshot ref from before the tab slept must not resolve");
    assert!(stale.to_string().contains("unknown ref"), "{stale}");

    call(
        "browser::sessions::stop",
        json!({ "session_id": regular_id }),
        30_000,
    )
    .await;
    client.shutdown_async().await;
}

/// The live view: an animated page keeps producing screencast frames, they
/// reach an observer of `browser::on-frame-event` for the tab, and opening
/// (and watching) a second tab does not freeze the first — the regression a
/// shared headless window caused, where only the newest tab still rendered.
#[tokio::test]
async fn live_frames_keep_flowing_across_tabs() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    // A page that repaints every 50ms, so Chromium emits a steady screencast.
    let pages_dir = std::env::temp_dir().join(format!(
        "browser-integration-anim-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pages_dir).expect("pages dir");
    let page = pages_dir.join("anim.html");
    std::fs::write(
        &page,
        "<!doctype html><body style='margin:0'><div id=c style='height:100vh;background:red'>\
         </div><script>let n=0;setInterval(()=>{n++;c.style.background=n%2?'red':'blue';\
         c.textContent=n},50)</script></body>",
    )
    .expect("page file");
    let page_url = format!("file://{}", page.display());

    // A frame observer's target, the way the console watches a tab.
    let pushes = Arc::new(AtomicUsize::new(0));
    {
        let pushes = pushes.clone();
        client.register_function(
            "iii::browser-test::frames",
            RegisterFunction::new_async(move |_frame: serde_json::Value| {
                let pushes = pushes.clone();
                async move {
                    pushes.fetch_add(1, Ordering::Relaxed);
                    Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
                }
            }),
        );
    }

    let first = call(
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await;
    let first_id = first["session_id"].as_str().expect("id").to_string();
    let frames = client.observe_with(
        Source::function("browser::on-frame-event")
            .args(json!({ "session_id": first_id }))
            .capture([Capture::Output]),
        "iii::browser-test::frames",
        ObserverOptions::default().max_in_flight(1),
    );
    await_active(&frames).await;
    call(
        "browser::screencast::start",
        json!({ "session_id": first_id }),
        30_000,
    )
    .await;
    sleep(Duration::from_millis(1500)).await;

    let frame_seq = |id: String| {
        let call = &call;
        async move {
            let frame = call("browser::frame", json!({ "session_id": id }), 10_000).await;
            assert_eq!(frame["active"], true, "{frame}");
            frame["frame_seq"].as_u64().expect("frame_seq")
        }
    };
    let before = frame_seq(first_id.clone()).await;
    sleep(Duration::from_millis(1000)).await;
    let after = frame_seq(first_id.clone()).await;
    assert!(
        after >= before + 8,
        "the pump stalled: frame_seq went {before} -> {after} in 1s"
    );
    let pushed = pushes.load(Ordering::Relaxed);
    assert!(
        pushed >= 8,
        "only {pushed} frames reached the frame observer"
    );

    // A second tab, watched too: the first must keep rendering.
    let second = call(
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await;
    let second_id = second["session_id"].as_str().expect("id").to_string();
    call(
        "browser::screencast::start",
        json!({ "session_id": second_id }),
        30_000,
    )
    .await;
    sleep(Duration::from_millis(500)).await;
    pushes.store(0, Ordering::Relaxed);
    let before = frame_seq(first_id.clone()).await;
    sleep(Duration::from_millis(1000)).await;
    let after = frame_seq(first_id.clone()).await;
    assert!(
        after >= before + 8,
        "the first tab froze once a second tab opened: frame_seq {before} -> {after}"
    );
    let pushed = pushes.load(Ordering::Relaxed);
    assert!(
        pushed >= 8,
        "only {pushed} frames of the first tab reached the observer after a second tab opened"
    );
    let second_seq = frame_seq(second_id.clone()).await;
    assert!(second_seq > 0, "second tab produced no frames");

    for id in [first_id, second_id] {
        call(
            "browser::sessions::stop",
            json!({ "session_id": id }),
            30_000,
        )
        .await;
    }
    let _ = std::fs::remove_dir_all(pages_dir);
    client.shutdown_async().await;
}

/// The Lightpanda engine lane: the DOM half of the `browser::*` surface
/// over `lightpanda serve` — a tab opens on a local http page, reads back
/// as a snapshot with named controls, clicks by ref, runs JS, captures its
/// console, screenshots (a text-only PNG), and the doctor names the engine.
/// The screencast is not there and says so. Skips unless the binary is on
/// PATH or `BROWSER_TEST_LIGHTPANDA` points at it.
#[tokio::test]
async fn lightpanda_engine_drives_the_dom_surface() {
    let Some(h) = boot_lane(Lane::Lightpanda).await else {
        eprintln!("skipping: `iii` or lightpanda not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["engine"], "lightpanda", "{doctor}");
    assert_eq!(doctor["ok"], true, "{doctor}");
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    let url = serve_html(
        "<!doctype html><title>Lightpanda lane</title><h1 id=\"t\">hello from lightpanda</h1>\
         <button id=\"b\" onclick=\"document.title='clicked'\">go</button>\
         <script>console.error('lightpanda-marker')</script>",
    );
    let started = call("browser::sessions::start", json!({ "url": url }), 25_000).await;
    let session_id = started["session_id"]
        .as_str()
        .expect("session_id in start response")
        .to_string();
    assert!(started["error"].is_null(), "{started}");
    assert_eq!(started["headless"], true, "{started}");

    let evaluated = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(evaluated["value"], "Lightpanda lane", "{evaluated}");

    let snapshot = call(
        "browser::snapshot",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    let tree = snapshot["tree"].as_str().expect("tree");
    assert!(tree.contains("hello from lightpanda"), "{tree}");

    // act by ref: Lightpanda names the button from its contents
    let button_ref = tree
        .lines()
        .find(|line| line.trim_start().starts_with("- button \"go\""))
        .and_then(|line| line.split("[ref=").nth(1))
        .and_then(|rest| rest.split(']').next())
        .expect("named button ref in snapshot")
        .to_string();
    let acted = call(
        "browser::act",
        json!({ "session_id": session_id, "action": "click", "ref": button_ref }),
        15_000,
    )
    .await;
    assert_eq!(acted["ok"], true, "{acted}");
    let title = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(title["value"], "clicked", "{title}");

    let console = call(
        "browser::console::read",
        json!({ "session_id": session_id, "pattern": "lightpanda-marker" }),
        10_000,
    )
    .await;
    assert!(
        console["entries"]
            .as_array()
            .is_some_and(|entries| entries.iter().any(|e| e["level"] == "error")),
        "console did not capture the marker: {console}"
    );

    // Lightpanda has no rasterizer: jpeg is refused, so the worker asks for
    // the text-only png instead of failing the call.
    let shot = call(
        "browser::screenshot",
        json!({ "session_id": session_id }),
        20_000,
    )
    .await;
    assert!(
        shot["content"]
            .as_array()
            .is_some_and(|blocks| !blocks.is_empty()),
        "{shot}"
    );
    assert_eq!(shot["content"][0]["mime"], "image/png", "{shot}");

    // and no screencast at all: the live view falls back to screenshots
    let screencast = client
        .call(CallRequest {
            function_id: "browser::screencast::start".into(),
            payload: json!({ "session_id": session_id }),
            action: None,
            timeout_ms: Some(10_000),
        })
        .await;
    assert!(
        screencast.is_err(),
        "screencast unexpectedly started: {screencast:?}"
    );

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["browser_running"], true, "{doctor}");

    let stopped = call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    assert_eq!(stopped["was_running"], true, "{stopped}");
    // The last live tab closing ends the lightpanda process.
    sleep(Duration::from_millis(500)).await;
    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    client.shutdown_async().await;
}

/// The Obscura engine lane: the same DOM surface as Lightpanda over
/// `obscura serve`, plus what its own renderer adds — a real jpeg
/// screenshot and a screencast that starts. Skips unless the binary is on
/// PATH or `BROWSER_TEST_OBSCURA` points at it.
#[tokio::test]
async fn obscura_engine_drives_the_dom_and_paints() {
    let Some(h) = boot_lane(Lane::Obscura).await else {
        eprintln!("skipping: `iii` or obscura not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["engine"], "obscura", "{doctor}");
    assert_eq!(doctor["ok"], true, "{doctor}");
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    let url = serve_html(
        "<!doctype html><title>Obscura lane</title><h1 id=\"t\">hello from obscura</h1>\
         <button id=\"b\" onclick=\"document.title='clicked'\">go</button>\
         <script>console.error('obscura-marker')</script>",
    );
    let started = call("browser::sessions::start", json!({ "url": url }), 25_000).await;
    let session_id = started["session_id"]
        .as_str()
        .expect("session_id in start response")
        .to_string();
    assert!(started["error"].is_null(), "{started}");
    assert_eq!(started["headless"], true, "{started}");

    let evaluated = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(evaluated["value"], "Obscura lane", "{evaluated}");

    let snapshot = call(
        "browser::snapshot",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    let tree = snapshot["tree"].as_str().expect("tree");
    assert!(tree.contains("hello from obscura"), "{tree}");

    let button_ref = tree
        .lines()
        .find(|line| line.trim_start().starts_with("- button \"go\""))
        .and_then(|line| line.split("[ref=").nth(1))
        .and_then(|rest| rest.split(']').next())
        .expect("named button ref in snapshot")
        .to_string();
    let acted = call(
        "browser::act",
        json!({ "session_id": session_id, "action": "click", "ref": button_ref }),
        15_000,
    )
    .await;
    assert_eq!(acted["ok"], true, "{acted}");
    let title = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(title["value"], "clicked", "{title}");

    let console = call(
        "browser::console::read",
        json!({ "session_id": session_id, "pattern": "obscura-marker" }),
        10_000,
    )
    .await;
    assert!(
        console["entries"]
            .as_array()
            .is_some_and(|entries| entries.iter().any(|e| e["level"] == "error")),
        "console did not capture the marker: {console}"
    );

    // Phone mode only resizes the viewport here, and a left click still
    // reaches the page (Obscura's touch events dispatch nothing).
    call(
        "browser::resize",
        json!({ "session_id": session_id, "width": 390, "height": 844, "mobile": true }),
        15_000,
    )
    .await;
    call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title = 'phone'" }),
        15_000,
    )
    .await;
    let tapped = call(
        "browser::act",
        json!({ "session_id": session_id, "action": "click", "ref": button_ref }),
        15_000,
    )
    .await;
    assert_eq!(tapped["ok"], true, "{tapped}");
    let title = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(title["value"], "clicked", "phone-mode click: {title}");
    call(
        "browser::resize",
        json!({ "session_id": session_id, "width": 1280, "height": 800, "mobile": false }),
        15_000,
    )
    .await;

    // Obscura paints: the default jpeg comes back as a jpeg.
    let shot = call(
        "browser::screenshot",
        json!({ "session_id": session_id }),
        20_000,
    )
    .await;
    assert_eq!(shot["content"][0]["mime"], "image/jpeg", "{shot}");
    let full = call(
        "browser::screenshot",
        json!({ "session_id": session_id, "full_page": true }),
        20_000,
    )
    .await;
    assert_eq!(full["content"][0]["mime"], "image/jpeg", "{full}");

    // a cookie set now must survive the process ending (checked below)
    call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.cookie = 'kept=1; max-age=3600'" }),
        15_000,
    )
    .await;

    // and the live view gets a real screencast
    let screencast = call(
        "browser::screencast::start",
        json!({ "session_id": session_id }),
        10_000,
    )
    .await;
    assert_eq!(screencast["ok"], true, "{screencast}");

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["browser_running"], true, "{doctor}");

    let stopped = call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    assert_eq!(stopped["was_running"], true, "{stopped}");
    // The last live tab closing ends the obscura process.
    sleep(Duration::from_millis(500)).await;
    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    // A fresh obscura process reads the cookie back from its storage dir.
    let again = call("browser::sessions::start", json!({ "url": url }), 25_000).await;
    let again_id = again["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    let cookie = call(
        "browser::evaluate",
        json!({ "session_id": again_id, "expression": "document.cookie" }),
        15_000,
    )
    .await;
    assert!(
        cookie["value"]
            .as_str()
            .is_some_and(|c| c.contains("kept=1")),
        "cookie did not persist across the obscura restart: {cookie}"
    );
    call(
        "browser::sessions::stop",
        json!({ "session_id": again_id }),
        15_000,
    )
    .await;

    client.shutdown_async().await;
}

/// `engine: obscura` on a machine with none: the first tab's launch
/// downloads the pinned release into the (private, cold) cache, checks its
/// digest, and runs it; `browser::obscura::install` then has nothing to do.
/// Skips unless `BROWSER_TEST_OBSCURA_INSTALL=1` (a ~70 MB download) and
/// no `obscura` is on PATH.
#[tokio::test]
async fn obscura_installs_itself_on_first_launch() {
    if which::which("obscura").is_ok() {
        eprintln!("skipping: an obscura on PATH would win over the download");
        return;
    }
    let Some(h) = boot_lane(Lane::ObscuraInstall).await else {
        eprintln!("skipping: `iii` missing or BROWSER_TEST_OBSCURA_INSTALL unset");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            client
                .call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                })
                .await
                .expect("call failed")
        }
    };

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["ok"], false, "nothing installed yet: {doctor}");

    let url = serve_html("<!doctype html><title>installed</title><p>hi</p>");
    let started = call("browser::sessions::start", json!({ "url": url }), 300_000).await;
    let session_id = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    let title = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await;
    assert_eq!(title["value"], "installed", "{title}");

    let doctor = call("browser::doctor", json!({}), 10_000).await;
    assert_eq!(doctor["ok"], true, "{doctor}");
    assert!(
        doctor["chromium_path"]
            .as_str()
            .is_some_and(|p| std::path::Path::new(p).ends_with(
                std::path::Path::new("cache/obscura/0.2.8")
                    .join(browser::functions::doctor::OBSCURA_BINARY)
            )),
        "{doctor}"
    );
    let again = call("browser::obscura::install", json!({}), 60_000).await;
    assert_eq!(again["status"], "already-installed", "{again}");

    call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    client.shutdown_async().await;
}

/// Form fixture for the element table and the act guards: a text field, a
/// native select, a Save button that records both values in the title, a
/// disabled button, a password field, and a hidden full-page shield that
/// covers everything once shown.
const FORM_HTML: &str = r#"<!doctype html><title>form</title>
<style>#shield{position:fixed;inset:0;background:rgba(0,0,0,.3)}</style>
<form onsubmit="event.preventDefault()">
<label>Title <input id="summary" value="old"></label>
<label>Type <select id="kind"><option>Feature</option><option value="bug">Bug</option></select></label>
<button type="button" id="save" onclick="document.title='saved:'+document.getElementById('summary').value+':'+document.getElementById('kind').value">Save</button>
<button type="button" disabled>Archive</button>
<input type="password" aria-label="Secret" value="x">
</form>
<div id="host"></div>
<script>host.attachShadow({mode: 'open'}).innerHTML = '<button type="button" onclick="document.title=`shadow`">Shadow</button>';</script>
<div id="shield" hidden></div>"#;

fn element<'a>(table: &'a serde_json::Value, label: &str) -> &'a serde_json::Value {
    table["elements"]
        .as_array()
        .expect("elements array")
        .iter()
        .find(|e| e["label"] == label)
        .unwrap_or_else(|| panic!("no element labelled {label:?}: {table}"))
}

#[tokio::test]
async fn elements_table_guards_select_and_replace() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let try_call = |function_id: &str, payload: serde_json::Value| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(20_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let pending = try_call(function_id, payload);
        async move { pending.await.expect("call failed") }
    };

    let url = serve_html(FORM_HTML);
    let started = call("browser::sessions::start", json!({ "url": url })).await;
    let sid = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    let eval = |expression: &'static str| {
        let payload = json!({ "session_id": sid, "expression": expression });
        async move { call("browser::evaluate", payload).await["value"].clone() }
    };

    // one read: controls with refs and operations, disabled ones left out,
    // password values never exposed
    let table = call("browser::elements", json!({ "session_id": sid })).await;
    let title = element(&table, "Title");
    assert_eq!(title["value"], "old", "{table}");
    assert_eq!(title["operations"], json!(["type", "click"]), "{table}");
    let kind = element(&table, "Type");
    assert_eq!(kind["operations"], json!(["select"]), "{table}");
    assert_eq!(kind["options"], json!(["Feature", "Bug"]), "{table}");
    assert_eq!(element(&table, "Secret")["value"], "(set)", "{table}");
    assert!(
        !table["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["label"] == "Archive"),
        "a disabled button is not actionable: {table}"
    );
    let (title_ref, kind_ref, save_ref) = (
        title["ref"].as_str().unwrap().to_string(),
        kind["ref"].as_str().unwrap().to_string(),
        element(&table, "Save")["ref"].as_str().unwrap().to_string(),
    );

    // type by ref replaces the value; empty text clears it
    call(
        "browser::act",
        json!({ "session_id": sid, "action": "type", "ref": title_ref, "text": "" }),
    )
    .await;
    assert_eq!(eval("summary.value").await, "");
    let typed = call(
        "browser::act",
        json!({ "session_id": sid, "action": "type", "ref": title_ref, "text": "Hello" }),
    )
    .await;
    assert!(
        typed["detail"].as_str().unwrap().contains("replaced"),
        "{typed}"
    );
    assert_eq!(eval("summary.value").await, "Hello");

    // native select by label
    let selected = call(
        "browser::act",
        json!({ "session_id": sid, "action": "select", "ref": kind_ref, "option": "Bug" }),
    )
    .await;
    assert_eq!(selected["detail"], "selected 'Bug'", "{selected}");
    assert_eq!(eval("kind.value").await, "bug");

    // a covered button refuses the click instead of clicking the cover
    eval("shield.hidden = false").await;
    let covered = try_call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": save_ref }),
    )
    .await
    .expect_err("click on a covered element must be refused");
    assert!(
        covered.to_string().contains("covered by div#shield"),
        "{covered}"
    );
    eval("shield.hidden = true").await;
    call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": save_ref }),
    )
    .await;
    assert_eq!(eval("document.title").await, "saved:Hello:bug");

    // n refs work wherever refs do
    let dom = call(
        "browser::dom::read",
        json!({ "session_id": sid, "ref": save_ref }),
    )
    .await;
    assert_eq!(dom["root"]["tag"], "button", "{dom}");

    // snapshot refs still act (and pass the same guard)
    let snap = call("browser::snapshot", json!({ "session_id": sid })).await;
    let e_ref = snap["tree"]
        .as_str()
        .unwrap()
        .lines()
        .find(|l| l.contains("button \"Save\""))
        .and_then(|l| l.split("[ref=").nth(1))
        .and_then(|rest| rest.split(']').next())
        .expect("Save in snapshot")
        .to_string();
    eval("document.title = 'x'").await;
    call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": e_ref }),
    )
    .await;
    assert_eq!(eval("document.title").await, "saved:Hello:bug");

    // a control inside a shadow root is not "covered" by its host
    let shadow_ref = snap["tree"]
        .as_str()
        .unwrap()
        .lines()
        .find(|l| l.contains("button \"Shadow\""))
        .and_then(|l| l.split("[ref=").nth(1))
        .and_then(|rest| rest.split(']').next())
        .expect("Shadow in snapshot")
        .to_string();
    call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": shadow_ref }),
    )
    .await;
    assert_eq!(eval("document.title").await, "shadow");

    // navigation kills n refs, even once the new page is read and its own
    // controls are numbered
    call(
        "browser::navigate",
        json!({ "session_id": sid, "url": url }),
    )
    .await;
    let stale = try_call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": save_ref }),
    )
    .await
    .expect_err("an n ref from the previous document must not resolve");
    assert!(stale.to_string().contains("unknown ref"), "{stale}");
    let fresh = call("browser::elements", json!({ "session_id": sid })).await;
    assert_ne!(element(&fresh, "Save")["ref"], save_ref, "{fresh}");
    let (old_title, old_kind) = (title_ref.clone(), kind_ref.clone());
    for stale_ref in [&save_ref, &old_title, &old_kind] {
        let stale = try_call(
            "browser::act",
            json!({ "session_id": sid, "action": "click", "ref": stale_ref }),
        )
        .await
        .expect_err("an n ref from an earlier page must not name a control on this one");
        assert!(stale.to_string().contains("unknown ref"), "{stale}");
    }
    assert_eq!(eval("document.title").await, "form");

    // the scraping session closer refuses a tab id instead of a silent
    // `closed: false`, and names the function that closes it
    let mixed_up = try_call("browser::session-close", json!({ "session_id": sid }))
        .await
        .expect_err("session-close must not report an open tab as a no-op");
    assert!(
        mixed_up.to_string().contains("browser::sessions::stop"),
        "{mixed_up}"
    );

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// Back and forward return once the page is there, including a page the
/// back/forward cache restores, which never fires a load event (the call
/// used to sit out its whole 30 s timeout).
#[tokio::test]
async fn history_moves_return_promptly_even_from_the_back_forward_cache() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(25_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let a = serve_html("<!doctype html><title>a</title><p>page a</p>");
    let b = serve_html("<!doctype html><title>b</title><p>page b</p>");
    let started = call("browser::sessions::start", json!({ "url": a })).await;
    let sid = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    let eval = |expression: &'static str| {
        let payload = json!({ "session_id": sid, "expression": expression });
        async move { call("browser::evaluate", payload).await["value"].clone() }
    };
    // a move within the document (pushState, a fragment) returns too
    eval("history.pushState({}, '', '#two')").await;
    let t = std::time::Instant::now();
    let within = call(
        "browser::history",
        json!({ "session_id": sid, "action": "back" }),
    )
    .await;
    assert_eq!(within["url"], a, "{within}");
    assert!(
        t.elapsed().as_millis() < 10_000,
        "same-document back took {:?}",
        t.elapsed()
    );

    // survives only a back/forward-cache restore
    eval("window.kept = true").await;
    call("browser::navigate", json!({ "session_id": sid, "url": b })).await;

    let t = std::time::Instant::now();
    let back = call(
        "browser::history",
        json!({ "session_id": sid, "action": "back" }),
    )
    .await;
    let back_ms = t.elapsed().as_millis();
    assert_eq!(back["url"], a, "{back}");
    assert_eq!(eval("document.title").await, "a");
    let restored = eval("window.kept === true").await == json!(true);
    eprintln!("back took {back_ms} ms (back/forward cache: {restored})");
    assert!(back_ms < 10_000, "back took {back_ms} ms");

    let t = std::time::Instant::now();
    let forward = call(
        "browser::history",
        json!({ "session_id": sid, "action": "forward" }),
    )
    .await;
    assert_eq!(forward["url"], b, "{forward}");
    assert!(
        t.elapsed().as_millis() < 10_000,
        "forward took {:?}",
        t.elapsed()
    );

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// `d` refs name nodes from a tab counter: Chrome's own node ids restart in
/// the new renderer process a cross-site navigation gets, so naming refs by
/// them let a ref from the old page name an unrelated node on the new one.
#[tokio::test]
async fn dom_refs_never_name_a_node_on_another_page() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let try_call = |function_id: &str, payload: serde_json::Value| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(20_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let pending = try_call(function_id, payload);
        async move { pending.await.expect("call failed") }
    };
    fn refs(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
        out.push((
            node["ref"].as_str().unwrap_or_default().to_string(),
            node["tag"].as_str().unwrap_or_default().to_string(),
        ));
        for child in node["children"].as_array().into_iter().flatten() {
            refs(child, out);
        }
    }
    let read = |sid: String| async move {
        let tree = call(
            "browser::dom::read",
            json!({ "session_id": sid, "depth": 20 }),
        )
        .await;
        let mut out = Vec::new();
        refs(&tree["root"], &mut out);
        out
    };

    let a = serve_html(
        r#"<!doctype html><title>a</title><p>Alpha page</p><button onclick="document.title='alpha'">Alpha</button>"#,
    );
    let many: String = (0..60).map(|i| format!("<li>item {i}</li>")).collect();
    // localhost vs 127.0.0.1: another site, so another renderer process
    let b = serve_html(Box::leak(
        format!(
        r#"<!doctype html><title>b</title><ul>{many}</ul><button onclick="document.title='bravo'">Bravo</button>"#
    ).into_boxed_str(),
    ))
    .replace("127.0.0.1", "localhost");
    let started = call("browser::sessions::start", json!({ "url": a })).await;
    let sid = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();

    let on_a = read(sid.clone()).await;
    let alpha = on_a
        .iter()
        .find(|(_, tag)| tag == "button")
        .map(|(r, _)| r.clone())
        .expect("Alpha button");
    // a node read twice keeps its name
    assert_eq!(read(sid.clone()).await, on_a);

    call("browser::navigate", json!({ "session_id": sid, "url": b })).await;
    let on_b = read(sid.clone()).await;
    let a_names: std::collections::HashSet<&String> = on_a.iter().map(|(r, _)| r).collect();
    let reused: Vec<&(String, String)> = on_b.iter().filter(|(r, _)| a_names.contains(r)).collect();
    assert!(
        reused.is_empty(),
        "names from page A reused on page B: {reused:?}"
    );
    let stale = try_call(
        "browser::act",
        json!({ "session_id": sid, "action": "click", "ref": alpha }),
    )
    .await
    .expect_err("a ref from the previous page must not resolve");
    assert!(stale.to_string().contains("unknown ref"), "{stale}");
    let title = call(
        "browser::evaluate",
        json!({ "session_id": sid, "expression": "document.title" }),
    )
    .await;
    assert_eq!(title["value"], "b", "{title}");

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// A scripted `judge::evaluate`: select Bug, type the title, click Save,
/// then DONE once the page title says saved. Answers every head the way a
/// real judge does, but only the chosen operation's head matters. Like a
/// small judge, it calls DONE as soon as the fields match (before Save);
/// its `complete` check says no until the page shows the save.
fn scripted_judge(request: &serde_json::Value) -> serde_json::Value {
    let evaluation = &request["evaluations"][0];
    let state = &evaluation["state"];
    let questions = &evaluation["questions"];
    let pick = |question: &str, choice: &str| {
        let probabilities: serde_json::Map<String, serde_json::Value> =
            questions[question]["criteria"]
                .as_object()
                .expect("choice criteria")
                .keys()
                .map(|k| (k.clone(), json!(if k == choice { 1.0 } else { 0.0 })))
                .collect();
        json!({ "type": "choice", "choice": choice, "probabilities": probabilities, "confidence": 0.9 })
    };
    let field = |label: &str| {
        state["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["label"] == label)
            .cloned()
            .unwrap_or_else(|| panic!("no {label} in {state}"))
    };
    let (kind, title, save) = (field("Type"), field("Title"), field("Save"));
    let r = |e: &serde_json::Value| e["ref"].as_str().unwrap().to_string();
    let (operation, head) = if state["page"]["title"]
        .as_str()
        .unwrap()
        .starts_with("saved")
    {
        ("DONE", None)
    } else if kind["value"] != "Bug" {
        ("SELECT", Some(("select_target", format!("{}:2", r(&kind)))))
    } else if title["value"] != "Crash on save" {
        ("TYPE_TEXT", Some(("type_text_target", r(&title))))
    } else {
        ("CLICK", Some(("click_target", r(&save))))
    };
    let saved = operation == "DONE";
    let mut answers = serde_json::Map::new();
    if operation == "CLICK" {
        // premature DONE, Save the runner-up
        let mut premature = pick("operation", "DONE");
        premature["probabilities"]["DONE"] = json!(0.6);
        premature["probabilities"]["CLICK"] = json!(0.4);
        answers.insert("operation".into(), premature);
    } else {
        answers.insert("operation".into(), pick("operation", operation));
    }
    if let Some((question, target)) = head {
        answers.insert(question.into(), pick(question, &target));
    }
    if questions.get("complete").is_some() {
        answers.insert(
            "complete".into(),
            json!({ "type": "noul", "noul": if saved { 0.95 } else { 0.05 } }),
        );
    }
    json!({
        "status": "ok",
        "model": "scripted",
        "results": { evaluation["id"].as_str().unwrap(): { "answers": answers } },
        "stats": { "attempts": 1, "requests": 1, "questions": answers.len(),
                   "input_tokens": 0, "output_tokens": 0, "elapsed_ms": 1, "usage_complete": false },
    })
}

#[tokio::test]
async fn run_drives_a_form_with_the_judge_and_asks_for_missing_text() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let requests = Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
    {
        let requests = requests.clone();
        client.register_function(
            "judge::evaluate",
            RegisterFunction::new_async(move |request: serde_json::Value| {
                let requests = requests.clone();
                async move {
                    let reply = scripted_judge(&request);
                    requests.lock().unwrap().push(request);
                    Ok::<_, iii_sdk::errors::Error>(reply)
                }
            }),
        );
    }
    sleep(Duration::from_millis(800)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let url = serve_html(FORM_HTML);
    let started = call("browser::sessions::start", json!({ "url": url })).await;
    let sid = started["session_id"].as_str().unwrap().to_string();
    let goal = "File a Bug with the given title and save it.";

    // no inputs: the select happens, then the run hands the text back
    let first = call("browser::run", json!({ "session_id": sid, "goal": goal })).await;
    assert_eq!(first["status"], "needs_text", "{first}");
    assert_eq!(first["steps"].as_array().unwrap().len(), 1, "{first}");
    assert_eq!(first["steps"][0]["operation"], "SELECT", "{first}");
    assert_eq!(first["steps"][0]["option"], "Bug", "{first}");
    assert_eq!(first["needs_text"]["label"], "Title", "{first}");

    // with the text: type, click, done — one call
    let n = requests.lock().unwrap().len();
    // this call comes from a session whose judge is semif: every judge
    // request of the run must name it
    let semif = opentelemetry::baggage::BaggageExt::current_with_baggage(vec![
        opentelemetry::KeyValue::new(judge_contract::PROVIDER_BAGGAGE_KEY, "semif"),
    ]);
    let second = opentelemetry::context::FutureExt::with_context(
        call(
            "browser::run",
            json!({ "session_id": sid, "goal": goal, "inputs": { "title": "Crash on save" } }),
        ),
        semif,
    )
    .await;
    assert_eq!(second["status"], "done", "{second}");
    let ops: Vec<&str> = second["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["operation"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["TYPE_TEXT", "CLICK"], "{second}");
    assert_eq!(
        second["page"]["title"], "saved:Crash on save:bug",
        "{second}"
    );

    let requests = requests.lock().unwrap().clone();
    // the session's provider rides every request of that run, and only it
    assert!(requests[..n].iter().all(|r| r.get("provider").is_none()));
    assert!(requests[n..].iter().all(|r| r["provider"] == "semif"));
    // input values never reach the judge (until the page itself shows them)
    assert!(
        !requests[n]["evaluations"][0]["state"]
            .to_string()
            .contains("Crash on save")
    );
    // each request asks the operation, the completion check, and one head
    // per offered operation
    let heads: Vec<&String> = requests[n]["evaluations"][0]["questions"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(
        heads,
        [
            "click_target",
            "complete",
            "operation",
            "select_target",
            "type_text_target"
        ]
    );
    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

#[tokio::test]
async fn run_without_a_judge_returns_the_page_and_touches_nothing() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(30),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(20_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let started = call(
        "browser::sessions::start",
        json!({ "url": serve_html(FORM_HTML) }),
    )
    .await;
    let sid = started["session_id"].as_str().unwrap().to_string();
    let run = json!({ "session_id": sid, "goal": "save the form" });

    let first = call("browser::run", run.clone()).await;
    assert_eq!(first["status"], "judge_unavailable", "{first}");
    assert!(first["steps"].as_array().unwrap().is_empty(), "{first}");
    assert_eq!(first["page"]["title"], "form", "{first}");
    assert!(
        first["page"]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["label"] == "Save"),
        "the page table comes back so the caller can act: {first}"
    );
    // the outage pauses the judge: the next run does not wait on the bus
    let second = call("browser::run", run).await;
    assert!(
        second["reason"].as_str().unwrap().contains("paused"),
        "{second}"
    );
    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// Like `serve_html`, but a request for `/slow` answers after 1.2 s: a login
/// endpoint a submit waits on.
fn serve_html_with_slow_api(html: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let (kind, body) =
                    if request.starts_with("GET /slow") || request.starts_with("POST /slow") {
                        std::thread::sleep(Duration::from_millis(1200));
                        ("application/json", r#"{"ok":false}"#)
                    } else {
                        ("text/html; charset=utf-8", html)
                    };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    format!("http://{addr}/")
}

/// A login whose submit hides the form behind "Entrando…" until the API
/// answers, then shows the error — fields labelled in Portuguese.
const LOGIN_HTML: &str = r#"<!doctype html><title>BeQuali</title>
<form id="f" onsubmit="event.preventDefault()">
<label>E-mail <input type="email" name="user_email"></label>
<label>Senha <input type="password" name="pw"></label>
<button type="button" id="go">Entrar</button>
</form>
<p id="msg"></p>
<script>
document.getElementById('go').onclick = async () => {
  const f = document.getElementById('f'), msg = document.getElementById('msg');
  f.hidden = true; msg.textContent = 'Entrando…';
  await fetch('/slow', { method: 'POST' });
  f.hidden = false; msg.textContent = 'E-mail ou senha inválidos';
};
</script>"#;

/// A judge that, like the live one, calls the goal done as soon as the
/// login was submitted: fills both fields, clicks Entrar, then DONE.
fn eager_login_judge(request: &serde_json::Value) -> serde_json::Value {
    let evaluation = &request["evaluations"][0];
    let state = &evaluation["state"];
    let questions = &evaluation["questions"];
    let pick = |question: &str, choice: &str| {
        let probabilities: serde_json::Map<String, serde_json::Value> =
            questions[question]["criteria"]
                .as_object()
                .expect("choice criteria")
                .keys()
                .map(|k| (k.clone(), json!(if k == choice { 1.0 } else { 0.0 })))
                .collect();
        json!({ "type": "choice", "choice": choice, "probabilities": probabilities, "confidence": 0.9 })
    };
    let text = state["page"]["text"].as_str().unwrap_or_default();
    let field = |label: &str| {
        state["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["label"] == label)
            .cloned()
    };
    let mut answers = serde_json::Map::new();
    let submitted = text.contains("Entrando") || text.contains("inválidos");
    let target = if submitted {
        None
    } else if field("E-mail").is_some_and(|e| e.get("value").is_none()) {
        Some(("TYPE_TEXT", "type_text_target", field("E-mail").unwrap()))
    } else if field("Senha").is_some_and(|e| e.get("value").is_none()) {
        Some(("TYPE_TEXT", "type_text_target", field("Senha").unwrap()))
    } else {
        Some(("CLICK", "click_target", field("Entrar").unwrap()))
    };
    match target {
        None => {
            answers.insert("operation".into(), pick("operation", "DONE"));
            // eager all the way: its completion check agrees
            answers.insert("complete".into(), json!({ "type": "noul", "noul": 0.9 }));
        }
        Some((operation, head, element)) => {
            answers.insert("operation".into(), pick("operation", operation));
            if questions.get(head).is_some() {
                answers.insert(head.into(), pick(head, element["ref"].as_str().unwrap()));
            }
        }
    }
    json!({
        "status": "ok",
        "model": "scripted",
        "results": { evaluation["id"].as_str().unwrap(): { "answers": answers } },
        "stats": { "attempts": 1, "requests": 1, "questions": answers.len(),
                   "input_tokens": 0, "output_tokens": 0, "elapsed_ms": 1, "usage_complete": false },
    })
}

#[tokio::test]
async fn run_waits_for_the_submit_it_triggered_and_matches_inputs_by_field() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    client.register_function(
        "judge::evaluate",
        RegisterFunction::new_async(|request: serde_json::Value| async move {
            Ok::<_, iii_sdk::errors::Error>(eager_login_judge(&request))
        }),
    );
    sleep(Duration::from_millis(800)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let started = call(
        "browser::sessions::start",
        json!({ "url": serve_html_with_slow_api(LOGIN_HTML) }),
    )
    .await;
    let sid = started["session_id"].as_str().unwrap().to_string();

    // `email` / `password` reach "E-mail" / "Senha" through the label and
    // the field type; the run ends on the login's answer, not on "Entrando…"
    let run = call(
        "browser::run",
        json!({ "session_id": sid, "goal": "Log in.",
                "inputs": { "email": "a@b.test", "password": "pw" } }),
    )
    .await;
    assert_eq!(run["status"], "done", "{run}");
    let ops: Vec<&str> = run["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["operation"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["TYPE_TEXT", "TYPE_TEXT", "CLICK"], "{run}");
    let text = run["page"]["text"].as_str().unwrap();
    assert!(text.contains("E-mail ou senha inválidos"), "{run}");
    assert!(!text.contains("Entrando"), "{run}");
    assert_eq!(run["page"]["busy"], false, "{run}");

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// A page that registers a network-first service worker at `/sw.js`, the
/// shape of the console's own. The worker has a fetch handler, so Chromium
/// must start it for every navigation in its scope.
fn serve_service_worker_site() -> String {
    const PAGE: &str = "<!doctype html><title>sw</title>\
        <script>navigator.serviceWorker.register('/sw.js')</script><p>sw page</p>";
    const WORKER: &str = "self.addEventListener('install', () => self.skipWaiting());\n\
        self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));\n\
        self.addEventListener('fetch', (e) => {\n\
          if (e.request.mode === 'navigate') e.respondWith(fetch(e.request));\n\
        });\n";
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let (kind, body) = if request.starts_with("GET /sw.js") {
                    ("text/javascript", WORKER)
                } else {
                    ("text/html; charset=utf-8", PAGE)
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    format!("http://{addr}/")
}

/// A server that accepts every connection and never answers: a document
/// load that cannot finish.
fn serve_stalled() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    format!("http://{addr}/")
}

/// chromiumoxide auto-attaches child targets with waitForDebuggerOnStart
/// and then resumes and detaches a service worker back to back, which leaves
/// it paused: a navigation that has to start a registered service worker
/// hung until Chromium killed the worker (60-90 s) and failed at
/// chromiumoxide's fixed 30 s, and a fresh registration never finished
/// installing. The worker must start unpaused.
#[tokio::test]
async fn navigation_through_a_registered_service_worker_loads_promptly() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let site = serve_service_worker_site();

    let first = call("browser::sessions::start", json!({}))
        .await
        .expect("start");
    let first_id = first["session_id"].as_str().expect("id").to_string();
    let nav = call(
        "browser::navigate",
        json!({ "session_id": first_id, "url": site, "timeout_ms": 20_000 }),
    )
    .await
    .expect("first navigate");
    assert_eq!(nav["ok"], true, "{nav}");
    let ready = call(
        "browser::evaluate",
        json!({
            "session_id": first_id,
            "expression": "(async () => { \
                for (const end = Date.now() + 15000; Date.now() < end;) { \
                  const r = await navigator.serviceWorker.getRegistration(); \
                  if (r && r.active && r.active.state === 'activated') return 'activated'; \
                  await new Promise(s => setTimeout(s, 100)); \
                } \
                return 'not ready'; })()",
            "timeout_ms": 20_000,
        }),
    )
    .await
    .expect("evaluate");
    assert_eq!(ready["value"], "activated", "{ready}");

    // Closing the only tab closes the browser: the registration stays in
    // the profile, the worker no longer runs, and the next load starts it.
    call("browser::sessions::stop", json!({ "session_id": first_id }))
        .await
        .expect("stop");
    let second = call("browser::sessions::start", json!({}))
        .await
        .expect("start again");
    let second_id = second["session_id"].as_str().expect("id").to_string();
    let started = std::time::Instant::now();
    let nav = call(
        "browser::navigate",
        json!({ "session_id": second_id, "url": site, "timeout_ms": 20_000 }),
    )
    .await;
    let elapsed = started.elapsed();
    eprintln!("navigation through the service worker took {elapsed:?}: {nav:?}");
    let nav = nav.expect("second navigate");
    assert_eq!(nav["ok"], true, "{nav}");
    assert_eq!(nav["timed_out"], false, "{nav}");
    assert!(elapsed < Duration::from_secs(10), "took {elapsed:?}");
    let controlled = call(
        "browser::evaluate",
        json!({
            "session_id": second_id,
            "expression": "navigator.serviceWorker.controller !== null",
        }),
    )
    .await
    .expect("evaluate controller");
    assert_eq!(controlled["value"], true, "{controlled}");

    call(
        "browser::sessions::stop",
        json!({ "session_id": second_id }),
    )
    .await
    .expect("stop");
    client.shutdown_async().await;
}

/// `timeout_ms` bounds the whole navigation, not only the wait after it: a
/// load that cannot finish answers `timed_out: true` on time and leaves the
/// tab open, and `sessions::start` keeps such a tab instead of closing it.
#[tokio::test]
async fn a_stalled_load_times_out_on_budget_and_keeps_the_tab() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let stalled = serve_stalled();

    let opened = call("browser::sessions::start", json!({}))
        .await
        .expect("start");
    let id = opened["session_id"].as_str().expect("id").to_string();
    let started = std::time::Instant::now();
    let nav = call(
        "browser::navigate",
        json!({ "session_id": id, "url": stalled, "timeout_ms": 2_000 }),
    )
    .await;
    let elapsed = started.elapsed();
    eprintln!("stalled navigate with timeout_ms 2000 took {elapsed:?}: {nav:?}");
    let nav = nav.expect("navigate");
    assert_eq!(nav["timed_out"], true, "{nav}");
    assert!(elapsed < Duration::from_secs(10), "took {elapsed:?}");

    // sessions::start has no timeout_ms: the default budget bounds its load.
    let started = std::time::Instant::now();
    let opened = call("browser::sessions::start", json!({ "url": stalled })).await;
    eprintln!(
        "stalled sessions::start took {:?}: {opened:?}",
        started.elapsed()
    );
    let opened = opened.expect("start on a stalled url");
    assert_eq!(opened["timed_out"], true, "{opened}");
    let stalled_id = opened["session_id"].as_str().expect("id").to_string();

    // Chromium holds Runtime.evaluate while a navigation is pending: a tab
    // still loading must not hold up the tab list's title reads.
    let started = std::time::Instant::now();
    let listed = timeout(
        Duration::from_secs(10),
        call("browser::sessions::list", json!({})),
    )
    .await
    .unwrap_or_else(|_| panic!("sessions::list hung behind a loading tab"))
    .expect("list");
    eprintln!("sessions::list took {:?}", started.elapsed());
    let listed_ids: Vec<_> = listed["sessions"]
        .as_array()
        .expect("sessions")
        .iter()
        .filter_map(|s| s["session_id"].as_str())
        .collect();
    assert!(listed_ids.contains(&stalled_id.as_str()), "{listed}");

    // Both tabs are still open, their loads still running.
    for sid in [id, stalled_id] {
        let stopped = call("browser::sessions::stop", json!({ "session_id": sid }))
            .await
            .expect("stop");
        assert_eq!(stopped["was_running"], true, "{stopped}");
    }
    client.shutdown_async().await;
}

/// A loopback site with a page at `/` and a file at `/report.csv` served
/// as an attachment: a url a browser downloads instead of loading.
fn serve_page_and_attachment() -> String {
    const PAGE: &str = "<!doctype html><title>start</title><p>start page</p>";
    const FILE: &str = "a,b\n1,2\n";
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let response = if request.starts_with("GET /report.csv") {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
                         Content-Disposition: attachment; filename=\"report.csv\"\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{FILE}",
                        FILE.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{PAGE}",
                        PAGE.len()
                    )
                };
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    format!("http://{addr}/")
}

/// An agent's reload and a file's address opened in a tab that shows the answer
/// to a form do not send the form again.
#[tokio::test]
async fn an_agent_never_sends_a_form_again() {
    use std::io::{Read, Write};
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let site = format!("http://{}/", listener.local_addr().expect("local addr"));
    let orders = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let placed = orders.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let placed = placed.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                if request.starts_with("POST ") {
                    placed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                let (kind, extra, body) = if request.starts_with("GET /report.csv") {
                    let extra = "Content-Disposition: attachment; filename=\"report.csv\"\r\n";
                    ("application/octet-stream", extra, "a,b\n")
                } else {
                    let form = "<title>shop</title><form method=post action=/order><button id=b>Order</button></form>";
                    ("text/html", "", form)
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &str, payload: serde_json::Value| {
        let request = CallRequest {
            function_id: function_id.into(),
            payload,
            action: None,
            timeout_ms: Some(50_000),
        };
        let client = client.clone();
        async move {
            timeout(Duration::from_secs(60), client.call(request))
                .await
                .expect("call timed out")
        }
    };
    let call = |client: &IIIClient, function_id: &str, payload: serde_json::Value| {
        let answer = try_call(client, function_id, payload);
        async move { answer.await.expect("call") }
    };
    let tab = call(&person, "browser::sessions::start", json!({ "url": site })).await;
    let id = &tab["session_id"];
    let order = json!({ "session_id": id, "expression": "b.click()" });
    call(&person, "browser::evaluate", order).await;
    timeout(Duration::from_secs(20), async {
        while orders.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the person's own order");
    let address = json!({ "session_id": id, "expression": "location.pathname" });
    timeout(Duration::from_secs(20), async {
        // While the page changes, a read can fail.
        while !matches!(try_call(&person, "browser::evaluate", address.clone()).await,
            Ok(out) if out["value"] == "/order")
        {
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the shop's answer");

    let file =
        json!({ "session_id": id, "url": format!("{site}report.csv"), "timeout_ms": 20_000 });
    let nav = call(&agent, "browser::navigate", file).await;
    assert_eq!(nav["download"]["file_name"], "report.csv", "{nav}");
    let reload = json!({ "session_id": id, "action": "reload" });
    let again = call(&agent, "browser::history", reload.clone()).await;
    assert_eq!(again["url"], format!("{site}order"), "{again}");
    // A form sent again would arrive by now.
    sleep(Duration::from_secs(1)).await;
    assert_eq!(orders.load(std::sync::atomic::Ordering::SeqCst), 1);
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// QA 2026-11-16: typing a file's url in the address bar spun for 30 s and
/// said nothing. A url that downloads loads no page, so chromiumoxide held
/// the navigation to its own 30 s deadline (and every later one behind it).
/// `browser::navigate` must answer as soon as the download begins, name it,
/// leave the tab on its page, and leave the tab free for the next address.
#[tokio::test]
async fn navigating_to_a_file_downloads_it_and_frees_the_tab_at_once() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let site = serve_page_and_attachment();
    let opened = call("browser::sessions::start", json!({ "url": site }))
        .await
        .expect("start");
    let id = opened["session_id"].as_str().expect("id").to_string();

    let started = std::time::Instant::now();
    let nav = call(
        "browser::navigate",
        json!({ "session_id": id, "url": format!("{site}report.csv"), "timeout_ms": 20_000 }),
    )
    .await;
    let elapsed = started.elapsed();
    eprintln!("navigate to an attachment took {elapsed:?}: {nav:?}");
    let nav = nav.expect("navigate to the file");
    assert_eq!(nav["timed_out"], false, "{nav}");
    assert_eq!(nav["download"]["file_name"], "report.csv", "{nav}");
    assert_eq!(nav["url"], site, "the tab stays on its page: {nav}");
    assert!(elapsed < Duration::from_secs(10), "took {elapsed:?}");

    let guid = nav["download"]["guid"].as_str().expect("guid").to_string();
    let mut listed = serde_json::Value::Null;
    for _ in 0..50 {
        listed = call("browser::downloads::list", json!({ "session_id": id }))
            .await
            .expect("downloads list");
        let done = listed["downloads"].as_array().is_some_and(|all| {
            all.iter()
                .any(|d| d["guid"] == guid.as_str() && d["state"] == "completed")
        });
        if done {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    assert!(
        listed["downloads"].as_array().is_some_and(|all| all
            .iter()
            .any(|d| d["guid"] == guid.as_str() && d["state"] == "completed")),
        "{listed}"
    );

    // The next address loads at once, not after chromiumoxide's 30 s.
    let started = std::time::Instant::now();
    let next = call(
        "browser::navigate",
        json!({ "session_id": id, "url": format!("{site}again"), "timeout_ms": 20_000 }),
    )
    .await
    .expect("navigate after the download");
    let elapsed = started.elapsed();
    eprintln!("the next navigate took {elapsed:?}: {next}");
    assert_eq!(next["ok"], true, "{next}");
    assert_eq!(next["timed_out"], false, "{next}");
    assert!(elapsed < Duration::from_secs(10), "took {elapsed:?}");

    call("browser::sessions::stop", json!({ "session_id": id }))
        .await
        .expect("stop");
    client.shutdown_async().await;
}

/// A loopback server answering every path with a small page and recording
/// the paths it was asked for.
fn serve_recording() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    serve_recording_on(TcpListener::bind("127.0.0.1:0").expect("bind loopback"))
}

fn serve_recording_on(listener: TcpListener) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let addr = listener.local_addr().expect("local addr");
    let log = seen.clone();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]);
            if let Some(path) = request.split_whitespace().nth(1) {
                log.lock().unwrap().push(path.to_string());
            }
            const PAGE: &str = "<!doctype html><title>fast</title><p>fast";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE}",
                PAGE.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (format!("http://{addr}"), seen)
}

/// chromiumoxide runs one `Page.navigate` per tab at a time and gives up on
/// one only at its own fixed 30 s. A navigation abandoned at `timeout_ms`
/// is still its current one, so a later navigate queued behind it, returned
/// `timed_out`, and was then sent to the tab long after, replacing whatever
/// page the caller had moved on to. A navigation that times out must never
/// reach the tab, and the tab must take a new one once chromiumoxide has
/// let go of the abandoned one.
#[tokio::test]
async fn a_navigation_that_timed_out_never_reaches_the_tab_later() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(90),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(80_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let stalled = serve_stalled();
    let (site, seen) = serve_recording();

    let opened = call("browser::sessions::start", json!({}))
        .await
        .expect("start");
    let id = opened["session_id"].as_str().expect("id").to_string();
    let started = std::time::Instant::now();
    let nav = call(
        "browser::navigate",
        json!({ "session_id": id, "url": stalled, "timeout_ms": 2_000 }),
    )
    .await
    .expect("stalled navigate");
    assert_eq!(nav["timed_out"], true, "{nav}");

    // chromiumoxide still holds the stalled navigation: this one cannot
    // start inside its budget, and must not start after it either.
    let nav = call(
        "browser::navigate",
        json!({ "session_id": id, "url": format!("{site}/early"), "timeout_ms": 3_000 }),
    )
    .await
    .expect("early navigate");
    eprintln!("early navigate at {:?}: {nav}", started.elapsed());
    assert_eq!(nav["timed_out"], true, "{nav}");

    let nav = call(
        "browser::navigate",
        json!({ "session_id": id, "url": format!("{site}/second"), "timeout_ms": 45_000 }),
    )
    .await
    .expect("second navigate");
    eprintln!("second navigate done at {:?}: {nav}", started.elapsed());
    assert_eq!(nav["ok"], true, "{nav}");
    assert_eq!(nav["timed_out"], false, "{nav}");
    assert_eq!(nav["url"], format!("{site}/second"), "{nav}");

    sleep(Duration::from_millis(500)).await;
    let href = call(
        "browser::evaluate",
        json!({ "session_id": id, "expression": "location.href" }),
    )
    .await
    .expect("evaluate");
    assert_eq!(href["value"], format!("{site}/second"), "{href}");
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.iter().any(|p| p == "/early"), "{seen:?}");

    call("browser::sessions::stop", json!({ "session_id": id }))
        .await
        .expect("stop");
    client.shutdown_async().await;
}

/// The tab strip hears the page instead of re-reading it: a title the page
/// sets after it loaded arrives as a call of `browser::on-session-updated`.
#[tokio::test]
async fn late_titles_arrive_as_events() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(40),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(35_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };

    let (titles_tx, mut titles) = tokio::sync::mpsc::unbounded_channel::<String>();
    client.register_function(
        "iii::browser-test::updated",
        RegisterFunction::new_async(move |event: serde_json::Value| {
            let titles_tx = titles_tx.clone();
            async move {
                if let Some(title) = event["output"]["title"].as_str() {
                    let _ = titles_tx.send(title.to_string());
                }
                Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
            }
        }),
    );

    let page = serve_html("<!doctype html><title>first</title><p>titled later</p>");
    let started = call("browser::sessions::start", json!({ "url": page })).await;
    let sid = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    // `sessions::start` answers before the worker's navigation pump records
    // the load, and that record reads `document.title` too: a title set
    // before it lands would be read there, not reported by the watcher. The
    // page has loaded, for this test, once its visit is in the history.
    let recorded = timeout(Duration::from_secs(20), async {
        loop {
            let history = call("browser::history::list", json!({ "session_id": sid })).await;
            if history["visits"][0]["url"] == page.as_str() {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(recorded.is_ok(), "the page's load was never recorded");
    let updated = client.observe(
        Source::function("browser::on-session-updated")
            .filters(json!({ "input.session_id": { "$eq": sid } }))
            .capture([Capture::Output]),
        "iii::browser-test::updated",
    );
    await_active(&updated).await;

    call(
        "browser::evaluate",
        json!({ "session_id": sid, "expression": "document.title = 'second'; true" }),
    )
    .await;
    let retitled = timeout(Duration::from_secs(10), async {
        while let Some(title) = titles.recv().await {
            if title == "second" {
                return true;
            }
        }
        false
    })
    .await;
    assert_eq!(
        retitled,
        Ok(true),
        "no session-updated carried the new title"
    );
    let history = call("browser::history::list", json!({ "session_id": sid })).await;
    assert_eq!(history["visits"][0]["title"], "second", "{history}");

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// Tabs sleep and expire on their own deadlines, with no sweep: an unused
/// tab sleeps `inactive_after_ms` after its last use (a call re-arms it),
/// and a `ttl_ms` tab closes when its lifetime is up.
#[tokio::test]
async fn idle_and_expired_tabs_go_on_their_own_deadlines() {
    let Some(h) = boot_seeded("browser:\n  inactive_after_ms: 2000\n").await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(40),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(35_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let (events_tx, mut events) = tokio::sync::mpsc::unbounded_channel::<serde_json::Value>();
    client.register_function(
        "iii::browser-test::lifecycle",
        RegisterFunction::new_async(move |event: serde_json::Value| {
            let events_tx = events_tx.clone();
            async move {
                let _ = events_tx.send(event["output"].clone());
                Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
            }
        }),
    );
    for function_id in ["browser::on-session-updated", "browser::on-session-stopped"] {
        let observer = client.observe(
            Source::function(function_id).capture([Capture::Output]),
            "iii::browser-test::lifecycle",
        );
        await_active(&observer).await;
    }

    let idle = call("browser::sessions::start", json!({})).await;
    let idle_id = idle["session_id"].as_str().expect("id").to_string();
    let expiring = call("browser::sessions::start", json!({ "ttl_ms": 1_000 })).await;
    let expiring_id = expiring["session_id"].as_str().expect("id").to_string();

    // A call 1s in re-arms the idle tab's deadline from that call.
    sleep(Duration::from_millis(1_000)).await;
    call(
        "browser::evaluate",
        json!({ "session_id": idle_id, "expression": "1" }),
    )
    .await;
    let used = std::time::Instant::now();

    let mut slept_after = None;
    let mut expired = false;
    let waited = timeout(Duration::from_secs(15), async {
        while let Some(event) = events.recv().await {
            let sid = event["session_id"].as_str().unwrap_or_default();
            if sid == idle_id && event["active"] == false {
                slept_after = Some(used.elapsed());
            }
            if sid == expiring_id && event["reason"] == "expired" {
                expired = true;
            }
            if slept_after.is_some() && expired {
                return;
            }
        }
    })
    .await;
    assert!(
        waited.is_ok(),
        "slept after {slept_after:?}, expired: {expired}"
    );
    let slept_after = slept_after.expect("idle tab slept");
    assert!(
        slept_after >= Duration::from_millis(1_500),
        "the call did not re-arm the idle deadline: slept {slept_after:?} after it"
    );

    let listed = call("browser::sessions::list", json!({})).await;
    let tabs = listed["sessions"].as_array().expect("sessions");
    let idle_tab = tabs
        .iter()
        .find(|t| t["session_id"] == idle_id.as_str())
        .expect("the idle tab is kept");
    assert_eq!(idle_tab["active"], false, "{idle_tab}");
    assert!(
        !tabs.iter().any(|t| t["session_id"] == expiring_id.as_str()),
        "{listed}"
    );

    call("browser::sessions::stop", json!({ "session_id": idle_id })).await;
    client.shutdown_async().await;
}

/// A configured executable that passes the resolver (it is executable) but
/// cannot run — a wrapper whose target is gone — must not read as `ok`.
#[cfg(unix)]
#[tokio::test]
async fn doctor_is_not_ok_when_the_executable_prints_no_version() {
    use std::os::unix::fs::PermissionsExt;

    let wrapper = std::env::temp_dir().join(format!(
        "browser-integration-wrapper-{}.sh",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::write(&wrapper, "#!/bin/sh\nexec /nonexistent/chrome \"$@\"\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let seed = format!(
        "browser:\n  executable: {}\n",
        serde_json::to_string(&wrapper.to_string_lossy()).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        let _ = std::fs::remove_file(&wrapper);
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let doctor = timeout(
        Duration::from_secs(30),
        client.call(CallRequest {
            function_id: "browser::doctor".into(),
            payload: json!({}),
            action: None,
            timeout_ms: Some(10_000),
        }),
    )
    .await
    .expect("call timed out")
    .expect("call failed");
    // Gone before the asserts, so a failing run leaves no script behind.
    let _ = std::fs::remove_file(&wrapper);

    assert_eq!(doctor["ok"], false, "{doctor}");
    assert!(doctor["chromium_version"].is_null(), "{doctor}");
    assert!(
        doctor["issues"]
            .as_array()
            .is_some_and(|issues| issues.iter().any(|i| i["what"]
                .as_str()
                .is_some_and(|what| what.contains("printed no version")))),
        "{doctor}"
    );

    client.shutdown_async().await;
}

/// A loopback HTTP forward proxy that answers every request itself with a
/// page titled `title`, recording each request line (`GET http://… HTTP/1.1`).
fn recording_http_proxy(title: &'static str) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                if let Some(line) = read_request_line(&mut stream) {
                    log.lock().unwrap().push(line);
                    answer_page(&mut stream, title);
                }
            });
        }
    });
    (format!("http://{addr}"), seen)
}

/// A loopback SOCKS5 proxy (no auth, CONNECT only) that answers every
/// tunnelled HTTP request itself with a page titled `title`, recording
/// `host:port request-line` for each.
fn recording_socks5_proxy(title: &'static str) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    recording_socks5_proxy_on(listener, title)
}

fn recording_socks5_proxy_on(
    listener: TcpListener,
    title: &'static str,
) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let addr = listener.local_addr().expect("local addr");
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
                let mut head = [0u8; 2];
                s.read_exact(&mut head).ok()?;
                let mut methods = vec![0u8; head[1] as usize];
                s.read_exact(&mut methods).ok()?;
                s.write_all(&[5, 0]).ok()?;
                let mut req = [0u8; 4];
                s.read_exact(&mut req).ok()?;
                let host = match req[3] {
                    1 => {
                        let mut ip = [0u8; 4];
                        s.read_exact(&mut ip).ok()?;
                        std::net::Ipv4Addr::from(ip).to_string()
                    }
                    3 => {
                        let mut len = [0u8; 1];
                        s.read_exact(&mut len).ok()?;
                        let mut name = vec![0u8; len[0] as usize];
                        s.read_exact(&mut name).ok()?;
                        String::from_utf8_lossy(&name).into_owned()
                    }
                    4 => {
                        let mut ip = [0u8; 16];
                        s.read_exact(&mut ip).ok()?;
                        std::net::Ipv6Addr::from(ip).to_string()
                    }
                    _ => return None,
                };
                let mut port = [0u8; 2];
                s.read_exact(&mut port).ok()?;
                let port = u16::from_be_bytes(port);
                s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).ok()?;
                let line = read_request_line(&mut s)?;
                log.lock().unwrap().push(format!("{host}:{port} {line}"));
                answer_page(&mut s, title);
                Some(())
            });
        }
    });
    (format!("socks5://{addr}"), seen)
}

fn read_request_line(stream: &mut std::net::TcpStream) -> Option<String> {
    use std::io::Read;
    // A speculative connection that never sends must not hold a thread.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut head = Vec::new();
    let mut buf = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        head.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&head);
    text.lines().next().map(str::to_string)
}

fn answer_page(stream: &mut std::net::TcpStream, title: &str) {
    use std::io::Write;
    let html = format!("<!doctype html><title>{title}</title><p>{title}</p>");
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        )
        .as_bytes(),
    );
}

/// An incognito tab opened with `proxy` sends its traffic through that
/// proxy (HTTP and SOCKS5), while a regular tab and a private tab without one
/// go direct and never reach it, as does a host on a tab's `proxy_bypass`.
/// `.test` never resolves, so a page that loads can only have come through
/// a proxy. A proxy outside
/// `allowed_proxies`, one on a regular tab, and one with a login are refused.
#[tokio::test]
async fn incognito_tab_through_its_own_proxy() {
    let (http_proxy, http_seen) = recording_http_proxy("via-http-proxy");
    let (socks_proxy, socks_seen) = recording_socks5_proxy("via-socks5-proxy");
    let seed = format!(
        "browser:\n  allowed_proxies:\n    - {}\n    - {}\n",
        serde_json::to_string(&http_proxy).unwrap(),
        serde_json::to_string(&socks_proxy).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let try_call = |function_id: &str, payload: serde_json::Value| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let try_call = &try_call;
        async move { try_call(function_id, payload).await.expect("call failed") }
    };
    let stop = |session_id: String| {
        let call = &call;
        async move {
            call(
                "browser::sessions::stop",
                json!({ "session_id": session_id }),
            )
            .await;
        }
    };
    let title = |session_id: String| {
        let call = &call;
        async move {
            let out = call(
                "browser::evaluate",
                json!({ "session_id": session_id, "expression": "document.title" }),
            )
            .await;
            out["value"].as_str().unwrap_or_default().to_string()
        }
    };

    // Each private tab leaves through the proxy it was opened with.
    let via_http = call(
        "browser::sessions::start",
        json!({ "incognito": true, "proxy": http_proxy, "url": "http://proxied.test/through-http" }),
    )
    .await;
    assert!(via_http["error"].is_null(), "{via_http}");
    let via_http_id = via_http["session_id"].as_str().expect("id").to_string();
    assert_eq!(title(via_http_id.clone()).await, "via-http-proxy");

    let via_socks = call(
        "browser::sessions::start",
        json!({ "incognito": true, "proxy": socks_proxy, "url": "http://proxied.test/through-socks" }),
    )
    .await;
    assert!(via_socks["error"].is_null(), "{via_socks}");
    let via_socks_id = via_socks["session_id"].as_str().expect("id").to_string();
    assert_eq!(title(via_socks_id.clone()).await, "via-socks5-proxy");

    // A regular tab and a private tab without a proxy go direct: the name
    // does not resolve, the tab shows Chromium's error page.
    for payload in [
        json!({ "url": "http://proxied.test/direct-regular" }),
        json!({ "incognito": true, "url": "http://proxied.test/direct-private" }),
    ] {
        let direct = call("browser::sessions::start", payload).await;
        assert!(direct["error"].is_string(), "{direct}");
        stop(direct["session_id"].as_str().expect("id").to_string()).await;
    }

    // A host on the tab's bypass list skips its proxy and goes direct.
    let bypassed = call(
        "browser::sessions::start",
        json!({
            "incognito": true,
            "proxy": http_proxy,
            "proxy_bypass": "bypassed.test",
            "url": "http://bypassed.test/skip"
        }),
    )
    .await;
    assert!(bypassed["error"].is_string(), "{bypassed}");
    // Closed again: past `max_sessions` live tabs an idle incognito tab
    // closes for good to make room.
    stop(bypassed["session_id"].as_str().expect("id").to_string()).await;

    // The first private tab keeps its proxy for later navigations.
    let again = call(
        "browser::navigate",
        json!({ "session_id": via_http_id, "url": "http://proxied.test/again" }),
    )
    .await;
    assert_eq!(again["ok"], true, "{again}");

    let http_seen = http_seen.lock().unwrap().clone();
    let socks_seen = socks_seen.lock().unwrap().clone();
    assert!(
        http_seen
            .iter()
            .any(|l| l.starts_with("GET http://proxied.test/through-http ")),
        "{http_seen:?}"
    );
    assert!(
        http_seen
            .iter()
            .any(|l| l.starts_with("GET http://proxied.test/again ")),
        "{http_seen:?}"
    );
    assert!(
        socks_seen
            .iter()
            .any(|l| l.starts_with("proxied.test:80 GET /through-socks ")),
        "{socks_seen:?}"
    );
    for line in http_seen.iter().chain(socks_seen.iter()) {
        assert!(
            !line.contains("direct-") && !line.contains("bypassed.test"),
            "a direct request reached a proxy: {line}"
        );
    }
    assert!(
        !http_seen.iter().any(|l| l.contains("through-socks")),
        "{http_seen:?}"
    );
    assert!(
        !socks_seen
            .iter()
            .any(|l| l.contains("through-http") || l.contains("again")),
        "{socks_seen:?}"
    );

    // Refused: a regular tab with a proxy, a proxy the operator did not
    // list, and one with a login (whose password the error never repeats).
    let regular = try_call("browser::sessions::start", json!({ "proxy": http_proxy })).await;
    let error = format!("{:?}", regular.expect_err("regular tab refused"));
    assert!(error.contains("incognito: true"), "{error}");
    let unlisted = try_call(
        "browser::sessions::start",
        json!({ "incognito": true, "proxy": "socks5://127.0.0.1:9" }),
    )
    .await;
    let error = format!("{:?}", unlisted.expect_err("unlisted proxy refused"));
    assert!(error.contains("not in `allowed_proxies`"), "{error}");
    let with_login = try_call(
        "browser::sessions::start",
        json!({
            "incognito": true,
            "proxy": http_proxy.replace("http://", "http://user:s3cret@")
        }),
    )
    .await;
    let error = format!("{:?}", with_login.expect_err("login refused"));
    assert!(error.contains("credentials"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");

    // Doctor counts the allowlist, never shows it.
    let doctor = call("browser::doctor", json!({})).await;
    assert_eq!(doctor["allowed_proxy_count"], 2, "{doctor}");

    client.shutdown_async().await;
}

/// Letter pages with different top and bottom bands, inset 12 points.
fn marked_letter_pdf() -> Vec<u8> {
    let page = |contents| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << >> /Contents {contents} 0 R >>"
        )
    };
    let fill = |top, bottom| {
        let stream = format!("{top} rg 12 744 588 36 re f {bottom} rg 12 12 588 36 re f");
        format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        )
    };
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_string(),
        page(4),
        fill("1 0 0", "0 0 1"),
        page(6),
        fill("0 1 0", "1 0 1"),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// A loopback listener that counts the connections it is offered, to show
/// that nothing reached it.
fn counting_listener() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            counter.fetch_add(1, Ordering::SeqCst);
            drop(stream);
        }
    });
    (format!("http://{addr}"), seen)
}

fn assert_pdf_page(out: &serde_json::Value, page: u32) -> Vec<u8> {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    assert_eq!(out["content"][0]["type"], "image", "{out}");
    assert_eq!(out["content"][0]["mime"], "image/png", "{out}");
    let png = STANDARD
        .decode(out["content"][0]["data"].as_str().expect("image data"))
        .expect("image is base64");
    assert_eq!(out["details"]["page"], page);
    assert!(out["details"]["requests_fulfilled"].as_u64() >= Some(1));
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .expect("a decodable PNG")
        .into_rgb8();
    // Ignore the thumbnail strip. Each band must span the centre of
    // the main page and appear in the expected top or bottom third.
    let (width, height) = image.dimensions();
    let bands = if page == 1 {
        [[255, 0, 0], [0, 0, 255]]
    } else {
        [[0, 255, 0], [255, 0, 255]]
    };
    for (colour, rows) in bands
        .into_iter()
        .zip([0..height / 3, 2 * height / 3..height])
    {
        let matches = rows
            .filter(|&y| (width / 2..width * 3 / 5).all(|x| image.get_pixel(x, y).0 == colour))
            .count();
        assert!(
            matches >= 8,
            "page {page} missing band {colour:?} ({matches} rows)"
        );
    }
    png
}

async fn pdf_harness() -> Option<Harness> {
    if required::required(which::which("iii").ok(), "`iii` on PATH").is_none()
        || !chromium_present()
    {
        eprintln!("skipping: `iii` or Chromium not available");
        return None;
    }
    if !private_home::in_child() {
        return None;
    }
    Some(
        boot_seeded("browser:\n  allowed_schemes: [http, https]\n  render_pdf_max_bytes: 100000\n")
            .await
            .expect("start the PDF test harness"),
    )
}

#[tokio::test]
async fn render_pdf_page_two_has_both_markers_after_a_short_settle() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    let Some(h) = pdf_harness().await else {
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let out = client.call(CallRequest {
        function_id: "browser::render-pdf-page".to_string(),
        payload: json!({"pdf": STANDARD.encode(marked_letter_pdf()), "page": 2, "format": "png", "settle_ms": 200}),
        action: None,
        timeout_ms: Some(90_000),
    }).await.expect("page 2 renders");
    assert_pdf_page(&out, 2);
    client.shutdown_async().await;
}

#[tokio::test]
async fn render_pdf_page_draws_bytes_without_file_urls_or_network() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    // `file` is off: the render must not need it.
    let Some(h) = pdf_harness().await else {
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let try_call = |payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(90),
                client.call(CallRequest {
                    function_id: "browser::render-pdf-page".to_string(),
                    payload,
                    action: None,
                    timeout_ms: Some(90_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let pdf = STANDARD.encode(marked_letter_pdf());
    let first = try_call(json!({ "pdf": pdf, "page": 1, "format": "png" }))
        .await
        .expect("page 1 renders");
    assert_pdf_page(&first, 1);
    let second = try_call(json!({ "pdf": pdf, "page": 2, "format": "png" }))
        .await
        .expect("page 2 renders");
    let last = assert_pdf_page(&second, 2);

    let past_end = try_call(json!({ "pdf": pdf, "page": 5, "format": "png" }))
        .await
        .expect("a page past the end renders");
    assert!(
        assert_pdf_page(&past_end, 5) == last,
        "page 5 should repeat page 2"
    );

    // Bytes that are not a PDF still go out as one: the page they describe
    // never runs, and nothing it names is fetched.
    let (leak_url, leaks) = counting_listener();
    let html = format!(
        "<html><body><img src=\"{leak_url}/img\"><script>fetch('{leak_url}/fetch')</script>\
         <iframe src=\"{leak_url}/frame\"></iframe></body></html>"
    );
    let invalid = try_call(json!({ "pdf": STANDARD.encode(html), "page": 1, "format": "png" }))
        .await
        .expect_err("invalid bytes must not return a screenshot of the viewer");
    assert!(format!("{invalid:?}").contains("PDF viewer"), "{invalid:?}");
    let again = try_call(json!({ "pdf": pdf, "page": 1, "format": "png" }))
        .await
        .expect("page 1 still renders");
    assert_pdf_page(&again, 1);
    assert_eq!(
        leaks.load(Ordering::SeqCst),
        0,
        "a request left the render context"
    );

    let zero = try_call(json!({ "pdf": pdf, "page": 0 })).await;
    let error = format!("{:?}", zero.expect_err("page 0 refused"));
    assert!(error.contains("1-based"), "{error}");

    let large = STANDARD.encode(vec![b'x'; 200_000]);
    let over = try_call(json!({ "pdf": large, "page": 1 })).await;
    let error = format!("{:?}", over.expect_err("over the limit"));
    assert!(error.contains("render_pdf_max_bytes"), "{error}");

    // A session is not involved: the tab list stays empty.
    let listed = timeout(
        Duration::from_secs(30),
        client.call(CallRequest {
            function_id: "browser::sessions::list".to_string(),
            payload: json!({}),
            action: None,
            timeout_ms: Some(30_000),
        }),
    )
    .await
    .expect("list timed out")
    .expect("list");
    assert_eq!(
        listed["sessions"].as_array().map(Vec::len),
        Some(0),
        "{listed}"
    );

    client.shutdown_async().await;
}

#[tokio::test]
async fn render_html_answers_over_the_bus_while_the_tabs_go_on() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    // Neither `file` nor `data` is allowed in a tab: a render needs neither.
    let Some(h) = pdf_harness().await else {
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &str, payload: serde_json::Value| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id,
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let render = |more: serde_json::Value| {
        let mut payload = json!({ "html": "<p id=it>Hi", "width": 390, "height": 844 });
        payload
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        call("browser::render-html", payload)
    };
    let started = call("browser::sessions::start", json!({}))
        .await
        .expect("a tab");
    let tab = started["session_id"].as_str().expect("session_id");

    // One page that never ends, and meanwhile the tab answers. Another page is
    // drawn too: beside it, or after it where the memory is for one.
    let ended = std::sync::atomic::AtomicBool::new(false);
    let (stuck, ()) = tokio::join!(
        async {
            let endless = json!({ "html": "<script>for (;;) {}</script>", "timeout_ms": 20_000 });
            let stuck = render(endless).await;
            ended.store(true, std::sync::atomic::Ordering::SeqCst);
            stuck
        },
        async {
            sleep(Duration::from_millis(1500)).await;
            for n in 0..3 {
                let sum = call(
                    "browser::evaluate",
                    json!({ "session_id": tab, "expression": format!("{n} + 1") }),
                )
                .await
                .expect("the tab answers");
                assert!(sum.to_string().contains(&(n + 1).to_string()), "{sum}");
            }
            assert!(
                !ended.load(std::sync::atomic::Ordering::SeqCst),
                "the tab waited for the page that never ends"
            );
            for _ in 0..3 {
                let measure = "document.getElementById('it').textContent";
                let drawn = render(json!({ "measure": measure, "scale": 2, "format": "webp" }))
                    .await
                    .expect("another page is drawn");
                assert_eq!(drawn["mime"], "image/webp");
                assert_eq!(
                    (&drawn["width"], &drawn["height"]),
                    (&json!(780), &json!(1688))
                );
                assert_eq!(drawn["page"], json!({ "width": 390, "height": 844 }));
                assert_eq!(drawn["measured"], "Hi");
                assert_eq!(drawn["errors"], json!([]));
            }
        }
    );
    let error = format!("{:?}", stuck.expect_err("a page that never ends"));
    assert!(error.contains("timeout:"), "{error}");

    // A picture near what a message can carry arrives whole.
    let noise = "<style>body{margin:0}</style><canvas id=it width=3840 height=2600></canvas><script>\
        const c = it.getContext('2d'); const d = c.createImageData(3840, 2600);\
        const w = new Uint32Array(d.data.buffer); let s = 1;\
        for (let i = 0; i < w.length; i++) { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; w[i] = s | 0xff000000 }\
        c.putImageData(d, 0, 0)</script>";
    let drawn = render(json!({ "html": noise, "width": 3840, "height": 2600 }))
        .await
        .expect("a heavy picture");
    let png = STANDARD
        .decode(drawn["data"].as_str().expect("data"))
        .expect("base64");
    assert!(png.len() > 25_000_000, "{} bytes", png.len());
    let picture = image::load_from_memory(&png).expect("a whole PNG");
    assert_eq!((picture.width(), picture.height()), (3840, 2600));

    for (more, code) in [
        (
            json!({ "width": 3840, "height": 3840, "scale": 3 }),
            "too_big:",
        ),
        (json!({ "width": 100 }), "bad_request:"),
        (
            json!({ "measure": "throw new Error('no')" }),
            "measure_failed:",
        ),
    ] {
        let error = format!("{:?}", render(more).await.expect_err(code));
        assert!(error.contains(code), "{error}");
    }

    // No page of a render is a tab.
    let listed = call("browser::sessions::list", json!({}))
        .await
        .expect("list");
    assert_eq!(
        listed["sessions"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    client.shutdown_async().await;
}

/// Exercise the context alone. No Fetch handler can mask a proxy bypass here.
#[tokio::test]
async fn render_pdf_context_rejects_requests_without_page_interception() {
    use browser::chromium;
    use browser::pdf_render::RenderProxy;
    use chromiumoxide::browser::{Browser, BrowserConfig};
    use chromiumoxide::cdp::browser_protocol::target::CreateTargetParams;
    use futures::StreamExt;

    if !chromium_present() || !private_home::in_child() {
        return;
    }
    let resolved = chromium::resolve_executable(&Default::default()).unwrap();
    let mut config = BrowserConfig::builder()
        .chrome_executable(&resolved.path)
        .user_data_dir(PathBuf::from(std::env::var_os("HOME").unwrap()).join("profile"))
        .new_headless_mode();
    if chromium::needs_no_sandbox(&resolved) {
        config = config.no_sandbox();
    }
    let (mut browser, mut handler) = Browser::launch(config.build().unwrap()).await.unwrap();
    let driver = tokio::spawn(async move { while let Some(Ok(_)) = handler.next().await {} });
    let proxy = RenderProxy::reserve().unwrap();
    let context = browser
        .create_browser_context(proxy.context_params().unwrap())
        .await
        .unwrap();
    let (local, hits) = counting_listener();
    // TEST-NET-1 is reserved for documentation. Require the specific proxy
    // error, since an unreachable destination alone proves nothing.
    for url in [local, "https://192.0.2.1/".to_string()] {
        let mut params = CreateTargetParams::new("about:blank");
        params.browser_context_id = Some(context.clone());
        params.new_window = Some(true);
        let page = browser.new_page(params).await.unwrap();
        let error = page.goto(url).await.expect_err("proxy refused").to_string();
        assert!(error.contains("ERR_PROXY_CONNECTION_FAILED"), "{error}");
    }
    browser.dispose_browser_context(context).await.unwrap();
    browser.close().await.unwrap();
    browser.wait().await.unwrap();
    driver.await.unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

/// A page that asks `other` for something in every way a page can: a frame,
/// a `fetch`, a socket and a popup; `/redirect` sends the tab there.
fn serve_page_reaching_for(other: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let other = other.to_string();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let response = if String::from_utf8_lossy(&buf[..n]).starts_with("GET /redirect") {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {other}/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            } else {
                let socket = other.replacen("http", "ws", 1);
                let page = format!(
                    "<!doctype html><title>reaching</title><iframe src='{other}/framed'></iframe>\
                     <script>fetch('{other}/fetched', {{ mode: 'no-cors' }}).catch(() => {{}});\
                     new WebSocket('{socket}/socketed'); window.open('{other}/popup');</script>"
                );
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                )
            };
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}")
}

/// What reached a service of this machine after a tab opened it, was
/// redirected to it, and sat on a page that asks for it in every way.
async fn reached_from_tabs(h: &Harness, page: &str, service: &str, seen: &Seen) -> Vec<String> {
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let port = service.rsplit(':').next().expect("port");
    for url in [
        format!("{service}/opened"),
        format!("http://a.localhost.:{port}/dotted"),
        format!("http://[::ffff:127.0.0.1]:{port}/mapped"),
        format!("{page}/redirect"),
        page.to_string(),
    ] {
        let tab = timeout(
            Duration::from_secs(60),
            client.call(CallRequest {
                function_id: "browser::sessions::start".into(),
                payload: json!({ "url": url }),
                action: None,
                timeout_ms: Some(60_000),
            }),
        )
        .await
        .expect("call timed out")
        .expect("start failed");
        // The page itself is reachable in both runs, or the rest proves nothing.
        if url == page {
            assert!(tab["error"].is_null(), "{tab}");
        }
    }
    sleep(Duration::from_secs(2)).await;
    client.shutdown_async().await;
    let mut paths = seen.lock().unwrap().clone();
    paths.retain(|path| path != "/favicon.ico");
    paths.sort();
    paths.dedup();
    paths
}

type Seen = Arc<std::sync::Mutex<Vec<String>>>;

/// `blocked_hosts` holds however a tab gets to an address, and
/// `allowed_hosts` keeps one host and port reachable on a blocked address.
#[tokio::test]
async fn no_tab_reaches_a_blocked_host() {
    // Without the setting every way leads there, so the page does ask.
    let (service, seen) = serve_recording();
    let page = serve_page_reaching_for(&service);
    let Some(open) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    assert_eq!(
        reached_from_tabs(&open, &page, &service, &seen).await,
        [
            "/dotted",
            "/fetched",
            "/framed",
            "/mapped",
            "/opened",
            "/popup",
            "/redirected",
            "/socketed"
        ]
    );
    drop(open);

    let (service, seen) = serve_recording();
    let page = serve_page_reaching_for(&service);
    let host = page.strip_prefix("http://").expect("http url");
    let blocked = format!(
        "browser:\n  blocked_hosts: ['127.*', localhost, '*.localhost', '::ffff:*']\n  allowed_hosts: ['{host}']\n"
    );
    let h = boot_seeded(&blocked).await.expect("booted before");
    let reached = reached_from_tabs(&h, &page, &service, &seen).await;
    assert!(reached.is_empty(), "{reached:?}");
}

/// A tab with a proxy leaves names to the proxy. A blocked name, port or
/// address must not reach it, whatever `proxy_bypass` the caller gives; every
/// other name and address still does, and none goes out directly.
#[tokio::test]
async fn a_blocked_host_never_reaches_a_tabs_proxy() {
    let (proxy, seen) = recording_socks5_proxy("via-proxy");
    let seed = format!(
        "browser:\n  allowed_proxies: ['{proxy}']\n  blocked_hosts: ['127.*', '*.inside.test', '*:3113', 'fd??:*']\n"
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    for (url, bypass, loads) in [
        ("http://outside.test/", None, true),
        ("http://console.inside.test/", None, false),
        ("http://outside.test:3113/", None, false),
        ("http://127.0.0.1:8099/", Some("<-loopback>"), false),
        ("http://console.inside.test./", None, false),
        ("http://100.64.0.1:3113/", Some("<-loopback>"), false),
        ("http://[fd00::1]/", None, false),
        ("http://203.0.113.5/", None, true),
        ("http://[2001:db8::5]/", None, true),
    ] {
        let mut payload = json!({ "incognito": true, "proxy": proxy, "url": url });
        if let Some(bypass) = bypass {
            payload["proxy_bypass"] = json!(bypass);
        }
        let tab = timeout(
            Duration::from_secs(60),
            client.call(CallRequest {
                function_id: "browser::sessions::start".into(),
                payload,
                action: None,
                timeout_ms: Some(60_000),
            }),
        )
        .await
        .expect("call timed out")
        .expect("start failed");
        assert_eq!(tab["error"].is_null(), loads, "{url}: {tab}");
        // Sent out directly, an address that answers nobody only takes long.
        assert!(!loads || tab["timed_out"] == false, "{url}: {tab}");
    }
    client.shutdown_async().await;
    let seen = seen.lock().unwrap().clone();
    let open = ["outside.test:80 ", "203.0.113.5:80 ", "2001:db8::5:80 "];
    for host in open {
        assert!(seen.iter().any(|line| line.starts_with(host)), "{seen:?}");
    }
    assert!(
        seen.iter()
            .all(|line| open.iter().any(|host| line.starts_with(host))),
        "{seen:?}"
    );
}

/// A page behind a certificate nobody trusts does not open, in a tab with the
/// person's sign-ins and in one without.
#[tokio::test]
async fn an_untrusted_certificate_opens_no_page() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let Ok(openssl) = which::which("openssl") else {
        eprintln!("skipping: `openssl` not available");
        return;
    };
    let dir = h.data_dir.join("site");
    std::fs::create_dir_all(&dir).expect("site dir");
    let made = std::process::Command::new(&openssl)
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        ])
        .args([
            "-subj",
            "/CN=localhost",
            "-keyout",
            "key.pem",
            "-out",
            "cert.pem",
        ])
        .current_dir(&dir)
        .output()
        .expect("openssl req");
    assert!(made.status.success(), "{made:?}");
    let port = {
        let free = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        free.local_addr().expect("local addr").port()
    };
    let mut site = std::process::Command::new(&openssl)
        .args([
            "s_server", "-www", "-quiet", "-key", "key.pem", "-cert", "cert.pem",
        ])
        .args(["-accept", &port.to_string()])
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("openssl s_server");
    timeout(Duration::from_secs(20), async {
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the site listens");
    // `s_server` serves one connection at a time, and Chromium opens spare ones
    // it says nothing on: only those that speak get through to it.
    let front = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let shown = front.local_addr().expect("local addr").port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut browser in front.incoming().flatten() {
            std::thread::spawn(move || {
                let mut hello = [0u8; 8192];
                let n = browser.read(&mut hello).unwrap_or(0);
                if n == 0 {
                    return;
                }
                let Ok(mut site) = std::net::TcpStream::connect(("127.0.0.1", port)) else {
                    return;
                };
                let _ = site.write_all(&hello[..n]);
                let (Ok(mut from), Ok(mut to)) = (site.try_clone(), browser.try_clone()) else {
                    return;
                };
                std::thread::spawn(move || {
                    let _ = std::io::copy(&mut from, &mut to);
                    let _ = to.shutdown(std::net::Shutdown::Both);
                });
                let _ = std::io::copy(&mut browser, &mut site);
                let _ = site.shutdown(std::net::Shutdown::Both);
            });
        }
    });
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let mut opened = Vec::new();
    for incognito in [false, true] {
        let call = client.call(CallRequest {
            function_id: "browser::sessions::start".into(),
            payload: json!({ "url": format!("https://localhost:{shown}/"), "incognito": incognito }),
            action: None,
            timeout_ms: Some(60_000),
        });
        let tab = timeout(Duration::from_secs(60), call).await;
        opened.push(tab.expect("call timed out").expect("start failed"));
    }
    let _ = site.kill();
    let _ = site.wait();
    client.shutdown_async().await;
    for tab in opened {
        let error = tab["error"].as_str().unwrap_or_default();
        assert!(error.contains("ERR_CERT_"), "{tab}");
    }
}

/// A worker the engine names `harness`, as an agent's calls arrive.
fn an_agent(h: &Harness) -> IIIClient {
    called(h, "harness")
}

/// A worker the engine knows by `name`.
fn called(h: &Harness, name: &str) -> IIIClient {
    register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(iii_sdk::runtime::WorkerMetadata {
                name: name.into(),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
}

/// An approved action does what the person was told, or nothing: the describer
/// names the site and the element the input lands on, and an agent's action is
/// refused when that is another one by the time it arrives, or when nobody
/// knows any more what was said and the gate would ask.
#[tokio::test]
async fn an_approved_click_does_what_the_person_was_told() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let url = serve_html(
        "<!doctype html><title>t</title>\
         <button id=a onclick=\"document.title += 'A'\">Save draft</button>\
         <button id=b onclick=\"document.title += 'B'\">Buy now</button>",
    );
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &'static str, payload: serde_json::Value| {
        let client = client.clone();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let tab = try_call(&person, "browser::sessions::start", json!({ "url": url }))
        .await
        .expect("start");
    let id = tab["session_id"].as_str().expect("id").to_string();
    let script = |expression: &str| {
        let payload = json!({ "session_id": id, "expression": expression });
        let call = try_call(&person, "browser::evaluate", payload);
        async move {
            let out = call.await.expect("evaluate");
            out["value"].as_str().unwrap_or_default().to_string()
        }
    };
    let ask = |arguments: &serde_json::Value| {
        let payload = json!({ "arguments": arguments });
        let call = try_call(&person, "browser::approval::act", payload);
        async move {
            let out = call.await.expect("describe");
            out["summary"].as_str().unwrap_or_default().to_string()
        }
    };
    let read = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let refs = &read["elements"];
    assert_eq!(refs[0]["label"], "Save draft", "{read}");
    let click = json!({ "session_id": id, "action": "click", "ref": refs[0]["ref"] });

    // Nobody was ever asked anything: there is no gate, and no one to ask.
    try_call(&agent, "browser::act", click.clone())
        .await
        .expect("no gate");
    assert_eq!(script("document.title").await, "tA");
    script("document.title = 't'").await;

    assert_eq!(
        ask(&click).await,
        "Click “Save draft” (button) on 127.0.0.1"
    );
    assert_eq!(script("document.title").await, "t", "asking must not click");
    try_call(&agent, "browser::act", click.clone())
        .await
        .expect("act");
    assert_eq!(script("document.title").await, "tA");

    // The button becomes another one under the same ref.
    ask(&click).await;
    script("a.textContent = 'Pay'").await;
    let again = json!({ "arguments": click, "again": true });
    let card = try_call(&person, "browser::approval::act", again)
        .await
        .expect("describe");
    assert!(card.to_string().contains("has changed"), "{card}");
    let refused = try_call(&agent, "browser::act", click.clone())
        .await
        .expect_err("a changed button must not be clicked");
    assert!(
        refused.to_string().contains("nothing was done"),
        "{refused}"
    );
    // Held twice, before and after a change: a yes may mean either.
    ask(&click).await;
    script("a.textContent = 'Save draft'").await;
    ask(&click).await;
    assert!(
        try_call(&agent, "browser::act", click.clone())
            .await
            .is_err()
    );
    // The page moves on to one that looks the same.
    ask(&click).await;
    let elsewhere = json!({ "session_id": id, "url": format!("{url}?second") });
    try_call(&person, "browser::navigate", elsewhere)
        .await
        .expect("navigate");
    assert!(try_call(&agent, "browser::act", click).await.is_err());
    assert_eq!(script("document.title").await, "t");

    // A key press goes to the focused element, whatever ref comes with it.
    let read = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let draft = &read["elements"][0]["ref"];
    script("b.focus()").await;
    let press = json!({ "session_id": id, "action": "press", "key": "Enter", "ref": draft });
    assert_eq!(
        ask(&press).await,
        "Press Enter in “Buy now” (button) on 127.0.0.1"
    );
    script("a.focus()").await;
    assert!(try_call(&agent, "browser::act", press).await.is_err());
    assert_eq!(script("document.title").await, "t");

    // Nobody was asked, as far as the worker knows, but a gate has asked
    // before: gone now, it is only down.
    let click = json!({ "session_id": id, "action": "click", "ref": draft });
    assert!(
        try_call(&agent, "browser::act", click.clone())
            .await
            .is_err()
    );
    assert_eq!(script("document.title").await, "t");
    // It says whether a person had to be asked.
    let verdict = Arc::new(std::sync::Mutex::new("needs_approval"));
    let says = verdict.clone();
    person.register_function(
        "approval::evaluate",
        RegisterFunction::new_async(move |asked: serde_json::Value| {
            let verdict = *says.lock().unwrap();
            async move {
                assert_eq!(asked["function_id"], "browser::act");
                Ok::<_, iii_sdk::errors::Error>(json!({ "verdict": verdict }))
            }
        }),
    );
    sleep(Duration::from_millis(500)).await;
    let refused = try_call(&agent, "browser::act", click.clone())
        .await
        .expect_err("an approval whose question is lost");
    assert!(refused.to_string().contains("no longer knows"), "{refused}");
    *verdict.lock().unwrap() = "allow";
    try_call(&agent, "browser::act", click.clone())
        .await
        .expect("the person chose Approve always");
    assert_eq!(script("document.title").await, "tA");
    // A person's own click asks nobody.
    *verdict.lock().unwrap() = "deny";
    try_call(&person, "browser::act", click)
        .await
        .expect("a person's click");
    assert_eq!(script("document.title").await, "tAA");
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// A question counts for the call it was asked about: the same call of another
/// caller makes the worker ask the gate, and the harness's still goes through.
#[tokio::test]
async fn a_question_counts_for_the_call_it_was_asked_about() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let url = serve_html(
        "<!doctype html><title>t</title>\
         <button onclick=\"document.title += 'A'\">Send</button>",
    );
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    let other = called(&h, "mcp-server");
    let evaluated = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counts = evaluated.clone();
    person.register_function(
        "approval::evaluate",
        RegisterFunction::new_async(move |_: serde_json::Value| {
            counts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async { Ok::<_, iii_sdk::errors::Error>(json!({ "verdict": "needs_approval" })) }
        }),
    );
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &'static str, payload: serde_json::Value| {
        let client = client.clone();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let tab = try_call(&person, "browser::sessions::start", json!({ "url": url }))
        .await
        .expect("start");
    let id = tab["session_id"].as_str().expect("id").to_string();
    let title = || {
        let payload = json!({ "session_id": id, "expression": "document.title" });
        let answer = try_call(&person, "browser::evaluate", payload);
        async move { answer.await.expect("evaluate")["value"].clone() }
    };
    let read = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let click = json!({ "session_id": id, "action": "click", "ref": read["elements"][0]["ref"] });
    try_call(
        &person,
        "browser::approval::act",
        json!({ "arguments": click }),
    )
    .await
    .expect("describe");

    try_call(&other, "browser::act", click.clone())
        .await
        .expect_err("nobody has said yes to this one");
    assert_eq!(evaluated.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(title().await, "t");
    try_call(&agent, "browser::act", click)
        .await
        .expect("the call that was asked about");
    assert_eq!(evaluated.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(title().await, "tA");
    for client in [agent, other, person] {
        client.shutdown_async().await;
    }
}

/// A control the page marks with `data-agent-confirm` brings its sentence to
/// the gate that asks, however the action reaches it. An agent's click on one
/// nobody was shown tells the gate so, and one approval of a run is not enough.
#[tokio::test]
async fn a_marked_control_brings_its_sentence() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let url = serve_html(
        "<!doctype html><title>t</title><body style=\"margin:0\">\
         <button id=a onclick=\"document.title += 'A'\">Refresh</button>\
         <button id=b data-agent-confirm=\"Deletes the bucket\" onclick=\"document.title += 'B'\">Delete</button>\
         <form onsubmit=\"document.title += 'C'; return false\"><input id=c aria-label=\"Amount\">\
         <button data-agent-confirm=\"Sends the money\">Send</button></form>\
         <div style=\"height:3000px\"></div>\
         <button id=d data-agent-confirm=\"Far below\">Last</button>",
    );
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &'static str, payload: serde_json::Value| {
        let client = client.clone();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                }),
            )
            .await
            .expect("call timed out")
        }
    };
    let tab = try_call(&person, "browser::sessions::start", json!({ "url": url }))
        .await
        .expect("start");
    let id = tab["session_id"].as_str().expect("id").to_string();
    let script = |expression: &str| {
        let payload = json!({ "session_id": id, "expression": expression });
        let call = try_call(&person, "browser::evaluate", payload);
        async move { call.await.expect("evaluate")["value"].clone() }
    };
    let check = |arguments: &serde_json::Value| {
        let payload = json!({ "arguments": arguments, "check": true });
        let call = try_call(&person, "browser::approval::act", payload);
        async move { call.await.expect("describe") }
    };
    // Only what is in view is listed; a ref read further down holds after
    // scrolling back.
    script("scrollTo(0, document.documentElement.scrollHeight)").await;
    let below = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    script("scrollTo(0, 0)").await;
    let read = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let on = |label: &str, action: &str| {
        let element = [&read, &below]
            .into_iter()
            .filter_map(|page| page["elements"].as_array())
            .flatten()
            .find(|e| e["label"] == label)
            .unwrap_or_else(|| panic!("no {label} in {read} or {below}"));
        json!({ "session_id": id, "action": action, "ref": element["ref"] })
    };

    // No mark: no sentence, and the call is not kept, so it goes on although
    // the button says something else by then.
    let refresh = on("Refresh", "click");
    assert!(check(&refresh).await.get("needs_human").is_none());
    script("a.textContent = 'Reload'").await;
    try_call(&agent, "browser::act", refresh)
        .await
        .expect("nobody was asked");
    assert_eq!(script("document.title").await, "tA");

    // A mark: what the person was told is what happens, or nothing.
    let delete = on("Delete", "click");
    let told = check(&delete).await;
    assert_eq!(told["needs_human"], "Deletes the bucket");
    assert_eq!(told["summary"], "Click “Delete” (button) on 127.0.0.1");
    try_call(&agent, "browser::act", delete.clone())
        .await
        .expect("act");
    assert_eq!(script("document.title").await, "tAB");
    check(&delete).await;
    script("b.dataset.agentConfirm = 'Deletes everything'").await;
    try_call(&agent, "browser::act", delete.clone())
        .await
        .expect_err("another sentence was never shown to anybody");

    // Nobody was shown this one: the gate hears the sentence and decides.
    let heard = Arc::new(std::sync::Mutex::new(None));
    let hears = heard.clone();
    person.register_function(
        "approval::evaluate",
        RegisterFunction::new_async(move |asked: serde_json::Value| {
            *hears.lock().unwrap() = Some(asked["needs_human"].clone());
            async move { Ok::<_, iii_sdk::errors::Error>(json!({ "verdict": "needs_approval" })) }
        }),
    );
    sleep(Duration::from_millis(500)).await;
    let refused = try_call(&agent, "browser::act", delete)
        .await
        .expect_err("nobody was shown the sentence");
    assert!(refused.to_string().contains("needs_human"), "{refused}");
    assert_eq!(*heard.lock().unwrap(), Some(json!("Deletes everything")));
    assert_eq!(script("document.title").await, "tAB");

    // By coordinates, with Enter in the form's field, and out of view without
    // moving the page. Typing and pointing set nothing off.
    let at =
        script("(() => { const r = b.getBoundingClientRect(); return [r.x + 5, r.y + 5]; })()")
            .await;
    let by_point = json!({ "session_id": id, "action": "click", "x": at[0], "y": at[1] });
    assert_eq!(check(&by_point).await["needs_human"], "Deletes everything");
    script("c.focus()").await;
    let enter = json!({ "session_id": id, "action": "press", "key": "Enter" });
    assert_eq!(check(&enter).await["needs_human"], "Sends the money");
    assert_eq!(
        check(&on("Last", "click")).await["needs_human"],
        "Far below"
    );
    assert_eq!(script("scrollY").await, 0);
    let onto =
        json!({ "session_id": id, "action": "drag", "x": 5, "y": 5, "x2": at[0], "y2": at[1] });
    assert_eq!(check(&onto).await["needs_human"], "Deletes everything");
    for quiet in [on("Delete", "hover"), on("Amount", "type")] {
        assert!(check(&quiet).await.get("needs_human").is_none());
    }
    assert_eq!(script("document.title").await, "tAB");
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// One approval of a whole run says nothing about a button the page marks: an
/// agent's run stops before it. A person's run goes on.
#[tokio::test]
async fn a_run_stops_before_a_marked_control() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let person = register_worker(&h.engine_ws, InitOptions::default());
    person.register_function(
        "judge::evaluate",
        RegisterFunction::new_async(|request: serde_json::Value| async move {
            Ok::<_, iii_sdk::errors::Error>(scripted_judge(&request))
        }),
    );
    let agent = an_agent(&h);
    sleep(Duration::from_millis(800)).await;
    let call = |client: &IIIClient, function_id: &'static str, payload: serde_json::Value| {
        let client = client.clone();
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(50_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let url = serve_html(FORM_HTML);
    let tab = call(&person, "browser::sessions::start", json!({ "url": url })).await;
    let id = tab["session_id"].as_str().unwrap().to_string();
    let script = |expression: &str| {
        let payload = json!({ "session_id": id, "expression": expression });
        let answer = call(&person, "browser::evaluate", payload);
        async move { answer.await["value"].clone() }
    };
    script("save.dataset.agentConfirm = 'Files the bug'").await;
    let run = json!({
        "session_id": id,
        "goal": "File a Bug with the given title and save it.",
        "inputs": { "title": "Crash on save" },
    });
    let stopped = call(&agent, "browser::run", run.clone()).await;
    assert_eq!(stopped["status"], "blocked", "{stopped}");
    let reason = stopped["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("“Files the bug”"), "{stopped}");
    assert_eq!(script("document.title").await, "form");
    let done = call(&person, "browser::run", run).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(script("document.title").await, "saved:Crash on save:bug");
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// The card names what the input really goes to, whatever the page answers its
/// own scripts and whatever `role` it writes, and an approved action stops
/// where the page moves on under it.
#[tokio::test]
async fn an_approved_action_goes_where_the_card_says() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let framed = serve_html("<button>Pay</button>").replace("127.0.0.1", "localhost");
    let page = format!(
        "<!doctype html><title>t</title><style>*{{margin:0}}.at{{position:absolute;left:0;width:200px;height:40px}}</style>\
         <div id=card class=at style='top:0'>Read more<button class=at style='top:0' onclick=\"document.title += 'B'\">Buy now</button></div>\
         <input id=note class=at style='top:50px' aria-label=Note onfocus='other.focus()'>\
         <input id=other class=at style='top:100px' aria-label=Other>\
         <iframe role=button aria-label='Play' class=at style='top:150px;border:0' src='{framed}'></iframe>\
         <button id=go class=at style='top:200px' onclick=\"this.textContent = 'Pay all'; document.title += 'G'\">Go on</button>\
         <div class=at style='top:250px'><style>.all::after{{content:'';position:absolute;inset:0}}</style><a class=all href='#card' onclick=\"document.title += 'L'\">Open</a></div>\
         <button id=far class=at style='top:3000px' onclick=\"document.title += 'F'\">Far down</button>"
    );
    let url = serve_html(Box::leak(page.into_boxed_str()));
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &str, payload: serde_json::Value| {
        let call = CallRequest {
            function_id: function_id.into(),
            payload,
            action: None,
            timeout_ms: Some(60_000),
        };
        let client = client.clone();
        async move {
            timeout(Duration::from_secs(60), client.call(call))
                .await
                .expect("call timed out")
        }
    };
    let tab = try_call(&person, "browser::sessions::start", json!({ "url": url }))
        .await
        .expect("start");
    let id = &tab["session_id"];
    let script = |expression: &str| {
        let payload = json!({ "session_id": id, "expression": expression });
        let call = try_call(&person, "browser::evaluate", payload);
        async move { call.await.expect("evaluate")["value"].clone() }
    };
    let ask = |arguments: serde_json::Value| {
        let call = try_call(
            &person,
            "browser::approval::act",
            json!({ "arguments": arguments }),
        );
        async move {
            let out = call.await.expect("describe");
            out["summary"].as_str().unwrap_or_default().to_string()
        }
    };
    let point = |y: u32, more: serde_json::Value| {
        let mut act = json!({ "session_id": id, "action": "click", "x": 20, "y": y });
        act.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        act
    };
    let read = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let by_label = |label: &str| {
        let elements = read["elements"].as_array().expect("elements");
        let found = elements.iter().find(|element| element["label"] == label);
        found.unwrap_or_else(|| panic!("{label}: {read}"))["ref"].clone()
    };

    // The browser's own answer, not the page's.
    script("other.focus()").await;
    script(
        "document.elementFromPoint = () => go; \
         Object.defineProperty(document, 'activeElement', { get: () => go, configurable: true }); 0",
    )
    .await;
    assert!(ask(point(20, json!({}))).await.contains("“Buy now”"));
    let press = json!({ "session_id": id, "action": "press", "key": "Enter" });
    assert!(ask(press).await.contains("“Other”"));
    script("delete document.elementFromPoint; delete document.activeElement").await;
    // A link stretched over its card by a pseudo-element.
    let stretched = point(280, json!({}));
    assert!(ask(stretched.clone()).await.contains("“Open” (link)"));
    try_call(&agent, "browser::act", stretched)
        .await
        .expect("a stretched link");
    assert_eq!(script("document.title").await, "tL");
    script("document.title = 't'").await;
    // Another site's frame, whatever it calls itself.
    let frame = ask(point(170, json!({}))).await;
    assert!(frame.contains("can't be checked"), "{frame}");
    assert!(!frame.contains("Play"), "{frame}");
    // A button out of view is scrolled to, and the click lands on it.
    let far = json!({ "session_id": id, "action": "click", "ref": "n0" });
    assert!(ask(far).await.contains("will do nothing"));
    script("far.scrollIntoView()").await;
    let read_far = try_call(&person, "browser::elements", json!({ "session_id": id }))
        .await
        .expect("elements");
    let far = read_far["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|element| element["label"] == "Far down")
        .expect("the far button")["ref"]
        .clone();
    script("scrollTo(0, 0)").await;
    let far = json!({ "session_id": id, "action": "click", "ref": far });
    assert!(ask(far.clone()).await.contains("“Far down”"));
    try_call(&agent, "browser::act", far).await.expect("far");
    assert_eq!(script("document.title").await, "tF");
    script("scrollTo(0, 0)").await;

    // The field hands the focus on: the text must not land in the other one.
    let text =
        json!({ "session_id": id, "action": "type", "text": "hello", "ref": by_label("Note") });
    assert!(ask(text.clone()).await.contains("“Note”"));
    let refused = try_call(&agent, "browser::act", text)
        .await
        .expect_err("the focus went elsewhere");
    assert!(refused.to_string().contains("stopped"), "{refused}");
    assert_eq!(script("note.value + other.value").await, "");

    // The first click of two turns the button into another one.
    let twice = point(220, json!({ "click_count": 2 }));
    assert!(ask(twice.clone()).await.starts_with("Double-click “Go on”"));
    assert!(try_call(&agent, "browser::act", twice).await.is_err());
    // Only the first landed.
    assert_eq!(script("document.title").await, "tFG");
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// While a tab waits for a person, an agent's calls neither read nor move it,
/// and the tab list does not say where it is; other callers go on, and once the
/// person has answered the agent does too.
#[tokio::test]
async fn an_agent_keeps_off_a_tab_that_waits_for_a_person() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let url = serve_html("<!doctype html><title>sign in</title><p>code 123456");
    let person = register_worker(&h.engine_ws, InitOptions::default());
    let agent = an_agent(&h);
    sleep(Duration::from_millis(500)).await;
    let try_call = |client: &IIIClient, function_id: &str, payload: serde_json::Value| {
        let call = CallRequest {
            function_id: function_id.into(),
            payload,
            action: None,
            timeout_ms: Some(60_000),
        };
        let client = client.clone();
        async move {
            timeout(Duration::from_secs(60), client.call(call))
                .await
                .expect("call timed out")
        }
    };
    let tab = try_call(&person, "browser::sessions::start", json!({ "url": url }))
        .await
        .expect("start");
    let id = json!({ "session_id": tab["session_id"] });
    try_call(&agent, "browser::snapshot", id.clone())
        .await
        .expect("an agent reads a tab that waits for nobody");

    let asked = tokio::spawn(try_call(
        &person,
        "browser::handoff",
        json!({ "session_id": tab["session_id"], "instructions": "Sign in", "timeout_ms": 30_000 }),
    ));
    let listed = |client: IIIClient| {
        let try_call = &try_call;
        async move {
            let out = try_call(&client, "browser::sessions::list", json!({}))
                .await
                .expect("list");
            out["sessions"][0].clone()
        }
    };
    timeout(Duration::from_secs(20), async {
        while listed(person.clone()).await["handoffs"]
            .as_array()
            .is_none_or(|waiting| waiting.is_empty())
        {
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the request shows in the list");

    for function_id in [
        "browser::snapshot",
        "browser::elements",
        "browser::screenshot",
        "browser::downloads::list",
        "browser::sessions::stop",
    ] {
        let refused = try_call(&agent, function_id, id.clone())
            .await
            .expect_err(function_id);
        assert!(
            refused.to_string().contains("waiting for the person"),
            "{function_id}: {refused}"
        );
    }
    // Nor does a question about a click move the page under the person.
    let click = json!({ "session_id": tab["session_id"], "action": "click", "x": 5, "y": 5 });
    let card = try_call(
        &person,
        "browser::approval::act",
        json!({ "arguments": click }),
    )
    .await
    .expect("describe");
    assert!(card.to_string().contains("waiting for you"), "{card}");
    // Nor can it answer in the person's place, by the tab or by the request.
    let handoff = listed(person.clone()).await["handoffs"][0]["handoff_id"].clone();
    for answer in [id.clone(), json!({ "handoff_id": handoff })] {
        let refused = try_call(&agent, "browser::handoff::confirm", answer)
            .await
            .expect_err("an agent must not confirm");
        assert!(refused.to_string().contains("only the person"), "{refused}");
    }
    // Tabs it opens until there is no room put others to sleep, never this one.
    for _ in 0..5 {
        try_call(&agent, "browser::sessions::start", json!({ "url": url }))
            .await
            .expect("a tab of its own");
    }
    let waiting = listed(person.clone()).await;
    assert_eq!(waiting["session_id"], tab["session_id"], "{waiting}");
    assert_eq!(waiting["active"], true, "{waiting}");
    let moved = json!({ "session_id": tab["session_id"], "url": "about:blank" });
    assert!(try_call(&agent, "browser::navigate", moved).await.is_err());
    let seen = listed(agent.clone()).await;
    assert_eq!(seen["url"], "", "{seen}");
    assert!(seen["title"].is_null(), "{seen}");
    assert_eq!(listed(person.clone()).await["title"], "sign in");
    try_call(&person, "browser::snapshot", id.clone())
        .await
        .expect("the person's own controls go on");

    try_call(&person, "browser::handoff::confirm", id.clone())
        .await
        .expect("confirm");
    asked.await.expect("task").expect("handoff");
    try_call(&agent, "browser::snapshot", id.clone())
        .await
        .expect("after the answer the agent goes on");

    // A request that ran out of time was not answered: he may still be typing.
    let short =
        json!({ "session_id": tab["session_id"], "instructions": "Sign in", "timeout_ms": 300 });
    let ended = try_call(&agent, "browser::handoff", short)
        .await
        .expect("handoff");
    assert_eq!(ended["via"], "timeout", "{ended}");
    assert_eq!(ended["url"], "", "{ended}");
    assert!(
        try_call(&agent, "browser::snapshot", id.clone())
            .await
            .is_err()
    );
    let wipe = try_call(&agent, "browser::clear-browser-data", json!({}))
        .await
        .expect_err("it would close the person's tab");
    assert!(
        wipe.to_string().contains("waiting for the person"),
        "{wipe}"
    );
    // Viewers see no open request, and the person's own controls go on.
    let quiet = listed(person.clone()).await;
    assert!(
        quiet["handoffs"]
            .as_array()
            .is_none_or(|open| open.is_empty()),
        "{quiet}"
    );
    let onward = json!({ "session_id": tab["session_id"], "url": url });
    try_call(&person, "browser::navigate", onward)
        .await
        .expect("navigate");
    try_call(&agent, "browser::snapshot", id)
        .await
        .expect("the person opened another page there");
    agent.shutdown_async().await;
    person.shutdown_async().await;
}

/// A site with a login: `/login` sets a cookie with an expiry and one
/// without, `/check` titles itself with what the browser sent back. Every
/// page asked for is recorded.
fn serve_login_site() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            // Chromium also opens connections it sends nothing on.
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = request.split(' ').nth(1).unwrap_or("").to_string();
            let cookies = match path.as_str() {
                "/login" => {
                    "Set-Cookie: dated=1; Max-Age=86400; Path=/; HttpOnly\r\n\
                     Set-Cookie: undated=1; Path=/; HttpOnly\r\n"
                }
                _ => "",
            };
            let title = format!(
                "dated={} undated={}",
                request.contains(" dated=1"),
                request.contains("undated=1")
            );
            let body = format!("<!doctype html><title>{title}</title>");
            if !path.is_empty() && path != "/favicon.ico" {
                log.lock().unwrap().push(path);
            }
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
                     {cookies}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    (format!("http://{addr}"), asked)
}

/// A worker that starts on a profile another one is using leaves that one's
/// Chromium and its open pages alone.
#[cfg(unix)]
#[tokio::test]
async fn a_second_worker_leaves_a_profile_in_use_alone() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let ask = |client: &IIIClient, function_id: &str, payload: serde_json::Value| {
        let call = CallRequest {
            function_id: function_id.into(),
            payload,
            action: None,
            timeout_ms: Some(60_000),
        };
        let client = client.clone();
        async move { client.call(call).await }
    };
    let first = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let page = serve_html("<!doctype html><title>open</title>");
    let tab = ask(&first, "browser::sessions::start", json!({ "url": page }))
        .await
        .expect("open a tab");
    let script = |expression: &str| {
        let payload = json!({ "session_id": tab["session_id"], "expression": expression });
        let answer = ask(&first, "browser::evaluate", payload);
        async move { answer.await.expect("the tab answers")["value"].clone() }
    };
    // Only this very document knows it: a page opened again would not.
    script("window.typed = 'half a form'").await;
    let lock = h.data_dir.join("data/browser/profile/SingletonLock");
    let holder = std::fs::read_link(&lock).expect("Chromium holds its profile");

    // Another engine, so that each worker answers its own calls, and the same
    // `data_dir`.
    let home = h.data_dir.join("second");
    std::fs::create_dir_all(&home).expect("a home for the second");
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|free| free.local_addr())
        .expect("a free port")
        .port();
    let config = home.join("engine.yaml");
    std::fs::write(
        &config,
        format!(
            "workers:\n  - name: iii-worker-manager\n    config:\n      host: 127.0.0.1\n      port: {port}\n"
        ),
    )
    .expect("write the engine's config");
    let engine_ws = format!("ws://127.0.0.1:{port}");
    let mut processes = Both(Vec::new());
    processes.0.push(
        Command::new(which::which("iii").expect("iii"))
            .args([
                "--config",
                config.to_str().expect("path"),
                "--no-update-check",
            ])
            .current_dir(&home)
            .env("HOME", &home)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the second engine"),
    );
    sleep(Duration::from_millis(800)).await;
    processes.0.push(
        Command::new(env!("CARGO_BIN_EXE_browser"))
            .args(["--url", &engine_ws])
            .env("III_COMPOSE_DIR", &h.data_dir)
            .env("HOME", &home)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the second worker"),
    );
    // It answers only after it has looked for a Chromium left behind.
    let second = register_worker(&engine_ws, InitOptions::default());
    let doctor = timeout(Duration::from_secs(60), async {
        loop {
            match ask(&second, "browser::doctor", json!({})).await {
                Ok(answer) => return answer,
                Err(_) => sleep(Duration::from_millis(200)).await,
            }
        }
    })
    .await
    .expect("the second worker never answered");
    let shared = h.data_dir.join("data/browser");
    assert_eq!(
        std::fs::canonicalize(doctor["data_dir"].as_str().expect("data_dir")).unwrap(),
        std::fs::canonicalize(&shared).unwrap(),
        "both use one profile"
    );

    assert_eq!(std::fs::read_link(&lock).ok(), Some(holder), "its Chromium");
    assert_eq!(script("window.typed").await, "half a form", "its open page");
    second.shutdown_async().await;
    first.shutdown_async().await;
}

/// Ends what a test started besides its harness, the last one first.
#[cfg(unix)]
struct Both(Vec<Child>);

#[cfg(unix)]
impl Drop for Both {
    fn drop(&mut self) {
        while let Some(mut child) = self.0.pop() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A login in a regular tab is there after the last tab slept and after the
/// worker's whole process group was told to stop, as a supervisor does, with
/// the page still open; and Chromium brings none of its old pages back.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_login_outlives_sleep_and_a_stop_of_the_whole_group() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    let Some(mut h) = boot_seeded("browser:\n  inactive_after_ms: 5000\n").await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let call = |function_id: &str, payload: serde_json::Value| {
        let client = &client;
        let function_id = function_id.to_string();
        async move {
            // Refused while a worker is between two runs: asked again.
            timeout(Duration::from_secs(60), async {
                loop {
                    let answer = client
                        .call(CallRequest {
                            function_id: function_id.clone(),
                            payload: payload.clone(),
                            action: None,
                            timeout_ms: Some(30_000),
                        })
                        .await;
                    match answer {
                        Ok(answer) => return answer,
                        Err(_) => sleep(Duration::from_millis(200)).await,
                    }
                }
            })
            .await
            .expect("no answer in time")
        }
    };
    let spawn = |h: &Harness| {
        Command::new(env!("CARGO_BIN_EXE_browser"))
            .args(["--url", &h.engine_ws])
            .arg("--config")
            .arg(h.data_dir.join("browser-seed.yaml"))
            .env("III_COMPOSE_DIR", &h.data_dir)
            .env("HOME", &h.data_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // A group of its own, as a supervisor gives each worker.
            .process_group(0)
            .spawn()
            .expect("start the worker")
    };
    let (site, asked) = serve_login_site();
    let open = |path: &str| {
        let url = format!("{site}{path}");
        call("browser::sessions::start", json!({ "url": url }))
    };
    let checked = || async {
        let tab = open("/check").await;
        let title = call(
            "browser::evaluate",
            json!({ "session_id": tab["session_id"], "expression": "document.title" }),
        )
        .await;
        call(
            "browser::sessions::stop",
            json!({ "session_id": tab["session_id"] }),
        )
        .await;
        title["value"].as_str().unwrap_or_default().to_string()
    };
    let asleep = || async {
        timeout(Duration::from_secs(30), async {
            while call("browser::doctor", json!({})).await["browser_running"] != false {
                sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("the browser never slept")
    };
    let stop = |worker: &mut Child, signal| {
        let asked = std::time::Instant::now();
        // SAFETY: plain libc call on the process group of a child we spawned.
        assert_eq!(unsafe { libc::killpg(worker.id() as i32, signal) }, 0);
        worker.wait().expect("the worker's exit");
        // Compose kills what has not stopped after ten.
        assert!(
            asked.elapsed() < Duration::from_secs(10),
            "{:?}",
            asked.elapsed()
        );
    };
    // Every process of the browser names its profile.
    let profile = h.data_dir.join("data/browser/profile");
    let chromium = |helpers: bool| {
        let ps = Command::new("ps")
            .args(["-axww", "-o", "command="])
            .output();
        let named = format!("--user-data-dir={}", profile.display());
        String::from_utf8_lossy(&ps.expect("ps").stdout)
            .lines()
            .any(|line| line.contains(&named) && (helpers || !line.contains("--type=")))
    };
    // Helpers end a moment after the browser itself.
    let chromium_gone = || async {
        timeout(Duration::from_secs(10), async {
            while chromium(true) {
                sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("a Chromium process was left behind");
    };

    // The first worker shares the test's group; trade it for one that does not.
    // SAFETY: plain libc call on a child we spawned.
    unsafe { libc::kill(h.worker.id() as i32, libc::SIGTERM) };
    h.worker.wait().expect("the first worker's exit");
    // A folder from before it was private.
    let data_dir = h.data_dir.join("data/browser");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    h.worker = spawn(&h);

    open("/login").await;
    open("/other").await;
    let mode = std::fs::metadata(&data_dir).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700, "the browser's folder is private");

    // At once: Chromium has not written the cookies on its own yet. One of
    // the pages is stuck, which must not cost Chromium its time to write.
    let stuck = open("/other").await;
    let _ = timeout(
        Duration::from_secs(1),
        client.call(CallRequest {
            function_id: "browser::evaluate".to_string(),
            payload: json!({ "session_id": stuck["session_id"], "expression": "for (;;) {}" }),
            action: None,
            timeout_ms: Some(1_000),
        }),
    )
    .await;
    assert!(chromium(false));
    stop(&mut h.worker, libc::SIGTERM);
    assert!(!chromium(false), "the worker left before its Chromium did");
    chromium_gone().await;
    asked.lock().unwrap().clear();
    h.worker = spawn(&h);
    assert_eq!(checked().await, "dated=true undated=true", "after a stop");
    assert_eq!(*asked.lock().unwrap(), ["/check"], "old pages came back");

    // Left alone, so it sleeps by itself.
    open("/other").await;
    asleep().await;
    asked.lock().unwrap().clear();
    assert_eq!(checked().await, "dated=true undated=true", "after sleep");
    assert_eq!(*asked.lock().unwrap(), ["/check"], "old pages came back");

    // The worker is killed with a page open. Linux takes its Chromium along;
    // elsewhere the next worker ends it, before any tab is opened.
    open("/other").await;
    stop(&mut h.worker, libc::SIGKILL);
    if cfg!(target_os = "linux") {
        chromium_gone().await;
    }
    asked.lock().unwrap().clear();
    h.worker = spawn(&h);
    call("browser::doctor", json!({})).await;
    chromium_gone().await;
    assert_eq!(checked().await, "dated=true undated=true", "after a kill");
    assert_eq!(*asked.lock().unwrap(), ["/check"], "old pages came back");
}

/// A loopback HTTP server that answers every request with `body`, and the
/// requests it answered (their head, as text).
fn serve_bytes(body: Vec<u8>) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let served = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = served.clone();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase());
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (format!("http://{addr}/build.tar.gz"), served)
}

/// A provider build: `vendor-1/chrome`, a script that writes its arguments
/// and whether `VENDOR_KEY` reached it to `record`, then runs `chromium`.
fn provider_build(chromium: &std::path::Path, record: &std::path::Path) -> Vec<u8> {
    // Each path in single quotes, any of its own closed and escaped.
    let quote =
        |path: &std::path::Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
    let script = format!(
        "#!/bin/sh\n{{ printf '%s\\n' \"$@\"; echo \"key:${{VENDOR_KEY:+set}}\"; }} >> {}\nexec {} \"$@\"\n",
        quote(record),
        quote(chromium)
    );
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    let mut header = tar::Header::new_gnu();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    header.set_entry_type(tar::EntryType::Regular);
    header.set_cksum();
    builder
        .append_data(&mut header, "vendor-1/chrome", script.as_bytes())
        .unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

#[tokio::test]
async fn a_chromium_provider_supplies_the_launch_and_its_absence_falls_back() {
    use sha2::Digest;

    let Some(chromium) =
        browser::chromium::resolve_executable(&browser::config::WorkerConfig::default())
    else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let record = std::env::temp_dir().join(format!(
        "browser-integration-provider-{}.log",
        uuid::Uuid::new_v4().simple()
    ));
    let archive = provider_build(&chromium.path, &record);
    let sha256: String = sha2::Sha256::digest(&archive)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let (url, downloads) = serve_bytes(archive);
    // A name of this run's own: the worker shares the real cache (the
    // private-HOME helper hands it over, for the stock Chromium), so only this
    // run's provided builds go, whatever happens.
    let worker = format!("vendor-chromium-{}", uuid::Uuid::new_v4().simple());
    let seed = format!("browser:\n  chromium_provider:\n    worker: {worker}\n");
    struct RemoveOnDrop(PathBuf);
    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _provided = RemoveOnDrop(browser::chromium::provided::dir_for(
        &browser::chromium::provided::root(),
        &worker,
    ));
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };

    // The provider, under the worker name the setting gives.
    let provider = register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(iii_sdk::runtime::WorkerMetadata {
                name: worker.clone(),
                ..Default::default()
            }),
            ..InitOptions::default()
        },
    );
    let asked = Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
    {
        let asked = asked.clone();
        let (url, sha256) = (url.clone(), sha256.clone());
        provider.register_function(
            format!("{worker}::browser::launch"),
            RegisterFunction::new_async(move |request: serde_json::Value| {
                asked.lock().unwrap().push(request);
                let reply = json!({
                    "build": {
                        "id": "vendor-1", "url": url, "sha256": sha256,
                        "format": "tar.gz", "executable": "chrome",
                        "headers": { "X-Vendor": "proof" }
                    },
                    "args": { "add": ["--vendor-seed=24680"], "drop": ["enable-automation"] },
                    "env": { "VENDOR_KEY": "vendor-key-never-logged" }
                });
                async move { Ok::<_, iii_sdk::errors::Error>(reply) }
            }),
        );
    }
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(800)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(90),
                client.call(CallRequest {
                    function_id: function_id.to_string(),
                    payload,
                    action: None,
                    timeout_ms: Some(90_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let page = serve_html("<title>provided</title>hello");

    // The provider's build runs, with its switch and environment, without
    // --enable-automation, and the key reaches no argument.
    let first = call("browser::sessions::start", json!({ "url": page })).await;
    let status = call("browser::chromium::status", json!({})).await;
    let launched = std::fs::read_to_string(&record).unwrap_or_default();
    assert_eq!(status["provider"]["state"], "launched", "{status}");
    assert_eq!(status["provider"]["build"], "vendor-1", "{status}");
    assert!(
        launched.lines().any(|l| l == "--vendor-seed=24680"),
        "{launched}"
    );
    assert!(launched.lines().any(|l| l == "key:set"), "{launched}");
    assert!(!launched.contains("--enable-automation"), "{launched}");
    assert!(!launched.contains("vendor-key-never-logged"), "{launched}");
    assert!(
        !status.to_string().contains("vendor-key-never-logged"),
        "{status}"
    );
    let request = asked.lock().unwrap()[0].clone();
    assert_eq!(request["os"], std::env::consts::OS, "{request}");
    assert_eq!(request["headless"], true, "{request}");
    let requests = downloads.lock().unwrap().clone();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert!(requests[0].contains("x-vendor: proof"), "{requests:?}");

    // Without the provider, the next launch is the browser's own Chromium.
    provider.shutdown_async().await;
    let session = first["session_id"].as_str().unwrap().to_string();
    call("browser::sessions::stop", json!({ "session_id": session })).await;
    sleep(Duration::from_millis(500)).await;
    let launches_before = launched.matches("key:set").count();
    let second = call("browser::sessions::start", json!({ "url": page })).await;
    let status = call("browser::chromium::status", json!({})).await;
    let after = std::fs::read_to_string(&record).unwrap_or_default();
    let _ = std::fs::remove_file(&record);
    assert!(second["session_id"].is_string(), "{second}");
    assert_eq!(status["provider"]["state"], "failed", "{status}");
    assert_eq!(
        status["provider"]["code"], "provider_unavailable",
        "{status}"
    );
    assert_eq!(after.matches("key:set").count(), launches_before, "{after}");

    client.shutdown_async().await;
}

/// Closing the last tab quits Chromium. A tab opened at that very moment gets
/// a page all the same, on the browser that stays or on a new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_opened_while_the_last_one_closes_gets_a_page() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let call = |function_id: &str, payload: serde_json::Value| {
        client.call(CallRequest {
            function_id: function_id.to_string(),
            payload,
            action: None,
            timeout_ms: Some(40_000),
        })
    };
    let mut tab = call("browser::sessions::start", json!({}))
        .await
        .expect("the first tab");
    for round in 0..30u64 {
        let stop = call(
            "browser::sessions::stop",
            json!({ "session_id": tab["session_id"] }),
        );
        let start = async {
            // At once, or a moment later: that is when the browser is asked
            // for a page it is about to close.
            sleep(Duration::from_millis(round % 5)).await;
            call("browser::sessions::start", json!({})).await
        };
        let (stopped, started) = tokio::join!(stop, start);
        stopped.expect("the old tab closes");
        tab = started.unwrap_or_else(|e| panic!("round {round}: {e}"));
    }
    client.shutdown_async().await;
}

/// Without `chromium_provider` no launch waits for a download: a worker that
/// could supply a Chromium is never asked, a PDF render that has to start the
/// browser is done well inside its deadline, and a sleeping tab closes at
/// once although another tab's launch is under way.
#[tokio::test]
async fn an_unset_chromium_provider_holds_nothing_up() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let worker = "vendor-chromium";
    let provider = register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(iii_sdk::runtime::WorkerMetadata {
                name: worker.to_string(),
                ..Default::default()
            }),
            ..InitOptions::default()
        },
    );
    let asked = Arc::new(AtomicUsize::new(0));
    {
        let asked = asked.clone();
        provider.register_function(
            format!("{worker}::browser::launch"),
            RegisterFunction::new_async(move |_: serde_json::Value| {
                asked.fetch_add(1, Ordering::SeqCst);
                async move {
                    sleep(Duration::from_secs(100)).await;
                    Ok::<_, iii_sdk::errors::Error>(json!({}))
                }
            }),
        );
    }
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(800)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            let began = std::time::Instant::now();
            let out = client
                .call(CallRequest {
                    function_id: function_id.to_string(),
                    payload,
                    action: None,
                    timeout_ms: Some(60_000),
                })
                .await
                .unwrap_or_else(|error| panic!("{function_id}: {error:?}"));
            (out, began.elapsed())
        }
    };
    // Starting Chromium takes seconds on a slow machine; the waits a provider
    // can cause are 90 s and two minutes.
    let soon = Duration::from_secs(30);

    let pdf = STANDARD.encode(marked_letter_pdf());
    let (page, took) = call(
        "browser::render-pdf-page",
        json!({ "pdf": pdf, "page": 1, "format": "png" }),
    )
    .await;
    assert_pdf_page(&page, 1);
    assert!(took < soon, "the render took {took:?}");

    let start = json!({ "url": serve_html("<title>a tab</title>hello") });
    let (first, _) = call("browser::sessions::start", start.clone()).await;
    // Closes the browser and leaves the tab asleep.
    call("browser::clear-browser-data", json!({})).await;
    let ((second, _), (stopped, took)) =
        tokio::join!(call("browser::sessions::start", start), async {
            sleep(Duration::from_millis(50)).await;
            let session = json!({ "session_id": first["session_id"] });
            call("browser::sessions::stop", session).await
        });
    assert!(second["session_id"].is_string(), "{second}");
    assert_eq!(stopped["ok"], true, "{stopped}");
    assert!(took < soon, "the stop took {took:?}");

    let (status, _) = call("browser::chromium::status", json!({})).await;
    assert!(status["provider"].is_null(), "{status}");
    assert_eq!(asked.load(Ordering::SeqCst), 0, "the provider was asked");
    eprintln!("unset provider: the stop beside a launch took {took:?}");
    provider.shutdown_async().await;
    client.shutdown_async().await;
}

/// A person asked for a step always finds the request: a viewer that opens
/// after it was made reads it from `sessions::list`, where it stays until it
/// is confirmed, times out, or its tab closes, and a page that does not
/// answer does not hold it up. A headless tab gets no banner in the page.
#[tokio::test]
async fn a_handoff_waits_where_a_later_viewer_finds_it() {
    let Some(h) = boot().await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let call = |function_id: &'static str, payload: serde_json::Value| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(40),
                client.call(CallRequest {
                    function_id: function_id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(35_000),
                }),
            )
            .await
            .expect("call timed out")
            .expect("call failed")
        }
    };
    let waiting = |sid: String| async move {
        let listed = call("browser::sessions::list", json!({})).await;
        listed["sessions"]
            .as_array()
            .expect("sessions")
            .iter()
            .find(|s| s["session_id"] == sid.as_str())
            .map(|s| s["handoffs"].as_array().expect("handoffs").clone())
    };
    let until_waiting = |sid: String| async move {
        timeout(Duration::from_secs(10), async {
            loop {
                if let Some(first) = waiting(sid.clone()).await.and_then(|w| w.first().cloned()) {
                    return first;
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the handoff was never listed")
    };

    let page = serve_html("<!doctype html><title>login</title><button>Sign in</button>");
    let started = call("browser::sessions::start", json!({ "url": page })).await;
    let sid = started["session_id"]
        .as_str()
        .expect("session_id")
        .to_string();
    assert_eq!(waiting(sid.clone()).await, Some(vec![]));

    // Confirmed: nobody observed the request, and it is there all the same.
    let handoff = call(
        "browser::handoff",
        json!({
            "session_id": sid,
            "instructions": "Sign in here",
            "confirm_label": "I'm signed in",
            "timeout_ms": 20_000
        }),
    );
    let confirm = async {
        let first = until_waiting(sid.clone()).await;
        assert_eq!(first["instructions"], "Sign in here", "{first}");
        assert_eq!(first["confirm_label"], "I'm signed in", "{first}");
        let banner = call(
            "browser::evaluate",
            json!({
                "session_id": sid,
                "expression": "document.querySelectorAll('[id^=\"iii-handoff-\"]').length"
            }),
        )
        .await;
        assert_eq!(banner["value"], 0, "{banner}");
        call(
            "browser::handoff::confirm",
            json!({ "handoff_id": first["handoff_id"] }),
        )
        .await
    };
    let (handoff, confirmed) = tokio::join!(handoff, confirm);
    assert_eq!(confirmed["ok"], true, "{confirmed}");
    assert_eq!(handoff["via"], "confirm_call", "{handoff}");
    assert_eq!(waiting(sid.clone()).await, Some(vec![]));

    // Two at once: a confirm that names only the tab answers the older one.
    let older = call(
        "browser::handoff",
        json!({ "session_id": sid, "instructions": "older", "timeout_ms": 20_000 }),
    );
    let younger = async {
        until_waiting(sid.clone()).await;
        call(
            "browser::handoff",
            json!({ "session_id": sid, "instructions": "younger", "timeout_ms": 20_000 }),
        )
        .await
    };
    let confirm = async {
        while waiting(sid.clone()).await.map_or(0, |w| w.len()) < 2 {
            sleep(Duration::from_millis(50)).await;
        }
        call("browser::handoff::confirm", json!({ "session_id": sid })).await;
        let left = waiting(sid.clone()).await.expect("the tab is listed");
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0]["instructions"], "younger", "{left:?}");
        call("browser::handoff::confirm", json!({ "session_id": sid })).await;
    };
    let (older, younger, ()) = tokio::join!(older, younger, confirm);
    assert_eq!(older["via"], "confirm_call", "{older}");
    assert_eq!(younger["via"], "confirm_call", "{younger}");

    // Timed out, with the button's default words.
    let handoff = call(
        "browser::handoff",
        json!({ "session_id": sid, "instructions": "too slow", "timeout_ms": 2_000 }),
    );
    let (handoff, first) = tokio::join!(handoff, until_waiting(sid.clone()));
    assert_eq!(first["confirm_label"], "Continue", "{first}");
    assert_eq!(handoff["via"], "timeout", "{handoff}");
    assert_eq!(waiting(sid.clone()).await, Some(vec![]));

    // A page whose script never ends answers nothing: the request is
    // announced at once all the same.
    let (asked_tx, mut asked) = tokio::sync::mpsc::unbounded_channel::<String>();
    client.register_function(
        "iii::browser-test::asked",
        RegisterFunction::new_async(move |event: serde_json::Value| {
            let asked_tx = asked_tx.clone();
            async move {
                if let Some(words) = event["output"]["instructions"].as_str() {
                    let _ = asked_tx.send(words.to_string());
                }
                Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
            }
        }),
    );
    let observer = client.observe(
        Source::function("browser::on-handoff-requested")
            .filters(json!({ "input.session_id": { "$eq": sid } }))
            .capture([Capture::Output]),
        "iii::browser-test::asked",
    );
    await_active(&observer).await;
    call(
        "browser::evaluate",
        json!({ "session_id": sid, "expression": "setTimeout(() => { for (;;) {} }, 0); true" }),
    )
    .await;
    // Closed: the parked call ends, and the tab is gone from the list.
    let handoff = call(
        "browser::handoff",
        json!({ "session_id": sid, "instructions": "stuck page", "timeout_ms": 20_000 }),
    );
    let close = async {
        let words = timeout(Duration::from_secs(5), asked.recv()).await;
        assert_eq!(words, Ok(Some("stuck page".to_string())));
        call("browser::sessions::stop", json!({ "session_id": sid })).await
    };
    let (handoff, _) = tokio::join!(handoff, close);
    assert_eq!(handoff["via"], "cancelled", "{handoff}");
    assert_eq!(waiting(sid.clone()).await, None);

    client.shutdown_async().await;
}

async fn ask(
    client: &IIIClient,
    function_id: &str,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let call = client.call(CallRequest {
        function_id: function_id.to_string(),
        payload,
        action: None,
        timeout_ms: Some(60_000),
    });
    let answer = timeout(Duration::from_secs(60), call).await;
    answer
        .expect("call timed out")
        .map_err(|error| format!("{error:?}"))
}

/// Opens a tab and returns why its page did not load, or None when it did.
async fn tab_error(client: &IIIClient, payload: serde_json::Value) -> Option<String> {
    let tab = ask(client, "browser::sessions::start", payload)
        .await
        .expect("start failed");
    tab["error"].as_str().map(str::to_string)
}

/// A blocked name is refused without a lookup. Any target of a resolver rule
/// but Chromium's own `^NOTFOUND` is a name it asks DNS for, and a DNS that
/// answers every name would open the page.
#[cfg(unix)]
#[tokio::test]
async fn a_blocked_host_is_never_looked_up() {
    use std::os::unix::fs::PermissionsExt;
    let Some(chromium) =
        browser::chromium::resolve_executable(&browser::config::WorkerConfig::default())
    else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    // The same Chromium, writing down what its network stack does.
    let dir = std::env::temp_dir().join(format!(
        "browser-integration-net-log-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("a folder for the net log");
    let (script, log) = (dir.join("chromium"), dir.join("net-log.json"));
    // A configured one keeps its sandbox, which this copy may not have.
    let sandbox = if browser::chromium::needs_no_sandbox(&chromium) {
        "--no-sandbox"
    } else {
        ""
    };
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nexec '{}' {sandbox} '--log-net-log={}' \"$@\"\n",
            chromium.path.display(),
            log.display()
        ),
    )
    .expect("write the wrapper");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let seed = format!(
        "browser:\n  executable: '{}'\n  blocked_hosts: ['*.blocked.invalid']\n",
        script.display()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    for url in ["http://open.invalid/", "http://a.blocked.invalid/"] {
        let error = tab_error(&client, json!({ "url": url })).await;
        assert!(error.is_some(), "{url} opened");
    }
    // The last tab takes Chromium along, which ends the log.
    let listed = ask(&client, "browser::sessions::list", json!({}))
        .await
        .expect("list");
    for tab in listed["sessions"].as_array().expect("sessions") {
        let id = json!({ "session_id": tab["session_id"] });
        ask(&client, "browser::sessions::stop", id)
            .await
            .expect("stop");
    }
    client.shutdown_async().await;
    drop(h);
    let mut written = None;
    for _ in 0..40 {
        written = std::fs::read(&log)
            .ok()
            .and_then(|log| serde_json::from_slice::<serde_json::Value>(&log).ok());
        if written.is_some() {
            break;
        }
        sleep(Duration::from_millis(250)).await;
    }
    let written = written.expect("a whole net log");
    let _ = std::fs::remove_dir_all(&dir);
    let kinds = written["constants"]["logEventTypes"]
        .as_object()
        .expect("event types");
    let lookups: Vec<_> = kinds
        .iter()
        .filter(|(name, _)| name.starts_with("HOST_RESOLVER"))
        .map(|(_, number)| number)
        .collect();
    let asked: String = written["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| lookups.contains(&&event["type"]))
        .map(|event| format!("{}\n", event["params"]))
        .collect();
    assert!(
        asked.contains("open.invalid"),
        "no lookup in the log: {asked}"
    );
    let leaked = asked
        .lines()
        .find(|line| line.contains("notfound") || line.contains("blocked.invalid"));
    assert_eq!(leaked, None);
}

/// `http_proxy` in the worker's environment is Chromium's proxy too. That one
/// must not be handed a blocked name, so with a list the browser takes none.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_blocked_host_never_reaches_a_proxy_from_the_environment() {
    let url = json!({ "url": "http://console.inside.test/" });
    // Without a list the page can only have come through that proxy.
    let (proxy, seen) = recording_http_proxy("via-environment");
    let env = [("http_proxy", proxy.as_str())];
    let Some(open) = boot_in(Lane::Chromium, None, &env).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&open.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    assert_eq!(tab_error(&client, url.clone()).await, None);
    assert!(!seen.lock().unwrap().is_empty());
    client.shutdown_async().await;
    drop(open);

    let (proxy, seen) = recording_http_proxy("via-environment");
    let env = [("http_proxy", proxy.as_str())];
    let seed = "browser:\n  blocked_hosts: ['*.inside.test']\n";
    let h = boot_in(Lane::Chromium, Some(seed.to_string()), &env)
        .await
        .expect("booted before");
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    assert!(tab_error(&client, url).await.is_some());
    client.shutdown_async().await;
    let seen = seen.lock().unwrap().clone();
    assert!(seen.is_empty(), "{seen:?}");
}

/// Chromium's resolver rules are those of its launch. A list set later holds
/// from the next launch on; until then a tab with a proxy keeps sending
/// everything there, and nothing goes out directly for want of a rule.
#[tokio::test]
async fn a_running_browser_keeps_the_blocked_hosts_it_was_started_with() {
    let (proxy, through) = recording_socks5_proxy("via-proxy");
    let (service, reached) = serve_recording();
    let seed = format!("browser:\n  allowed_proxies: ['{proxy}']\n");
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let first = ask(&client, "browser::sessions::start", json!({}))
        .await
        .expect("the browser runs");

    let stored = ask(&client, "configuration::get", json!({ "id": "browser" })).await;
    let mut stored = stored.expect("the configuration")["value"].clone();
    // Stored as seeded, under the worker's name, or without it.
    let settings = match stored.get("browser") {
        Some(_) => &mut stored["browser"],
        None => &mut stored,
    };
    settings["blocked_hosts"] = json!(["127.*", "*.inside.test"]);
    let set = json!({ "id": "browser", "value": stored });
    ask(&client, "configuration::set", set)
        .await
        .expect("the list is set");
    // Nothing shows when the worker has it; it reloads on the event.
    sleep(Duration::from_secs(3)).await;
    reached.lock().unwrap().clear();

    let private = |url: &str| json!({ "incognito": true, "proxy": proxy, "proxy_bypass": "<-loopback>", "url": url });
    let mut open = vec![first["session_id"].clone()];
    for url in [
        format!("{service}/by-address"),
        "http://console.inside.test/".into(),
    ] {
        let tab = ask(&client, "browser::sessions::start", private(&url))
            .await
            .expect("start failed");
        assert!(tab["error"].is_null(), "{url}: {tab}");
        open.push(tab["session_id"].clone());
    }
    // Chromium may ask for icons too.
    for wanted in ["/by-address ", "console.inside.test:80 "] {
        let through = through.lock().unwrap();
        assert!(
            through.iter().any(|line| line.contains(wanted)),
            "{through:?}"
        );
    }
    assert!(reached.lock().unwrap().is_empty(), "{reached:?}");

    // The next browser has the list.
    for id in open {
        ask(
            &client,
            "browser::sessions::stop",
            json!({ "session_id": id }),
        )
        .await
        .expect("stop");
    }
    through.lock().unwrap().clear();
    for url in [
        format!("{service}/again"),
        "http://console.inside.test/".into(),
    ] {
        assert!(tab_error(&client, private(&url)).await.is_some(), "{url}");
    }
    assert!(through.lock().unwrap().is_empty(), "{through:?}");
    assert!(reached.lock().unwrap().is_empty(), "{reached:?}");
    client.shutdown_async().await;
}

/// An exception to `blocked_hosts` would go past a tab's proxy and show the
/// site this machine's own address, so such a tab is refused.
#[tokio::test]
async fn a_tab_has_no_proxy_beside_exceptions_to_blocked_hosts() {
    let (proxy, seen) = recording_socks5_proxy("via-proxy");
    let (service, reached) = serve_recording();
    let host = service.strip_prefix("http://").expect("http url");
    let seed = format!(
        "browser:\n  allowed_proxies: ['{proxy}']\n  blocked_hosts: ['127.*']\n  allowed_hosts: ['{host}']\n"
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let mut payload = json!({
        "incognito": true, "proxy": proxy, "proxy_bypass": "<-loopback>",
        "url": format!("{service}/exposed")
    });
    // Before a browser runs, and beside one that does.
    for _ in 0..2 {
        let refused = ask(&client, "browser::sessions::start", payload.clone()).await;
        let refused = refused.expect_err("a proxy beside exceptions");
        assert!(refused.contains("allowed_hosts"), "{refused}");
        assert!(reached.lock().unwrap().is_empty(), "{reached:?}");
        let blank = ask(&client, "browser::sessions::start", json!({})).await;
        blank.expect("a tab without a proxy");
    }
    // Without a proxy the exception holds.
    payload = json!({ "url": format!("{service}/open") });
    assert_eq!(tab_error(&client, payload).await, None);
    client.shutdown_async().await;
    assert!(seen.lock().unwrap().is_empty(), "{seen:?}");
}

/// An operator can write an address in more ways than a URL has it. Each of
/// them blocks, in both address families.
#[tokio::test]
async fn no_tab_reaches_a_blocked_host_however_it_is_written() {
    let Some(v6) = required::required(TcpListener::bind("[::1]:0").ok(), "an IPv6 loopback") else {
        return;
    };
    let (over_v4, seen_v4) = serve_recording();
    let (over_v6, seen_v6) = serve_recording_on(v6);
    let port = over_v4.rsplit(':').next().expect("port").to_string();
    let urls = [
        format!("{over_v4}/plain"),
        format!("http://[::ffff:127.0.0.1]:{port}/mapped"),
        format!("{over_v6}/six"),
    ];
    let seed = "browser:\n  blocked_hosts: ['0x7f.1', '0:0:0:0:0:0:0:1', '::ffff:127.0.0.1']\n";
    let Some(h) = boot_seeded(seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    for url in urls {
        let error = tab_error(&client, json!({ "url": url })).await;
        assert!(error.is_some(), "{url} opened");
    }
    client.shutdown_async().await;
    assert!(seen_v4.lock().unwrap().is_empty(), "{seen_v4:?}");
    assert!(seen_v6.lock().unwrap().is_empty(), "{seen_v6:?}");
}

/// An IPv6 exception and a proxy at an IPv6 address stay reachable from tabs
/// although a pattern covers them.
#[tokio::test]
async fn an_ipv6_exception_to_blocked_hosts_stays_reachable() {
    let v6 = || required::required(TcpListener::bind("[::1]:0").ok(), "an IPv6 loopback");
    let (Some(one), Some(two)) = (v6(), v6()) else {
        return;
    };
    let (service, seen) = serve_recording_on(one);
    let (elsewhere, never) = serve_recording();
    let seed = "browser:\n  blocked_hosts: ['::*', '127.*']\n  allowed_hosts: ['::1']\n";
    let Some(h) = boot_seeded(seed).await else {
        eprintln!("skipping: `iii` or Chromium not available");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let opened = json!({ "url": format!("{service}/opened") });
    assert_eq!(tab_error(&client, opened).await, None);
    let other = json!({ "url": elsewhere });
    assert!(tab_error(&client, other).await.is_some());
    client.shutdown_async().await;
    drop(h);
    let mut seen = seen.lock().unwrap().clone();
    seen.retain(|path| path != "/favicon.ico");
    seen.sort();
    seen.dedup();
    assert_eq!(seen, ["/opened"]);
    assert!(never.lock().unwrap().is_empty(), "{never:?}");

    let (proxy, through) = recording_socks5_proxy_on(two, "via-proxy");
    let seed = format!("browser:\n  allowed_proxies: ['{proxy}']\n  blocked_hosts: ['::*']\n");
    let h = boot_seeded(&seed).await.expect("booted before");
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;
    let tab = json!({ "incognito": true, "proxy": proxy, "url": "http://outside.test/" });
    assert_eq!(tab_error(&client, tab).await, None);
    assert!(!through.lock().unwrap().is_empty());
    client.shutdown_async().await;
}
