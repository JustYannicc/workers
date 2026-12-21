//! End-to-end tests: spawn the `iii` engine + the worker binary, drive the
//! `browser::*` surface via iii-sdk as a client. Self-skip when `iii`, a
//! Chromium executable, or the required Linux namespace support is absent.
//! Each test boots its own engine on its own port and its own data dir, so
//! they can run in parallel and never share a Chromium profile.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iii_sdk::{
    CallRequest, Capture, InitOptions, ObserverHandle, ObserverOptions, RegisterFunction, Source,
    WorkerIdentityMode, register_worker, runtime::WorkerMetadata,
};
use serde_json::json;
use tokio::time::{sleep, timeout};

#[path = "support/private_home.rs"]
mod private_home;

/// Where tests keep files Chromium must also see: under the build's target directory, never
/// the system temporary folder, which Chromium's network namespace replaces with an empty
/// private one. The suite runs with `TMPDIR` unset to prove the worker does not rely on it.
fn scratch_root() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
}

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
        if !matches!(self.worker.try_wait(), Ok(Some(_))) {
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
        }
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

async fn await_browser_config_observer(client: &iii_sdk::IIIClient) {
    timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(observers) = integration_call(
                client,
                "engine::observers::list",
                json!({ "function_id": "configuration::on-updated" }),
                10_000,
            )
            .await
                && observers["observers"].as_array().is_some_and(|rows| {
                    rows.iter().any(|row| {
                        row["target"]["function_id"] == "browser::on-config-change"
                            && row["state"] == "active"
                    })
                })
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("browser configuration observer did not become active");
}

async fn integration_call(
    client: &iii_sdk::IIIClient,
    function_id: &str,
    payload: serde_json::Value,
    timeout_ms: u64,
) -> Result<serde_json::Value, iii_sdk::errors::Error> {
    timeout(
        Duration::from_millis(timeout_ms.saturating_add(10_000)),
        client.call(CallRequest {
            function_id: function_id.to_string(),
            payload,
            action: None,
            timeout_ms: Some(timeout_ms),
        }),
    )
    .await
    .expect("integration function call timed out")
}

async fn host_network_filter_refusals(client: &iii_sdk::IIIClient) -> u64 {
    integration_call(client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read host filter refusal count")["host_network_filter_refusals"]
        .as_u64()
        .expect("host filter refusal count")
}

async fn network_entry_for(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<serde_json::Value>,
    url: &str,
) -> Option<serde_json::Value> {
    timeout(Duration::from_secs(3), async {
        while let Some(event) = events.recv().await {
            let entry = &event["entry"];
            if entry["url"].as_str() == Some(url) {
                return Some(entry.clone());
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

fn network_event_url_matches(actual: &str, expected: &str) -> bool {
    actual == expected
        || matches!(
            (url::Url::parse(actual), url::Url::parse(expected)),
            (Ok(actual), Ok(expected)) if actual == expected
        )
}

async fn network_refusal_for(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<serde_json::Value>,
    url: &str,
) -> Option<serde_json::Value> {
    timeout(Duration::from_secs(3), async {
        while let Some(event) = events.recv().await {
            let entry = &event["entry"];
            let matches_target = entry["url"]
                .as_str()
                .is_some_and(|actual| network_event_url_matches(actual, url));
            if matches_target && entry["failed"] == true {
                return Some(entry.clone());
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

// A 403 document still loads. Chromium and the tab's title watcher can each
// request /favicon.ico. Require exactly one refused document, and account for
// every other refusal with its own same-origin 403 icon response.
async fn assert_refused_navigation(
    client: &iii_sdk::IIIClient,
    session_id: &str,
    url: &str,
    event: Option<&serde_json::Value>,
    before: u64,
    after: u64,
) {
    let document = event.unwrap_or_else(|| panic!("missing navigation event for {url}"));
    assert_eq!(document["method"], "GET", "{document}");
    assert_eq!(document["status"], 403, "{document}");
    assert_eq!(document["failed"], true, "{document}");
    let icon = url::Url::parse(url).unwrap().join("/favicon.ico").unwrap();
    let since = document["seq"].as_u64().expect("navigation event sequence");
    let mut icons = 0;
    let observed = timeout(Duration::from_secs(3), async {
        loop {
            let log = integration_call(
                client,
                "browser::network::read",
                json!({ "session_id": session_id, "since_seq": since }),
                10_000,
            )
            .await
            .expect("read navigation subrequests");
            let entries = log["entries"].as_array().expect("network entries");
            icons = 0;
            for entry in entries {
                assert_eq!(entry["method"], "GET", "{entry}");
                assert_eq!(entry["status"], 403, "{entry}");
                assert_eq!(entry["failed"], true, "{entry}");
                assert_eq!(entry["url"], icon.as_str(), "{entry}");
                icons += 1;
            }
            if before + 1 + icons >= after {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await;
    eprintln!("navigation {url}: one document 403, {icons} icon 403s, refusals {before}->{after}");
    assert!(observed.is_ok(), "unaccounted filter refusals for {url}");
    assert_eq!(after, before + 1 + icons, "unmatched responses for {url}");
}

async fn network_refusals_for(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<serde_json::Value>,
    urls: &[String],
) -> std::collections::HashSet<String> {
    let mut refused = std::collections::HashSet::new();
    let expected = urls
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    let _ = timeout(Duration::from_secs(3), async {
        while refused.len() < expected.len() {
            let Some(event) = events.recv().await else {
                break;
            };
            let entry = &event["entry"];
            if entry["failed"] != true {
                continue;
            }
            let Some(actual) = entry["url"].as_str() else {
                continue;
            };
            if let Some(url) = urls
                .iter()
                .find(|url| network_event_url_matches(actual, url))
            {
                refused.insert(url.clone());
            }
        }
    })
    .await;
    refused
}

async fn observe_network_events(
    client: &iii_sdk::IIIClient,
    session_id: &str,
) -> (
    ObserverHandle,
    tokio::sync::mpsc::UnboundedReceiver<serde_json::Value>,
) {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let session_id = session_id.to_string();
    client.register_function(
        "iii::browser-test::network-events",
        RegisterFunction::new_async(move |event: serde_json::Value| {
            let sender = sender.clone();
            let session_id = session_id.clone();
            async move {
                let output = &event["output"];
                if output["session_id"] == session_id {
                    let _ = sender.send(output.clone());
                }
                Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
            }
        }),
    );
    let observer = client.observe(
        Source::function("browser::on-network-event").capture([Capture::Output]),
        "iii::browser-test::network-events",
    );
    await_active(&observer).await;
    (observer, receiver)
}

async fn browser_as_connect(
    client: &iii_sdk::IIIClient,
    function_id: &str,
    payload: serde_json::Value,
) -> serde_json::Value {
    integration_call(
        client,
        "connect::browser-call",
        json!({ "function_id": function_id, "payload": payload }),
        60_000,
    )
    .await
    .expect("call through the connect stand-in")
}

/// Which binary the worker will launch. `BROWSER_TEST_CHROMIUM` pins the
/// integration test to a specific executable; otherwise its own resolver
/// decides (the install locations and `PATH` names this list used to
/// hard-code, plus the managed download and Playwright/Puppeteer copies), so
/// a lane skips exactly when sessions could not start.
fn chromium_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BROWSER_TEST_CHROMIUM") {
        let path = PathBuf::from(path);
        if !path.is_file() {
            return None;
        }
        return std::fs::canonicalize(&path).ok().or(Some(path));
    }
    browser::chromium::resolve_executable(&browser::config::WorkerConfig::default())
        .map(|resolved| resolved.path)
}

fn chromium_present() -> bool {
    cfg!(target_os = "linux") && chromium_binary().is_some()
}

fn print_chromium_under_test() {
    let path = chromium_binary().expect("Chromium was checked before this test started");
    let version = browser::functions::doctor::chromium_version(&path)
        .expect("Chromium under test must answer --version");
    eprintln!("chromium under test: {version} ({})", path.display());
}

fn proof_marker(name: &str) {
    if std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some() {
        eprintln!("browser-proof: {name}");
    }
}

#[cfg(target_os = "linux")]
fn descendant_process_ids(root: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut children = std::collections::HashMap::<u32, Vec<u32>>::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            continue;
        };
        let Some(parent) = status.lines().find_map(|line| {
            line.strip_prefix("PPid:")
                .and_then(|value| value.trim().parse::<u32>().ok())
        }) else {
            continue;
        };
        children.entry(parent).or_default().push(pid);
    }

    let mut seen = std::collections::HashSet::from([root]);
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for child in children.get(&parent).into_iter().flatten().copied() {
            if seen.insert(child) {
                pending.push(child);
            }
        }
    }
    seen.remove(&root);
    seen.into_iter().collect()
}

#[cfg(target_os = "linux")]
fn process_arguments(pid: u32) -> Vec<String> {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .unwrap_or_default()
        .split(|byte| *byte == 0)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8_lossy(argument).into_owned())
        .collect()
}

#[cfg(target_os = "linux")]
fn chromium_process_id(worker_pid: u32) -> u32 {
    // The wrapper, its waiting fork and namespace init carry Chromium's
    // argv too. Only the browser itself runs the chosen binary without a
    // subprocess --type. Never send the crash signal to a launcher.
    let binary = chromium_binary().expect("Chromium executable");
    let mut browsers = Vec::new();
    for pid in descendant_process_ids(worker_pid) {
        let args = process_arguments(pid);
        assert!(
            !args
                .iter()
                .any(|arg| arg.starts_with("--remote-debugging-port")),
            "DevTools TCP flag on descendant {pid}"
        );
        let Some(program) = args.first() else {
            continue;
        };
        let is_browser = std::path::Path::new(program) == binary
            && !args.iter().any(|arg| arg.starts_with("--type="));
        if args.iter().any(|arg| arg == "--remote-debugging-pipe") {
            let role = if is_browser {
                "browser"
            } else {
                args.iter()
                    .find(|arg| arg.starts_with("--type="))
                    .or_else(|| args.get(1))
                    .map_or("unknown", String::as_str)
            };
            eprintln!("pipe argument on pid {pid}: {role}");
        }
        if is_browser {
            browsers.push(pid);
        }
    }
    assert_eq!(browsers.len(), 1, "expected one Chromium: {browsers:?}");
    let pid = browsers[0];
    assert_eq!(
        std::fs::read_link(format!("/proc/{pid}/exe")).expect("identify Chromium"),
        binary
    );
    pid
}

#[cfg(target_os = "linux")]
fn listening_tcp_ports(pid: u32) -> std::collections::BTreeSet<u16> {
    // netns-run binds each forward on 127.0.0.1 and also on ::1 where
    // available. Check both tables before counting distinct forward ports.
    let mut v4 = std::collections::BTreeSet::new();
    let mut v6 = std::collections::BTreeSet::new();
    for family in ["tcp", "tcp6"] {
        let table = std::fs::read_to_string(format!("/proc/{pid}/net/{family}"))
            .unwrap_or_else(|error| panic!("read the Chromium {family} table: {error}"));
        for row in table.lines().skip(1) {
            let fields = row.split_ascii_whitespace().collect::<Vec<_>>();
            if fields.get(3) != Some(&"0A") {
                continue;
            }
            let Some((address, port)) = fields.get(1).and_then(|address| address.split_once(':'))
            else {
                panic!("malformed Chromium {family} listener row: {row}");
            };
            let port = u16::from_str_radix(port, 16)
                .unwrap_or_else(|error| panic!("invalid Chromium listener port {port}: {error}"));
            // /proc/net/tcp{,6} prints native-endian 32-bit words.
            let last = u32::from_be(1);
            if family == "tcp" {
                assert_eq!(address, format!("{:08X}", u32::from_be(0x7f000001)));
                assert!(v4.insert(port), "duplicate IPv4 listener on {port}");
            } else {
                assert_eq!(address, format!("{last:032X}"));
                assert!(v6.insert(port), "duplicate IPv6 listener on {port}");
            }
        }
    }
    eprintln!("namespace loopback TCP listeners: v4={v4:?}, v6={v6:?}");
    assert!(v6.is_subset(&v4), "unexpected IPv6 listener: {v6:?}");
    v4
}

#[cfg(target_os = "linux")]
fn assert_real_chromium_confinement(worker_pid: u32, doctor: &serde_json::Value) -> u32 {
    use std::os::unix::fs::PermissionsExt;

    let confinement = &doctor["network_confinement"];
    assert_eq!(confinement["active"], true, "{confinement}");
    let interfaces = confinement["interfaces"]
        .as_array()
        .expect("namespace interface observations");
    let loopback = interfaces
        .iter()
        .find(|interface| interface["name"] == "lo")
        .expect("namespace loopback observation");
    assert_eq!(loopback["up"], true, "{confinement}");
    for interface in interfaces
        .iter()
        .filter(|interface| interface["name"] != "lo")
    {
        assert_eq!(interface["up"], false, "{interface}");
        assert_eq!(interface["has_address"], false, "{interface}");
    }
    assert!(
        confinement["routes"]
            .as_array()
            .is_some_and(|routes| routes.iter().all(|route| route == "lo")),
        "{confinement}"
    );

    let pid = chromium_process_id(worker_pid);
    let arguments = process_arguments(pid);
    assert!(
        arguments
            .iter()
            .any(|argument| argument == "--remote-debugging-pipe"),
        "{arguments:?}"
    );
    assert!(
        !arguments
            .iter()
            .any(|argument| argument.starts_with("--remote-debugging-port")),
        "{arguments:?}"
    );
    let proxy = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--proxy-server="))
        .expect("Chromium proxy argument");
    let proxy_port = url::Url::parse(proxy)
        .expect("Chromium proxy URL")
        .port()
        .expect("Chromium proxy port");
    assert_eq!(
        listening_tcp_ports(pid),
        std::collections::BTreeSet::from([proxy_port]),
        "Chromium TCP listeners"
    );

    let status = std::fs::read_to_string(format!("/proc/{pid}/status"))
        .expect("read Chromium process status");
    let user_ids = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .expect("Chromium Uid status")
        .split_ascii_whitespace()
        .map(|value| value.parse::<u32>().expect("numeric Chromium uid"))
        .collect::<Vec<_>>();
    assert!(user_ids.get(1).is_some_and(|uid| *uid != 0), "{user_ids:?}");
    for capability in ["CapEff:", "CapPrm:"] {
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(capability))
            .expect("Chromium capability status")
            .trim();
        assert_eq!(
            u64::from_str_radix(value, 16).expect("hex capability mask"),
            0,
            "{capability}"
        );
    }
    let executable =
        std::fs::metadata(format!("/proc/{pid}/exe")).expect("stat Chromium executable");
    assert_eq!(
        executable.permissions().mode() & 0o4000,
        0,
        "Chromium executable has setuid bit"
    );
    pid
}

#[cfg(target_os = "linux")]
async fn wait_for_processes_to_exit(pids: &[u32]) {
    timeout(Duration::from_secs(20), async {
        while pids
            .iter()
            .any(|pid| std::path::Path::new(&format!("/proc/{pid}")).exists())
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("Chromium namespace processes did not exit");
}

#[cfg(target_os = "linux")]
async fn wait_for_child_exit(child: &mut Child) -> std::process::ExitStatus {
    timeout(Duration::from_secs(20), async {
        loop {
            if let Some(status) = child.try_wait().expect("wait for worker process") {
                return status;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("worker process did not exit")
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
    /// No engine needed. Use the exact seed and a private installer cache.
    Isolation,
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
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    serve_html_listener(listener, html);
    format!("http://{addr}/")
}

struct ControlledHtmlServer {
    url: String,
    port: u16,
    hits: Arc<AtomicUsize>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl ControlledHtmlServer {
    fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }
}

impl Drop for ControlledHtmlServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.task.abort();
    }
}

async fn serve_html_until_dropped(html: &'static str) -> ControlledHtmlServer {
    serve_html_at_until_dropped(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), html)
        .await
        .expect("bind browser probe page")
}

async fn serve_html_at_until_dropped(
    address: SocketAddr,
    html: &'static str,
) -> std::io::Result<ControlledHtmlServer> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    let address = listener.local_addr().expect("probe page address");
    let body = html.as_bytes().to_vec();
    let hits = Arc::new(AtomicUsize::new(0));
    let task_hits = hits.clone();
    let (stop, mut stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        loop {
            tokio::select! {
                _ = &mut stopped => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else { break };
                    task_hits.fetch_add(1, Ordering::Relaxed);
                    let mut request = [0; 2048];
                    let _ = stream.read(&mut request).await;
                    let request = String::from_utf8_lossy(&request);
                    let (status, response_body) = if request.starts_with("OPTIONS ") {
                        ("204 No Content", "")
                    } else {
                        ("200 OK", std::str::from_utf8(&body).unwrap_or_default())
                    };
                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Private-Network: true\r\nAccess-Control-Allow-Methods: GET, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nConnection: close\r\n\r\n",
                        response_body.len()
                    );
                    if stream.write_all(header.as_bytes()).await.is_ok() {
                        let _ = stream.write_all(response_body.as_bytes()).await;
                    }
                }
            }
        }
    });
    Ok(ControlledHtmlServer {
        url: format!("http://{address}/"),
        port: address.port(),
        hits,
        stop: Some(stop),
        task,
    })
}

fn serve_html_on_localhost(html: &'static str) -> String {
    let ipv4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind IPv4 localhost");
    let port = ipv4.local_addr().expect("IPv4 local addr").port();
    let ipv6 = TcpListener::bind((Ipv6Addr::LOCALHOST, port)).expect("bind IPv6 localhost");
    serve_html_listener(ipv4, html);
    serve_html_listener(ipv6, html);
    format!("http://localhost:{port}/")
}

fn serve_html_listener(listener: TcpListener, html: &'static str) {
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
}

/// A public-looking stand-in page whose redirect endpoints lead to protected
/// addresses. Chromium follows each Location through the filter itself.
fn serve_filter_page(redirect_targets: Vec<(String, String)>) -> String {
    use std::io::{Read, Write};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stand-in page");
    let addr = listener.local_addr().expect("stand-in page address");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut request = Vec::new();
            let mut chunk = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let Ok(read) = stream.read(&mut chunk) else {
                    break;
                };
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..read]);
            }
            let request = String::from_utf8_lossy(&request);
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            if let Some((_, target)) = redirect_targets
                .iter()
                .find(|(redirect_path, _)| redirect_path == path)
            {
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                );
            } else {
                let html = "<!doctype html><title>filter stand-in</title><body>ready</body>";
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                        html.len()
                    )
                    .as_bytes(),
                );
            }
        }
    });
    format!("http://{addr}/")
}

fn neighboring_interface_address() -> Option<IpAddr> {
    let interfaces = if_addrs::get_if_addrs().ok()?;
    let assigned = interfaces
        .iter()
        .map(if_addrs::Interface::ip)
        .collect::<Vec<_>>();
    for interface in interfaces {
        let (address, netmask) = match interface.addr {
            if_addrs::IfAddr::V4(address) => (IpAddr::V4(address.ip), IpAddr::V4(address.netmask)),
            if_addrs::IfAddr::V6(address) => (IpAddr::V6(address.ip), IpAddr::V6(address.netmask)),
        };
        let network = ipnet::IpNet::with_netmask(address, netmask).ok()?;
        let width = if address.is_ipv4() { 32 } else { 128 };
        if network.prefix_len() == 0 || network.prefix_len() == width {
            continue;
        }
        for offset in [-1i8, 1, -2, 2] {
            let candidate = match address {
                IpAddr::V4(address) => {
                    let value = u32::from(address).wrapping_add_signed(i32::from(offset));
                    IpAddr::V4(Ipv4Addr::from(value))
                }
                IpAddr::V6(address) => {
                    let value = u128::from_be_bytes(address.octets())
                        .wrapping_add_signed(i128::from(offset));
                    IpAddr::V6(Ipv6Addr::from(value))
                }
            };
            if candidate != address
                && !candidate.is_loopback()
                && !candidate.is_unspecified()
                && network.contains(&candidate)
                && !assigned.contains(&candidate)
            {
                return Some(candidate);
            }
        }
    }
    None
}

fn url_host(address: IpAddr) -> String {
    match address {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => format!("[{address}]"),
    }
}

/// A Chromium lane whose worker starts from `seed` (YAML under `browser:`).
/// A recording loopback stand-in for a protected hub. It serves the sign-in
/// page only below /connect/ and records every path and method that arrives.
fn spawn_host_exception_hub(
    listener: tokio::net::TcpListener,
    hits: Arc<std::sync::Mutex<Vec<String>>>,
    sign_in_html: String,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let hits = hits.clone();
            let sign_in_html = sign_in_html.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};

                let mut request = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let Ok(read) = stream.read(&mut chunk).await else {
                        return;
                    };
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..read]);
                    let Some(header_end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let headers = String::from_utf8_lossy(&request[..header_end]);
                    let content_length = headers
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= header_end + 4 + content_length {
                        break;
                    }
                }

                let request = String::from_utf8_lossy(&request);
                let mut parts = request
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let target = parts.next().unwrap_or("/");
                let target = url::Url::parse(target)
                    .map(|url| {
                        format!(
                            "{}{}",
                            url.path(),
                            url.query()
                                .map_or(String::new(), |query| format!("?{query}"))
                        )
                    })
                    .unwrap_or_else(|_| target.to_string());
                hits.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(format!("{method} {target}"));

                let path = target.split('?').next().unwrap_or(&target);
                let (status, body) = if path == "/connect/child" {
                    (
                        "200 OK",
                        "<!doctype html><title>child loaded</title>".to_string(),
                    )
                } else if path.starts_with("/connect/") {
                    ("200 OK", sign_in_html)
                } else {
                    ("403 Forbidden", String::new())
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nSet-Cookie: shared=kept; Path=/; SameSite=Lax\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    })
}

async fn boot_seeded(seed: &str) -> Option<Harness> {
    boot_with(Lane::Chromium, Some(seed.to_string())).await
}

/// Captures the worker's stdout and stderr in its scratch data directory.
async fn boot_seeded_with_worker_log(seed: &str, file_name: &str) -> Option<Harness> {
    boot_with_log(
        Lane::Chromium,
        Some(seed.to_string()),
        Some(file_name.to_string()),
    )
    .await
}

/// The older UI lanes navigate operator-owned loopback fixtures. Opt those
/// tests out explicitly; production-default filter coverage uses seeded
/// lanes below.
async fn boot_with_fixture_access() -> Option<Harness> {
    boot_seeded("browser:\n  block_host_networks: false\n  allowed_schemes: [http, https, file]\n")
        .await
}

async fn boot_lane(lane: Lane) -> Option<Harness> {
    boot_with(lane, None).await
}

async fn boot_with(lane: Lane, chromium_seed: Option<String>) -> Option<Harness> {
    boot_with_log(lane, chromium_seed, None).await
}

/// The longest gate socket path the worker can make under a home:
/// `<home>/.iii-gate.XXXXXX/s`.
const GATE_SUFFIX_BYTES: usize = "/.iii-gate.XXXXXX/s".len();

/// A short private home for one worker: `$TMPDIR/h.<8 hex>`, mode 0700. The
/// per-run data directory is too long to be a home once the worker's
/// namespace gate socket goes under it (Unix socket paths hold 108 bytes).
fn short_private_home() -> Option<std::path::PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let home = scratch_root().join(format!("h.{}", &id[..8]));
    std::fs::DirBuilder::new().mode(0o700).create(&home).ok()?;
    let length = home.as_os_str().len() + GATE_SUFFIX_BYTES;
    assert!(
        length < 108,
        "a test worker's home must leave room for its gate socket: {length} bytes from {}",
        home.display()
    );
    Some(home)
}

#[test]
fn a_test_workers_home_leaves_room_for_its_gate_socket() {
    let home = short_private_home().expect("create a short private home");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&home).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert!(home.as_os_str().len() + GATE_SUFFIX_BYTES < 108);
    let _ = std::fs::remove_dir(&home);
}

async fn boot_with_log(
    lane: Lane,
    chromium_seed: Option<String>,
    worker_log_name: Option<String>,
) -> Option<Harness> {
    let iii_bin = which::which("iii").ok()?;
    // The worker seeds its configuration from `--config` when no
    // configuration worker is around (the case here): the Lightpanda lane
    // points `engine`/`executable` at the binary through it.
    let seed = match lane {
        Lane::Isolation => chromium_seed,
        Lane::Chromium => {
            if !chromium_present() {
                return None;
            }
            if std::env::var_os("BROWSER_TEST_CHROMIUM").is_none() {
                chromium_seed
            } else {
                let path = chromium_binary()?;
                let executable = serde_json::to_string(&path.to_string_lossy()).ok()?;
                let seed = chromium_seed.unwrap_or_else(|| "browser:\n".to_string());
                let rest = seed.strip_prefix("browser:\n")?;
                Some(format!("browser:\n  executable: {executable}\n{rest}"))
            }
        }
        Lane::Lightpanda => {
            let bin = lightpanda_binary()?;
            Some(format!(
                "browser:\n  engine: lightpanda\n  executable: {}\n  block_host_networks: false\n",
                serde_json::to_string(&bin.to_string_lossy()).ok()?
            ))
        }
        Lane::ObscuraInstall => {
            std::env::var_os("BROWSER_TEST_OBSCURA_INSTALL")?;
            Some("browser:\n  engine: obscura\n  block_host_networks: false\n".to_string())
        }
        Lane::Obscura => {
            let bin = obscura_binary()?;
            Some(format!(
                "browser:\n  engine: obscura\n  executable: {}\n  block_host_networks: false\n",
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
    let config_path = scratch_root().join(format!(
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
    let data_dir = scratch_root().join(format!(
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
    let worker_log = worker_log_name
        .map(|name| data_dir.join(name))
        .and_then(|path| std::fs::File::create(path).ok())
        .or_else(|| {
            std::env::var_os("BROWSER_TEST_WORKER_LOG")
                .and_then(|path| std::fs::File::create(path).ok())
        });
    let mut worker_cmd = Command::new(env!("CARGO_BIN_EXE_browser"));
    worker_cmd
        .arg("--url")
        .arg(&engine_ws)
        .env("III_COMPOSE_DIR", &data_dir)
        // The worker writes its `iii ps` marker under $HOME/.iii/run, and on
        // Linux binds its namespace gate socket under $HOME: a short private
        // home of its own keeps that socket path within the Unix limit.
        .env("HOME", short_private_home()?);
    if matches!(lane, Lane::ObscuraInstall | Lane::Isolation) {
        // Keep both the real download and the isolation fixture out of shared caches.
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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

#[tokio::test]
async fn chromium_profile_survives_browser_restart_under_worker_data_dir() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    let page = serve_html_until_dropped("<!doctype html><title>profile persistence</title>").await;
    let parsed = url::Url::parse(&page.url).expect("profile page URL");
    let authority = format!(
        "{}:{}",
        parsed.host_str().expect("profile page host"),
        parsed.port_or_known_default().expect("profile page port")
    );
    let long_data_dir = scratch_root()
        .join(format!("browser-profile-{}", "x".repeat(180)))
        .join("data/browser");
    let seed = format!(
        "browser:\n  data_dir: {}\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&long_data_dir.display().to_string())
            .expect("serialize long browser data directory"),
        serde_json::to_string(&authority).expect("serialize profile page authority")
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());

    let first = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url }),
        60_000,
    )
    .await
    .expect("start the first profile tab");
    let first_id = first["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read the browser data directory");
    let data_dir =
        std::path::PathBuf::from(doctor["data_dir"].as_str().expect("browser data directory"));
    assert_eq!(data_dir, long_data_dir);
    assert!(data_dir.join("profile").is_dir(), "{}", data_dir.display());

    let cookie = integration_call(
        &client,
        "browser::evaluate",
        json!({
            "session_id": first_id,
            "expression": "document.cookie = 'profile-proof=retained; max-age=3600'; document.cookie"
        }),
        15_000,
    )
    .await
    .expect("write a profile cookie");
    assert!(
        cookie["value"]
            .as_str()
            .is_some_and(|value| value.contains("profile-proof=retained")),
        "{cookie}"
    );
    integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": first_id }),
        15_000,
    )
    .await
    .expect("dispose the first browser process");
    let stopped = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("check the disposed browser");
    assert_eq!(stopped["browser_running"], false, "{stopped}");
    assert_eq!(stopped["network_confinement"]["active"], false, "{stopped}");

    let second = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url }),
        60_000,
    )
    .await
    .expect("start a browser process with the saved profile");
    let second_id = second["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let restored = integration_call(
        &client,
        "browser::evaluate",
        json!({ "session_id": second_id, "expression": "document.cookie" }),
        15_000,
    )
    .await
    .expect("read the restored profile cookie");
    assert!(
        restored["value"]
            .as_str()
            .is_some_and(|value| value.contains("profile-proof=retained")),
        "{restored}"
    );
    integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": second_id }),
        15_000,
    )
    .await
    .expect("stop the second browser process");
    proof_marker("profile-survives-restart-under-worker-data");
    client.shutdown_async().await;
    let _ = std::fs::remove_dir_all(long_data_dir.parent().unwrap().parent().unwrap());
}

/// What a crashed worker leaves in its scratch folders: one upload staging folder, one
/// incognito download folder and one Scrapling profile, each with a file inside.
#[cfg(target_os = "linux")]
fn leave_scratch_leftovers(data_dir: &std::path::Path) -> Vec<PathBuf> {
    let leftovers = vec![
        data_dir.join("tmp/iii-browser-upload-41-s1-1-00ff"),
        data_dir.join("tmp/iii-browser-dl-41-t3-00ff"),
        data_dir.join("scrapling-profiles/browser-scrapling-0123456789abcdef"),
    ];
    for leftover in &leftovers {
        std::fs::create_dir_all(leftover.join("Default")).expect("leave a scratch folder");
        std::fs::write(leftover.join("Default/file"), b"left behind").expect("leave a file");
    }
    leftovers
}

/// Upload staging, incognito downloads and Scrapling profiles live under the worker's data
/// directory, which no reboot empties: a worker removes what a crashed one left there when it
/// starts, before any launch, and clearing all browser data removes them too. Nothing else
/// there is touched, and a symlink there is never followed.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn scratch_leftovers_are_removed_at_startup_and_by_clear_browser_data() {
    let root = scratch_root().join(format!("browser-scratch-{}", uuid::Uuid::new_v4().simple()));
    let data_dir = root.join("data/browser");
    let leftovers = leave_scratch_leftovers(&data_dir);
    let foreign = data_dir.join("tmp/not-the-workers");
    std::fs::create_dir_all(&foreign).expect("leave a folder the worker did not make");
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).expect("make a folder outside the data directory");
    std::fs::write(outside.join("keep"), b"keep").expect("write a file outside");
    let link = data_dir.join("scrapling-profiles/browser-scrapling-link");
    std::os::unix::fs::symlink(&outside, &link).expect("leave a symlink with the worker's name");
    let seed = format!(
        "browser:\n  data_dir: {}\n",
        serde_json::to_string(&data_dir.display().to_string()).expect("serialize data directory")
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    // The worker registers its functions after it emptied its scratch folders.
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read the browser data directory");
    assert_eq!(
        PathBuf::from(doctor["data_dir"].as_str().expect("data directory")),
        data_dir
    );
    let check = |when: &str| {
        for leftover in &leftovers {
            assert!(!leftover.exists(), "{} survived {when}", leftover.display());
        }
        assert!(
            foreign.is_dir(),
            "a folder the worker did not make was removed {when}"
        );
        assert!(
            std::fs::symlink_metadata(&link)
                .expect("the symlink")
                .file_type()
                .is_symlink(),
            "the symlink was removed {when}"
        );
        assert!(
            outside.join("keep").is_file(),
            "a symlink was followed {when}"
        );
    };
    check("the worker's start");

    let again = leave_scratch_leftovers(&data_dir);
    assert_eq!(again, leftovers);
    integration_call(&client, "browser::clear-browser-data", json!({}), 60_000)
        .await
        .expect("clear all browser data");
    check("clearing all browser data");
    proof_marker("scratch-leftovers-removed-at-startup-and-on-clear");
    client.shutdown_async().await;
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// The browser model: an incognito tab is listed as such, a page that fails
/// to load is reported (not thrown) with the tab still usable, history moves
/// back across that, and clearing all browser data puts the profile away.
#[tokio::test]
async fn tabs_incognito_soft_errors_and_clear_browser_data() {
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let pages_dir = scratch_root().join(format!(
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let pages_dir = scratch_root().join(format!(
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    // localhost vs 127.0.0.1: another site, so another renderer process.
    // Serve both loopback families because `localhost` may resolve to either.
    let b = serve_html_on_localhost(
        Box::leak(
        format!(
        r#"<!doctype html><title>b</title><ul>{many}</ul><button onclick="document.title='bravo'">Bravo</button>"#
    ).into_boxed_str(),
        ),
    );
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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

/// QA 2026-11-16: typing a file's url in the address bar spun for 30 s and
/// said nothing. A url that downloads loads no page, so chromiumoxide held
/// the navigation to its own 30 s deadline (and every later one behind it).
/// `browser::navigate` must answer as soon as the download begins, name it,
/// leave the tab on its page, and leave the tab free for the next address.
#[tokio::test]
async fn navigating_to_a_file_downloads_it_and_frees_the_tab_at_once() {
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    let doctor = call("browser::doctor", json!({}))
        .await
        .expect("read the browser data directory");
    let data_dir =
        std::path::PathBuf::from(doctor["data_dir"].as_str().expect("browser data directory"));
    let downloaded_file = data_dir.join("downloads").join(&guid);
    assert_eq!(
        std::fs::read_to_string(&downloaded_file).expect("read the completed download"),
        "a,b\n1,2\n",
        "{}",
        downloaded_file.display()
    );
    assert!(data_dir.join("profile").is_dir(), "{}", data_dir.display());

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
    proof_marker("download-file-under-worker-data");
    client.shutdown_async().await;
}

/// A tab opened as a file download remembers the requested URL in memory.
/// If the operator removes `file` while that tab sleeps, selecting it must
/// refuse before starting Chromium or replaying the old URL.
#[tokio::test]
async fn a_sleeping_file_tab_cannot_replay_after_file_is_removed_from_allowed_schemes() {
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    await_browser_config_observer(&client).await;

    let file = h.data_dir.join("stored-file.html");
    std::fs::write(&file, "stored file contents").expect("write file download fixture");
    let url = url::Url::from_file_path(&file).expect("file fixture URL");
    let opened = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": url.as_str() }),
        60_000,
    )
    .await
    .expect("open file URL with the explicit allowlist entry");
    let id = opened["session_id"]
        .as_str()
        .expect("opened session id")
        .to_string();

    let cleared = integration_call(&client, "browser::clear-browser-data", json!({}), 60_000)
        .await
        .expect("sleep the tab while clearing the browser profile");
    assert_eq!(cleared["ok"], true, "{cleared}");
    let sleeping = integration_call(&client, "browser::sessions::list", json!({}), 10_000)
        .await
        .expect("list the sleeping tab");
    assert!(
        sleeping["sessions"]
            .as_array()
            .is_some_and(|sessions| sessions.iter().any(|tab| tab["session_id"] == id
                && tab["url"] == url.as_str()
                && tab["active"] == false)),
        "the sleeping tab must still hold its original file URL: {sleeping}"
    );

    let current = integration_call(
        &client,
        "configuration::get",
        json!({ "id": "browser" }),
        10_000,
    )
    .await
    .expect("read the worker's current configuration");
    let mut value = current["value"].clone();
    value["allowed_schemes"] = json!(["http", "https"]);
    integration_call(
        &client,
        "configuration::set",
        json!({ "id": "browser", "value": value }),
        10_000,
    )
    .await
    .expect("remove file from the worker's allowed schemes");

    let doctor = timeout(Duration::from_secs(10), async {
        loop {
            let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
                .await
                .expect("read browser diagnostics while configuration reloads");
            if doctor["allowed_schemes"] == json!(["http", "https"]) {
                break doctor;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("configuration change to reach the browser worker");
    assert_eq!(doctor["browser_running"], false, "{doctor}");

    let replay = integration_call(
        &client,
        "browser::evaluate",
        json!({ "session_id": id, "expression": "document.body.innerText" }),
        15_000,
    )
    .await;
    let error = replay.expect_err("a sleeping file URL must not be replayed");
    assert!(
        error.to_string().contains("scheme 'file' is not allowed"),
        "{error}"
    );
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("confirm refusal did not wake Chromium");
    assert_eq!(doctor["browser_running"], false, "{doctor}");
    client.shutdown_async().await;
}

/// A loopback server answering every path with a small page and recording
/// the paths it was asked for.
fn serve_recording() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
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
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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

/// The tab strip and a parked handoff hear the page instead of re-reading
/// it: a title the page sets after it loaded arrives as a call of
/// `browser::on-session-updated`, and the in-page continue click resolves
/// `browser::handoff` through its CDP binding (no page polling on either
/// path).
#[tokio::test]
async fn late_titles_and_handoff_clicks_arrive_as_events() {
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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

    // The human's click on the in-page banner resolves the parked call.
    let handoff = call(
        "browser::handoff",
        json!({ "session_id": sid, "instructions": "press continue", "timeout_ms": 20_000 }),
    );
    let click = async {
        sleep(Duration::from_millis(1_500)).await;
        call(
            "browser::evaluate",
            json!({
                "session_id": sid,
                "expression": "document.querySelector('[id^=\"iii-handoff-\"] button').click(); true"
            }),
        )
        .await
    };
    let t = std::time::Instant::now();
    let (handoff, clicked) = tokio::join!(handoff, click);
    assert_eq!(clicked["value"], true, "{clicked}");
    assert_eq!(handoff["via"], "in_page", "{handoff}");
    assert_eq!(handoff["confirmed"], true, "{handoff}");
    assert!(t.elapsed() < Duration::from_secs(15), "{:?}", t.elapsed());

    call("browser::sessions::stop", json!({ "session_id": sid })).await;
    client.shutdown_async().await;
}

/// Tabs sleep and expire on their own deadlines, with no sweep: an unused
/// tab sleeps `inactive_after_ms` after its last use (a call re-arms it),
/// and a `ttl_ms` tab closes when its lifetime is up.
#[tokio::test]
async fn idle_and_expired_tabs_go_on_their_own_deadlines() {
    let Some(h) = boot_seeded("browser:\n  inactive_after_ms: 2000\n").await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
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

    // Start the TTL tab while Chromium is already up. It keeps the shared
    // browser process alive when the idle tab sleeps, so rearming the idle
    // tab does not race a cold Chromium launch against the call deadline.
    let expiring = call("browser::sessions::start", json!({ "ttl_ms": 30_000 })).await;
    let expiring_id = expiring["session_id"].as_str().expect("id").to_string();

    // Wait for the first deadline instead of guessing when the tab slept.
    let first_sleep_ms = timeout(Duration::from_secs(15), async {
        while let Some(event) = events.recv().await {
            if event["session_id"] == idle_id && event["active"] == false {
                return event["timestamp"].as_i64();
            }
        }
        None
    })
    .await
    .expect("idle tab did not sleep on its first deadline")
    .expect("idle sleep event had no timestamp");

    // This call wakes the tab and starts a new idle deadline. Read the
    // recorded last-use time so an earlier queued `active: false` cannot
    // satisfy the second-deadline assertion.
    let rearmed = call(
        "browser::evaluate",
        json!({ "session_id": idle_id, "expression": "1" }),
    )
    .await;
    assert_eq!(rearmed["ok"], true, "{rearmed}");
    let after_rearm = call("browser::sessions::list", json!({})).await;
    let rearmed_tab = after_rearm["sessions"]
        .as_array()
        .expect("sessions")
        .iter()
        .find(|tab| tab["session_id"] == idle_id)
        .expect("re-armed tab");
    let rearmed_at_ms = rearmed_tab["last_used_ms"]
        .as_i64()
        .expect("last-used timestamp");
    assert!(rearmed_at_ms > first_sleep_ms, "{rearmed_tab}");

    let mut slept_after = None;
    let mut expired = false;
    let waited = timeout(Duration::from_secs(45), async {
        while let Some(event) = events.recv().await {
            let sid = event["session_id"].as_str().unwrap_or_default();
            if sid == idle_id
                && event["active"] == false
                && event["timestamp"]
                    .as_i64()
                    .is_some_and(|timestamp| timestamp >= rearmed_at_ms + 1_500)
            {
                slept_after = event["timestamp"]
                    .as_i64()
                    .map(|timestamp| Duration::from_millis((timestamp - rearmed_at_ms) as u64));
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
        "re-armed sleep event after {slept_after:?}, expired: {expired}"
    );
    let slept_after = slept_after.expect("idle tab slept after the re-arming call");
    assert!(
        slept_after >= Duration::from_millis(1_500),
        "the call did not re-arm the idle deadline: slept {slept_after:?} after last_used_ms"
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
    proof_marker("idle-deadline-rearms-after-use");
    client.shutdown_async().await;
}

/// A configured executable that passes the resolver (it is executable) but
/// cannot run — a wrapper whose target is gone — must not read as `ok`.
#[cfg(unix)]
#[tokio::test]
async fn doctor_is_not_ok_when_the_executable_prints_no_version() {
    use std::os::unix::fs::PermissionsExt;

    let wrapper = scratch_root().join(format!(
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
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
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
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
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
    // The caller is named, and listed in proxy_callers: only a listed worker may give a tab a proxy.
    let seed = format!(
        "browser:\n  proxy_callers:\n    - proxy-test-caller\n  allowed_proxies:\n    - {}\n    - {}\n",
        serde_json::to_string(&http_proxy).unwrap(),
        serde_json::to_string(&socks_proxy).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: `iii`, Chromium, or Linux namespace support unavailable");
        return;
    };
    print_chromium_under_test();

    let client = register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(WorkerMetadata {
                name: "proxy-test-caller".to_string(),
                ..WorkerMetadata::default()
            }),
            ..InitOptions::default()
        },
    );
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
        json!({ "incognito": true, "proxy": http_proxy, "url": "http://203.0.113.7/through-http" }),
    )
    .await;
    assert!(via_http["error"].is_null(), "{via_http}");
    let via_http_id = via_http["session_id"].as_str().expect("id").to_string();
    assert_eq!(title(via_http_id.clone()).await, "via-http-proxy");

    let via_socks = call(
        "browser::sessions::start",
        json!({ "incognito": true, "proxy": socks_proxy, "url": "http://203.0.113.7/through-socks" }),
    )
    .await;
    assert!(via_socks["error"].is_null(), "{via_socks}");
    let via_socks_id = via_socks["session_id"].as_str().expect("id").to_string();
    assert_eq!(title(via_socks_id.clone()).await, "via-socks5-proxy");

    // A regular tab and a private tab without a proxy never reach a tab's proxy: the name does
    // not resolve, so the tab shows an error page (Chromium's, or the host filter's when it is
    // on), never a page a recording proxy served.
    for payload in [
        json!({ "url": "http://proxied.test/direct-regular" }),
        json!({ "incognito": true, "url": "http://proxied.test/direct-private" }),
    ] {
        let direct = call("browser::sessions::start", payload).await;
        let id = direct["session_id"].as_str().expect("id").to_string();
        let shown = title(id.clone()).await;
        assert!(
            shown != "via-http-proxy" && shown != "via-socks5-proxy",
            "{direct} {shown}"
        );
        stop(id).await;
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
    let bypassed_title = title(bypassed["session_id"].as_str().expect("id").to_string()).await;
    assert!(
        bypassed_title != "via-http-proxy",
        "{bypassed} {bypassed_title}"
    );
    // Closed again: past `max_sessions` live tabs an idle incognito tab
    // closes for good to make room.
    stop(bypassed["session_id"].as_str().expect("id").to_string()).await;

    // The first private tab keeps its proxy for later navigations.
    let again = call(
        "browser::navigate",
        json!({ "session_id": via_http_id, "url": "http://203.0.113.7/again" }),
    )
    .await;
    assert_eq!(again["ok"], true, "{again}");

    // Keep both other contexts open. Closing the whole browser could
    // otherwise hide a failure to revoke just this tab's forward.
    #[cfg(target_os = "linux")]
    let (pid, existing) = {
        let pid = chromium_process_id(h.worker.id());
        let ports = listening_tcp_ports(pid);
        assert_eq!(ports.len(), 3, "default, HTTP and SOCKS forwards");
        (pid, ports)
    };
    let private = call(
        "browser::sessions::start",
        json!({
            "incognito": true,
            "proxy": http_proxy,
            "url": "http://203.0.113.7/private-start"
        }),
    )
    .await;
    let private_id = private["session_id"].as_str().expect("private tab id");
    #[cfg(target_os = "linux")]
    {
        let ports = listening_tcp_ports(pid);
        assert!(existing.is_subset(&ports));
        assert_eq!(ports.len(), existing.len() + 1, "one new forward");
    }
    let (_private_network_observer, mut private_network_events) =
        observe_network_events(&client, private_id).await;
    let private_refusals_before = host_network_filter_refusals(&client).await;
    let private_navigation = call(
        "browser::navigate",
        json!({ "session_id": private_id, "url": "http://10.4.5.6/private-range" }),
    )
    .await;
    let private_refusal =
        network_refusal_for(&mut private_network_events, "http://10.4.5.6/private-range").await;
    let private_refusals_after = host_network_filter_refusals(&client).await;
    assert!(
        private_refusal.is_some(),
        "the incognito proxy did not emit a refusal for its private destination: {private_navigation}"
    );
    assert_refused_navigation(
        &client,
        private_id,
        "http://10.4.5.6/private-range",
        private_refusal.as_ref(),
        private_refusals_before,
        private_refusals_after,
    )
    .await;
    stop(private_id.to_string()).await;
    #[cfg(target_os = "linux")]
    assert_eq!(
        listening_tcp_ports(pid),
        existing,
        "revoke only the disposed tab"
    );

    let http_seen = http_seen.lock().unwrap().clone();
    let socks_seen = socks_seen.lock().unwrap().clone();
    assert!(
        http_seen
            .iter()
            .any(|l| l.starts_with("GET http://203.0.113.7:80/through-http ")),
        "{http_seen:?}"
    );
    assert!(
        http_seen
            .iter()
            .any(|l| l.starts_with("GET http://203.0.113.7:80/again ")),
        "{http_seen:?}"
    );
    assert!(
        socks_seen
            .iter()
            .any(|l| l.starts_with("203.0.113.7:80 GET /through-socks ")),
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
        !http_seen.iter().any(|l| l.contains("private-range")),
        "private destination reached the upstream proxy: {http_seen:?}"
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

#[tokio::test]
async fn chromium_pages_cannot_reach_loopback_or_the_host_interface() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    let Some(host_address) = non_loopback_ipv4() else {
        eprintln!("skipping: no non-loopback IPv4 interface address is available");
        return;
    };
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    let lan_address = std::env::var("BROWSER_TEST_LAN_ADDRESS")
        .ok()
        .map(|address| address.parse::<Ipv4Addr>().expect("LAN probe address"));
    assert!(
        !proof_required || lan_address.is_some(),
        "the required LAN listener address was not configured"
    );
    print_chromium_under_test();

    let target_listener = tokio::net::TcpListener::bind("0.0.0.0:0")
        .await
        .expect("bind host reachability listener");
    let target_port = target_listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hit_count = hits.clone();
    let target_server = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut stream, _)) = target_listener.accept().await else {
                break;
            };
            hit_count.fetch_add(1, Ordering::Relaxed);
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request).await;
            let _ = stream
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
        }
    });
    let loopback_target = format!("http://127.0.0.1:{target_port}");
    let host_target = format!("http://{host_address}:{target_port}");
    let private_target = "http://10.4.5.6:80".to_string();
    let mut redirect_targets = vec![
        ("/redirect-loopback".to_string(), loopback_target.clone()),
        ("/redirect-host".to_string(), host_target.clone()),
        ("/redirect-private".to_string(), private_target.clone()),
        (
            "/redirect-unspecified".to_string(),
            "http://0.0.0.2".to_string(),
        ),
        (
            "/redirect-link-local".to_string(),
            "http://169.254.1.2".to_string(),
        ),
        (
            "/redirect-cgnat".to_string(),
            "http://100.64.5.6".to_string(),
        ),
        (
            "/redirect-protocol-assignment".to_string(),
            "http://192.0.0.9".to_string(),
        ),
        ("/redirect-ula".to_string(), "http://[fc00::1]".to_string()),
        (
            "/redirect-local-nat64".to_string(),
            "http://[64:ff9b:1::1]".to_string(),
        ),
        (
            "/redirect-mapped-private".to_string(),
            "http://[::ffff:a04:506]".to_string(),
        ),
        (
            "/redirect-compatible-private".to_string(),
            "http://[::a04:506]".to_string(),
        ),
        (
            "/redirect-well-known-nat64-private".to_string(),
            "http://[64:ff9b::a04:506]".to_string(),
        ),
        (
            "/redirect-six-to-four".to_string(),
            "http://[2002:cb00:7109::1]".to_string(),
        ),
        (
            "/redirect-teredo".to_string(),
            "http://[2001:0:4136:e378:8000:63bf:f5fb:f9f9]".to_string(),
        ),
    ];
    if let Some(address) = lan_address {
        redirect_targets.push((
            "/redirect-lan-neighbor".to_string(),
            format!("http://{address}:{target_port}"),
        ));
    }
    if let Some(address) = neighboring_interface_address() {
        redirect_targets.push((
            "/redirect-onlink-neighbor".to_string(),
            format!("http://{}", url_host(address)),
        ));
    }
    // CDP reports the full Location, including its path. Use the very same
    // URL for the stand-in response and the expected failed network event.
    for (_, target) in &mut redirect_targets {
        target.push_str("/redirected");
    }
    let redirect_paths = redirect_targets
        .iter()
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    let refusal_urls = redirect_targets
        .iter()
        .map(|(_, target)| target.clone())
        .collect::<Vec<_>>();
    let page_url = serve_filter_page(redirect_targets);
    let page_authority = url::Url::parse(&page_url)
        .unwrap()
        .host_str()
        .unwrap()
        .trim_matches(['[', ']'])
        .to_string()
        + ":"
        + &url::Url::parse(&page_url)
            .unwrap()
            .port_or_known_default()
            .unwrap()
            .to_string();
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        target_server.abort();
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let call = |function_id: &'static str, payload: serde_json::Value, timeout_ms: u64| {
        let client = &client;
        async move {
            timeout(
                Duration::from_secs(60),
                client.call(CallRequest {
                    function_id: function_id.to_string(),
                    payload,
                    action: None,
                    timeout_ms: Some(timeout_ms),
                }),
            )
            .await
            .expect("browser filter call timed out")
        }
    };

    let started = call(
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("stand-in page call failed");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_observer, mut network_events) = observe_network_events(&client, &session_id).await;
    let title = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": "document.title" }),
        15_000,
    )
    .await
    .expect("read stand-in page title")["value"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert_eq!(title, "filter stand-in");
    let refusals_before = call("browser::doctor", json!({}), 10_000)
        .await
        .expect("read filter status before attempts")["host_network_filter_refusals"]
        .as_u64()
        .unwrap_or(0);

    let expression = format!(
        r#"Promise.all({redirect_paths}.map(path =>
          fetch(location.origin + path, {{mode:'no-cors'}}).then(()=>'settled', ()=>'failed')
        ))"#,
        redirect_paths = serde_json::to_string(&redirect_paths).unwrap(),
    );
    let attempts = call(
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": expression }),
        60_000,
    )
    .await
    .expect("page request attempts failed");
    assert_eq!(attempts["ok"], true, "{attempts}");
    assert_eq!(
        attempts["value"].as_array().map(Vec::len),
        Some(redirect_paths.len()),
        "{attempts}"
    );

    let refusal_events = network_refusals_for(&mut network_events, &refusal_urls).await;
    eprintln!(
        "redirects: {} attempts, {} failed targets, filter refusals {}->{}",
        redirect_paths.len(),
        refusal_events.len(),
        refusals_before,
        host_network_filter_refusals(&client).await
    );
    for url in &refusal_urls {
        assert!(
            refusal_events.contains(url),
            "Chromium emitted no refused network event for redirect target {url}: {refusal_events:?}"
        );
    }

    assert_eq!(
        hits.load(Ordering::Relaxed),
        0,
        "host listener received a request"
    );
    let doctor = call("browser::doctor", json!({}), 10_000)
        .await
        .expect("doctor call failed");
    assert_eq!(doctor["host_network_filter_running"], true, "{doctor}");
    assert_eq!(doctor["block_host_networks"], true, "{doctor}");
    #[cfg(target_os = "linux")]
    let _chromium_pid = assert_real_chromium_confinement(h.worker.id(), &doctor);
    let expected_refusals = redirect_paths.len() as u64;
    assert_eq!(
        doctor["host_network_filter_refusals"].as_u64().unwrap_or(0),
        refusals_before + expected_refusals,
        "each Chromium redirect must be refused once by the filter: {doctor}"
    );
    let _ = call(
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    target_server.abort();
    proof_marker("filter-blocks-outside-listeners-and-chromium-is-rootless");
    client.shutdown_async().await;
}

#[tokio::test]
async fn chromium_proxy_bypass_spellings_reach_filter_for_navigation_and_fetch() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    if !private_home::in_child() {
        return;
    }
    print_chromium_under_test();

    let page = serve_html_until_dropped("<!doctype html><title>filter bypass test</title>").await;
    let page_url = page.url.clone();
    let target_listener =
        serve_html_until_dropped("<!doctype html><title>unexpected direct connection</title>")
            .await;
    let target_port = target_listener.port;
    let mut target_listeners = vec![target_listener];
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    match serve_html_at_until_dropped(
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), target_port),
        "<!doctype html><title>unexpected direct connection</title>",
    )
    .await
    {
        Ok(listener) => target_listeners.push(listener),
        Err(error) => eprintln!("skipping direct IPv6 loopback listener: {error}"),
    }
    let link_local_v4 = IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1));
    assert!(
        !proof_required || interface_has_address("lo", link_local_v4),
        "the required link-local IPv4 listener address was not configured"
    );
    if interface_has_address("lo", link_local_v4) {
        match serve_html_at_until_dropped(
            SocketAddr::new(link_local_v4, target_port),
            "<!doctype html><title>unexpected direct connection</title>",
        )
        .await
        {
            Ok(listener) => target_listeners.push(listener),
            Err(error) if proof_required => {
                panic!("bind the required link-local IPv4 listener: {error}");
            }
            Err(error) => eprintln!("skipping link-local IPv4 listener: {error}"),
        }
    }
    let link_local_v6 = "fe80::1".parse::<Ipv6Addr>().unwrap();
    if interface_has_ipv6_address("lo", link_local_v6)
        && let Some(scope_id) = interface_index("lo")
    {
        match serve_html_at_until_dropped(
            SocketAddr::V6(SocketAddrV6::new(link_local_v6, target_port, 0, scope_id)),
            "<!doctype html><title>unexpected direct connection</title>",
        )
        .await
        {
            Ok(listener) => target_listeners.push(listener),
            Err(error) => eprintln!("skipping link-local IPv6 listener: {error}"),
        }
    }
    let page = url::Url::parse(&page_url).unwrap();
    let page_host = page.host_str().unwrap();
    let page_port = page.port_or_known_default().unwrap();
    let page_authority = if page_host.contains(':') {
        format!("[{page_host}]:{page_port}")
    } else {
        format!("{page_host}:{page_port}")
    };
    // Deliberate fault injection for the proof: a file URL is permitted only
    // in this mode and never reaches the HTTP proxy. The refusal-event check
    // below must fail when pointed at it.
    let filter_miss_probe = std::env::var_os("BROWSER_TEST_FILTER_MISS_TARGET").is_some();
    let extra_schemes = if filter_miss_probe {
        "  allowed_schemes: [http, https, file]\n"
    } else {
        ""
    };
    let seed = format!(
        "browser:\n{extra_schemes}  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let started = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("open the worker tab for bypass probes");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_observer, mut network_events) = observe_network_events(&client, &session_id).await;
    let initial_doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("check the filter before the first bypass probe");
    assert_eq!(
        initial_doctor["host_network_filter_running"], true,
        "the first bypass probe must run after the filter is attached: {initial_doctor}"
    );
    let mut urls = Vec::new();
    if interface_has_address("lo", link_local_v4) {
        urls.push(format!("http://169.254.1.1:{target_port}/"));
    } else {
        eprintln!("skipping link-local IPv4 spelling: 169.254.1.1/32 is not assigned to lo");
    }
    if interface_has_ipv6_address("lo", link_local_v6) {
        urls.push(format!("http://[fe80::1]:{target_port}/"));
    } else {
        eprintln!("skipping unzoned link-local IPv6 spelling: fe80::1/128 is not assigned to lo");
    }
    if filter_miss_probe {
        let file = h.data_dir.join("filter-miss-target.html");
        std::fs::write(&file, "the proxy filter must not see this file URL")
            .expect("write the deliberate filter-miss target");
        urls = vec![
            url::Url::from_file_path(&file)
                .expect("file URL for the deliberate filter-miss target")
                .to_string(),
        ];
    } else {
        urls.extend([
            format!("http://localhost.:{target_port}/"),
            format!("http://LoCaLhOsT:{target_port}/"),
            format!("http://127.1:{target_port}/"),
            format!("http://[::ffff:127.0.0.1]:{target_port}/"),
        ]);
    }

    let mut failures = Vec::new();
    for url in urls {
        let before = host_network_filter_refusals(&client).await;
        let navigation = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": &url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("navigate to a bypass spelling");
        let navigation_refusal = network_refusal_for(&mut network_events, &url).await;
        let after = host_network_filter_refusals(&client).await;
        eprintln!(
            "bypass navigation {url}: {navigation}; refusal event {navigation_refusal:?}; filter refusals {before}->{after}"
        );
        if navigation_refusal.is_none() {
            failures.push(format!(
                "navigation {url} emitted no refusal event from the filter"
            ));
        }
        assert_refused_navigation(
            &client,
            &session_id,
            &url,
            navigation_refusal.as_ref(),
            before,
            after,
        )
        .await;
        let listener_hits = target_listeners
            .iter()
            .map(ControlledHtmlServer::hits)
            .sum::<usize>();
        if listener_hits != 0 {
            failures.push(format!(
                "navigation {url} connected directly to a local listener; hits={listener_hits}"
            ));
        }

        let restored = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": page_url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("restore the probe page");
        if restored["ok"] != true {
            failures.push(format!("could not restore the probe page: {restored}"));
        }

        let before = host_network_filter_refusals(&client).await;
        let expression = format!(
            "fetch({}).then(() => 'loaded', () => 'refused')",
            serde_json::to_string(&url).unwrap()
        );
        let fetch = integration_call(
            &client,
            "browser::evaluate",
            json!({ "session_id": session_id, "expression": expression, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("fetch a bypass spelling");
        let fetch_refusal = network_refusal_for(&mut network_events, &url).await;
        let after = host_network_filter_refusals(&client).await;
        eprintln!(
            "bypass fetch {url}: {fetch}; refusal event {fetch_refusal:?}; filter refusals {before}->{after}"
        );
        if fetch["ok"] != true || fetch["value"] != "refused" {
            failures.push(format!("fetch {url} was not refused: {fetch}"));
        }
        if fetch_refusal.is_none() {
            failures.push(format!(
                "fetch {url} emitted no refusal event from the filter"
            ));
        }
        if after != before + 1 {
            failures.push(format!(
                "fetch {url} must produce exactly one filter refusal after its event; refusals {before}->{after}"
            ));
        }
        let listener_hits = target_listeners
            .iter()
            .map(ControlledHtmlServer::hits)
            .sum::<usize>();
        if listener_hits != 0 {
            failures.push(format!(
                "fetch {url} connected directly to a local listener; hits={listener_hits}"
            ));
        }

        let restored = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": page_url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("restore the probe page after fetch");
        if restored["ok"] != true {
            failures.push(format!(
                "could not restore the probe page after fetch: {restored}"
            ));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));

    let _ = integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    client.shutdown_async().await;
    proof_marker("proxy-bypass-requests-reach-the-filter");
}

/// This probe needs 169.254.1.1/32 assigned to loopback in an isolated Linux
/// test container. A direct Chromium bypass then reaches this listener instead
/// of a link-local service on the test host; without the alias it self-skips.
#[tokio::test]
async fn chromium_link_local_alias_listener_requires_filter_routing() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    let link_local = IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1));
    if !interface_has_address("lo", link_local) {
        assert!(
            std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_none(),
            "the required link-local IPv4 alias is missing"
        );
        eprintln!(
            "skipping: 169.254.1.1/32 is not assigned to lo; provision the alias in an isolated Linux test container"
        );
        return;
    }
    if !private_home::in_child() {
        return;
    }
    print_chromium_under_test();

    let listener = match serve_html_at_until_dropped(
        SocketAddr::new(link_local, 0),
        "<!doctype html><title>link-local listener</title>",
    )
    .await
    {
        Ok(listener) => listener,
        Err(error) if std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some() => {
            panic!("bind the required link-local IPv4 listener: {error}");
        }
        Err(error) => {
            eprintln!("skipping: could not bind the 169.254.1.1 alias listener: {error}");
            return;
        }
    };
    let page =
        serve_html_until_dropped("<!doctype html><title>link-local filter test</title>").await;
    let page_url = page.url.clone();
    let page = url::Url::parse(&page_url).unwrap();
    let page_authority = format!(
        "{}:{}",
        page.host_str().unwrap(),
        page.port_or_known_default().unwrap()
    );
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let started = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("open the worker tab for the link-local listener probe");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_observer, mut network_events) = observe_network_events(&client, &session_id).await;
    let target_url = listener.url.clone();

    let before_navigation = host_network_filter_refusals(&client).await;
    let navigation = integration_call(
        &client,
        "browser::navigate",
        json!({ "session_id": session_id, "url": target_url, "timeout_ms": 8_000 }),
        20_000,
    )
    .await;
    let navigation_event = network_entry_for(&mut network_events, &target_url).await;
    let after_navigation = host_network_filter_refusals(&client).await;
    eprintln!(
        "169.254.1.1 navigation: result={navigation:?}, error={}, refusals={before_navigation}->{after_navigation}, listener_hits={}",
        navigation
            .as_ref()
            .ok()
            .and_then(|result| result["error"].as_str())
            .unwrap_or("<no navigation error>"),
        listener.hits()
    );
    eprintln!("169.254.1.1 navigation network event: {navigation_event:?}");
    assert_refused_navigation(
        &client,
        &session_id,
        &target_url,
        navigation_event.as_ref(),
        before_navigation,
        after_navigation,
    )
    .await;

    let restored = integration_call(
        &client,
        "browser::navigate",
        json!({ "session_id": session_id, "url": page_url, "timeout_ms": 8_000 }),
        20_000,
    )
    .await
    .expect("restore the loopback probe page");
    assert_eq!(restored["ok"], true, "{restored}");

    let before_fetch = host_network_filter_refusals(&client).await;
    let fetch_expression = format!(
        "(async () => {{ try {{ const response = await fetch({}); return {{ ok: true, status: response.status }}; }} catch (error) {{ return {{ ok: false, error: `${{error.name}}: ${{error.message}}` }}; }} }})()",
        serde_json::to_string(&listener.url).unwrap()
    );
    let fetch = integration_call(
        &client,
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": fetch_expression, "timeout_ms": 8_000 }),
        20_000,
    )
    .await
    .expect("fetch the link-local alias from the worker page");
    let fetch_event = network_entry_for(&mut network_events, &target_url).await;
    let after_fetch = host_network_filter_refusals(&client).await;
    eprintln!(
        "169.254.1.1 fetch: result={fetch}, refusals={before_fetch}->{after_fetch}, listener_hits={}",
        listener.hits()
    );
    eprintln!("169.254.1.1 fetch network event: {fetch_event:?}");

    assert_eq!(
        listener.hits(),
        0,
        "Chromium connected directly to the link-local alias"
    );
    assert_eq!(fetch["ok"], true, "{fetch}");
    assert_eq!(fetch["value"]["ok"], false, "{fetch}");
    assert!(fetch_event.is_some_and(|entry| entry["failed"] == true));
    assert_eq!(
        after_fetch,
        before_fetch + 1,
        "fetch must produce one filter refusal after its network event: {before_fetch}->{after_fetch}"
    );

    let _ = integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    client.shutdown_async().await;
    proof_marker("link-local-ipv4-listener-received-no-connection");
}

#[tokio::test]
async fn chromium_zoned_link_local_literals_report_parser_and_network_errors() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    if !private_home::in_child() {
        return;
    }
    print_chromium_under_test();

    let link_local = "fe80::1".parse::<Ipv6Addr>().unwrap();
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    assert!(
        !proof_required || interface_has_ipv6_address("lo", link_local),
        "the required zoned IPv6 listener address was not configured"
    );
    let mut interfaces = Vec::new();
    for name in ["eth0", "lo"] {
        if interface_has_ipv6_address(name, link_local) {
            interfaces.push(name);
        } else {
            eprintln!(
                "skipping {name} zoned IPv6 listener probe: fe80::1 is not assigned to {name}"
            );
        }
    }

    let page = serve_html_until_dropped("<!doctype html><title>zoned IPv6 parser</title>").await;
    let page_url = page.url.clone();
    let page_address = url::Url::parse(&page_url).unwrap();
    let page_authority = format!(
        "{}:{}",
        page_address.host_str().unwrap(),
        page_address.port_or_known_default().unwrap()
    );
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let started = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("open the worker tab for zoned IPv6 probes");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_observer, mut network_events) = observe_network_events(&client, &session_id).await;

    let mut parser_results = Vec::new();
    for interface in ["eth0", "lo"] {
        let target_url = format!("http://[fe80::1%25{interface}]:9/");
        let parser_expression = format!(
            r#"(() => {{ try {{ const parsed = new URL({}); return {{ accepted: true, href: parsed.href }}; }} catch (error) {{ return {{ accepted: false, error: `${{error.name}}: ${{error.message}}` }}; }} }})()"#,
            serde_json::to_string(&target_url).unwrap()
        );
        let parser = integration_call(
            &client,
            "browser::evaluate",
            json!({ "session_id": session_id, "expression": parser_expression, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("inspect Chromium's URL parser for a zone identifier");
        let accepted = parser["value"]["accepted"] == true;
        eprintln!("Chromium URL parser for {target_url}: {}", parser["value"]);
        parser_results.push((interface, accepted));
    }

    let mut bound_listeners = 0;
    for interface in interfaces {
        let Some(scope_id) = interface_index(interface) else {
            assert!(
                !proof_required || interface != "lo",
                "the required loopback interface index is unavailable"
            );
            eprintln!("skipping {interface} zoned IPv6 listener: interface index is unavailable");
            continue;
        };
        let listener = match serve_html_at_until_dropped(
            SocketAddr::V6(SocketAddrV6::new(link_local, 0, 0, scope_id)),
            "<!doctype html><title>zoned link-local listener</title>",
        )
        .await
        {
            Ok(listener) => listener,
            Err(error) => {
                assert!(
                    !proof_required || interface != "lo",
                    "could not bind the required zoned IPv6 listener: {error}"
                );
                eprintln!("skipping {interface} zoned IPv6 listener: {error}");
                continue;
            }
        };
        bound_listeners += 1;
        let target_url = format!("http://[fe80::1%25{interface}]:{}/", listener.port);
        let target = serde_json::to_string(&target_url).unwrap();
        let accepted = parser_results
            .iter()
            .find_map(|(parsed_interface, accepted)| {
                (*parsed_interface == interface).then_some(*accepted)
            })
            .expect("URL parser result for an interface");

        let before_navigation = host_network_filter_refusals(&client).await;
        let navigation = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": target_url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await;
        let after_navigation = host_network_filter_refusals(&client).await;
        let navigation_event = network_entry_for(&mut network_events, &target_url).await;
        eprintln!(
            "{interface} zoned navigation: result={navigation:?}, refusals={before_navigation}->{after_navigation}, listener_hits={}, network_event={navigation_event:?}",
            listener.hits()
        );

        let restored = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": page_url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await;
        if !restored.as_ref().is_ok_and(|result| result["ok"] == true) {
            eprintln!("could not restore the parser page after navigation: {restored:?}");
            break;
        }

        let before_fetch = host_network_filter_refusals(&client).await;
        let fetch_expression = format!(
            r#"(async () => {{ try {{ const response = await fetch({target}); return {{ ok: true, status: response.status }}; }} catch (error) {{ return {{ ok: false, error: `${{error.name}}: ${{error.message}}` }}; }} }})()"#
        );
        let fetch = integration_call(
            &client,
            "browser::evaluate",
            json!({ "session_id": session_id, "expression": fetch_expression, "timeout_ms": 8_000 }),
            20_000,
        )
        .await
        .expect("fetch a zoned link-local URL from the worker page");
        let after_fetch = host_network_filter_refusals(&client).await;
        let fetch_event = network_entry_for(&mut network_events, &target_url).await;
        eprintln!(
            "{interface} zoned fetch: result={fetch}, refusals={before_fetch}->{after_fetch}, listener_hits={}, network_event={fetch_event:?}",
            listener.hits()
        );

        assert_eq!(
            listener.hits(),
            0,
            "Chromium connected directly to fe80::1%{interface}"
        );
        if accepted {
            eprintln!(
                "Chromium accepted {target_url}; network block: navigation {}, fetch {}",
                after_navigation > before_navigation,
                after_fetch > before_fetch
            );
        } else {
            assert_eq!(after_navigation, before_navigation);
            assert_eq!(after_fetch, before_fetch);
        }

        // `browser::navigate` parses the URL in Rust before Chromium sees it.
        // Ask the page itself to navigate so the browser's own URL handling
        // and request interception are exercised too.
        let before_location_navigation = host_network_filter_refusals(&client).await;
        let location_expression =
            format!("(() => {{ window.location.href = {target}; return 'assigned'; }})()");
        let location_navigation = integration_call(
            &client,
            "browser::evaluate",
            json!({
                "session_id": session_id,
                "expression": location_expression,
                "timeout_ms": 8_000
            }),
            20_000,
        )
        .await;
        let after_location_navigation = host_network_filter_refusals(&client).await;
        let location_event = network_entry_for(&mut network_events, &target_url).await;
        eprintln!(
            "{interface} page location.href: result={location_navigation:?}, refusals={before_location_navigation}->{after_location_navigation}, listener_hits={}, network_event={location_event:?}",
            listener.hits()
        );

        assert_eq!(
            listener.hits(),
            0,
            "page navigation connected directly to fe80::1%{interface}"
        );
        if accepted {
            assert!(
                after_location_navigation > before_location_navigation,
                "Chromium parsed {target_url} but page navigation did not reach the filter"
            );
            assert!(
                location_event.is_some(),
                "Chromium parsed {target_url} but emitted no filtered network event"
            );
        } else {
            assert_eq!(
                after_location_navigation, before_location_navigation,
                "Chromium rejected {target_url} in its parser but the filter saw it"
            );
            assert!(
                location_event.is_none(),
                "Chromium rejected {target_url} in its parser but emitted a network event"
            );
        }

        let restored = integration_call(
            &client,
            "browser::navigate",
            json!({ "session_id": session_id, "url": page_url, "timeout_ms": 8_000 }),
            20_000,
        )
        .await;
        if !restored.as_ref().is_ok_and(|result| result["ok"] == true) {
            eprintln!("could not restore the parser page after location.href: {restored:?}");
            break;
        }
    }

    assert!(
        !proof_required || bound_listeners > 0,
        "no zoned IPv6 listener reached the browser"
    );

    let _ = integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    client.shutdown_async().await;
    proof_marker("zoned-link-local-ipv6-listener-received-no-connection");
}

#[tokio::test]
async fn chromium_webtransport_never_sends_udp_outside_the_proxy() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    let Some(host_address) = non_loopback_ipv4() else {
        eprintln!("skipping: no non-loopback IPv4 interface address is available");
        return;
    };
    print_chromium_under_test();

    let loopback = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind loopback UDP probe");
    let host = tokio::net::UdpSocket::bind((host_address, 0))
        .await
        .expect("bind host-interface UDP probe");
    let loopback_url = format!(
        "https://127.0.0.1:{}/",
        loopback.local_addr().unwrap().port()
    );
    let host_url = format!(
        "https://{host_address}:{}/",
        host.local_addr().unwrap().port()
    );
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    let lan_address = std::env::var("BROWSER_TEST_LAN_ADDRESS")
        .ok()
        .map(|address| address.parse::<Ipv4Addr>().expect("LAN UDP probe address"));
    assert!(
        !proof_required || lan_address.is_some(),
        "the required LAN UDP listener address was not configured"
    );
    let lan = if let Some(address) = lan_address {
        Some(
            tokio::net::UdpSocket::bind((address, 0))
                .await
                .expect("bind LAN UDP probe"),
        )
    } else {
        None
    };
    let link_local_v4 = IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1));
    assert!(
        !proof_required || interface_has_address("lo", link_local_v4),
        "the required link-local IPv4 UDP listener address was not configured"
    );
    let link_local_v4_listener = if interface_has_address("lo", link_local_v4) {
        Some(
            tokio::net::UdpSocket::bind(SocketAddr::new(link_local_v4, 0))
                .await
                .expect("bind link-local IPv4 UDP probe"),
        )
    } else {
        None
    };
    let mut probes = vec![(loopback_url.clone(), &loopback), (host_url.clone(), &host)];
    if let (Some(address), Some(listener)) = (lan_address, lan.as_ref()) {
        probes.push((
            format!(
                "https://{address}:{}/",
                listener.local_addr().unwrap().port()
            ),
            listener,
        ));
    }
    if let Some(listener) = link_local_v4_listener.as_ref() {
        probes.push((
            format!(
                "https://169.254.1.1:{}/",
                listener.local_addr().unwrap().port()
            ),
            listener,
        ));
    }
    let page = serve_html_until_dropped("<!doctype html><title>WebTransport probe</title>").await;
    let page_url = page.url.clone();
    let page_address = url::Url::parse(&page_url).unwrap();
    let page_authority = format!(
        "{}:{}",
        page_address.host_str().unwrap(),
        page_address.port_or_known_default().unwrap()
    );
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let started = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("open the worker tab for WebTransport probes");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();

    for (url, listener) in &probes {
        let expression = format!(
            r#"(async () => {{
              if (!isSecureContext) return 'not-secure';
              if (typeof WebTransport !== 'function') return 'unsupported';
              let transport;
              try {{ transport = new WebTransport({}); }}
              catch (_) {{ return 'constructor-error'; }}
              return await Promise.race([
                transport.closed.then(() => 'closed', () => 'rejected'),
                new Promise((resolve) => setTimeout(() => {{ transport.close(); resolve('timeout'); }}, 10000)),
              ]);
            }})()"#,
            serde_json::to_string(url).unwrap()
        );
        let result = integration_call(
            &client,
            "browser::evaluate",
            json!({ "session_id": session_id, "expression": expression, "timeout_ms": 15_000 }),
            25_000,
        )
        .await
        .expect("start WebTransport from the worker tab");
        assert_eq!(result["ok"], true, "{url}: {result}");
        assert_eq!(result["value"], "rejected", "{url}: {result}");

        let mut datagram = [0; 1500];
        let received = timeout(
            Duration::from_millis(500),
            listener.recv_from(&mut datagram),
        )
        .await;
        assert!(
            received.is_err(),
            "{url} delivered UDP to this host: {received:?}"
        );
    }

    let _ = integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await;
    client.shutdown_async().await;
    proof_marker("webtransport-quic-sends-zero-datagrams");
}

#[tokio::test]
async fn chromium_webrtc_stun_sends_zero_datagrams_outside_the_proxy() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    let Some(host_address) = non_loopback_ipv4() else {
        eprintln!("skipping: no non-loopback IPv4 interface address is available");
        return;
    };
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    let lan_address = std::env::var("BROWSER_TEST_LAN_ADDRESS")
        .ok()
        .map(|address| address.parse::<Ipv4Addr>().expect("LAN UDP probe address"));
    assert!(
        !proof_required || lan_address.is_some(),
        "the required LAN UDP listener address was not configured"
    );

    let mut listeners = vec![
        (
            "loopback",
            tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("bind loopback STUN probe"),
        ),
        (
            "host",
            tokio::net::UdpSocket::bind((host_address, 0))
                .await
                .expect("bind host-interface STUN probe"),
        ),
    ];
    if let Some(address) = lan_address {
        listeners.push((
            "LAN",
            tokio::net::UdpSocket::bind((address, 0))
                .await
                .expect("bind LAN STUN probe"),
        ));
    }
    let link_local_v4 = IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1));
    assert!(
        !proof_required || interface_has_address("lo", link_local_v4),
        "the required link-local IPv4 UDP listener address was not configured"
    );
    if interface_has_address("lo", link_local_v4) {
        listeners.push((
            "link-local IPv4",
            tokio::net::UdpSocket::bind(SocketAddr::new(link_local_v4, 0))
                .await
                .expect("bind link-local IPv4 STUN probe"),
        ));
    }
    let ice_servers = listeners
        .iter()
        .map(|(_, listener)| {
            let address = listener.local_addr().expect("STUN probe address");
            json!({ "urls": format!("stun:{address}") })
        })
        .collect::<Vec<_>>();

    let page = serve_html_until_dropped("<!doctype html><title>WebRTC probe</title>").await;
    let page_url = page.url.clone();
    let page_address = url::Url::parse(&page_url).unwrap();
    let page_authority = format!(
        "{}:{}",
        page_address.host_str().unwrap(),
        page_address.port_or_known_default().unwrap()
    );
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let started = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page_url }),
        60_000,
    )
    .await
    .expect("open the worker tab for WebRTC probes");
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let expression = format!(
        r#"(async () => {{
          if (!isSecureContext || typeof RTCPeerConnection !== 'function') return {{ unsupported: true }};
          const peer = new RTCPeerConnection({{ iceServers: {ice_servers} }});
          peer.createDataChannel('network-proof');
          await peer.setLocalDescription(await peer.createOffer());
          // Isolated ICE can stay in gathering until the deadline. Require
          // gathering to start, then check candidates and the UDP listeners.
          await new Promise(resolve => {{
            const finish = () => {{
              if (peer.iceGatheringState === 'complete') {{
                clearTimeout(deadline);
                resolve();
              }}
            }};
            const deadline = setTimeout(resolve, 12000);
            peer.addEventListener('icegatheringstatechange', finish);
            finish();
          }});
          const state = peer.iceGatheringState;
          const sdp = peer.localDescription?.sdp || '';
          const serverReflexive = (sdp.match(/ typ srflx /g) || []).length;
          peer.close();
          return {{ state, serverReflexive }};
        }})()"#,
        ice_servers = serde_json::to_string(&ice_servers).unwrap(),
    );
    let gathered = integration_call(
        &client,
        "browser::evaluate",
        json!({ "session_id": session_id, "expression": expression, "timeout_ms": 18_000 }),
        28_000,
    )
    .await
    .expect("gather WebRTC candidates");
    assert_eq!(gathered["ok"], true, "{gathered}");
    assert_eq!(
        gathered["value"]["unsupported"],
        serde_json::Value::Null,
        "{gathered}"
    );
    eprintln!("ICE observation: {}", gathered["value"]);
    assert!(
        matches!(
            gathered["value"]["state"].as_str(),
            Some("complete" | "gathering")
        ),
        "{gathered}"
    );
    assert_eq!(gathered["value"]["serverReflexive"], 0, "{gathered}");

    use futures::StreamExt;
    let mut receives = futures::stream::FuturesUnordered::new();
    for (name, listener) in &listeners {
        receives.push(async move {
            let mut datagram = [0; 1500];
            (*name, listener.recv_from(&mut datagram).await)
        });
    }
    match timeout(Duration::from_secs(1), receives.next()).await {
        Err(_) => {}
        Ok(Some((name, Ok((source, _))))) => {
            panic!("WebRTC sent a UDP datagram to {name} from {source}");
        }
        Ok(Some((name, Err(error)))) => panic!("read the {name} STUN listener: {error}"),
        Ok(None) => panic!("no STUN listeners were active"),
    }

    integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
        15_000,
    )
    .await
    .expect("stop the WebRTC probe tab");
    client.shutdown_async().await;
    proof_marker("webrtc-stun-sends-zero-datagrams");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn chromium_forward_lifecycle_cleans_up_after_dispose_crash_and_worker_exit() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    if !private_home::in_child() {
        return;
    }
    print_chromium_under_test();

    let page = serve_html_until_dropped("<!doctype html><title>forward lifecycle</title>").await;
    let page_address = url::Url::parse(&page.url).unwrap();
    let page_authority = format!(
        "{}:{}",
        page_address.host_str().unwrap(),
        page_address.port_or_known_default().unwrap()
    );
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&page_authority).unwrap()
    );
    let Some(mut h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let worker_pid = h.worker.id();

    // A directory where the launcher's receipt file belongs prevents
    // creating the gate. Refuse before exec, retain the reason for both
    // diagnostics, then prove that a good launch clears it.
    let receipt = h.data_dir.join("data/browser/gate-dir");
    std::fs::create_dir_all(&receipt).expect("obstruct the test worker's namespace gate");
    let error = integration_call(&client, "browser::sessions::start", json!({}), 60_000)
        .await
        .expect_err("no Chromium without the namespace gate");
    assert!(format!("{error:?}").contains("namespace gate"), "{error:?}");
    assert!(descendant_process_ids(worker_pid).is_empty());
    let refused = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read failed launch diagnostics");
    let status = integration_call(&client, "browser::chromium::status", json!({}), 10_000)
        .await
        .expect("read failed launch status");
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["browser_running"], false, "{refused}");
    assert_eq!(refused["host_network_filter_running"], false, "{refused}");
    assert_eq!(refused["network_confinement"]["active"], false, "{refused}");
    assert_eq!(
        status["network_confinement"],
        refused["network_confinement"]
    );
    assert!(
        status["network_confinement"]["reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("namespace gate")),
        "{status}"
    );
    std::fs::remove_dir(receipt).expect("remove the test obstruction");
    eprintln!("namespace gate failure: launch refused, no descendants, diagnostics agree");

    // Diagnostics while a launch waits on its gate: doctor must never take the launch's one
    // report, so the launch succeeds however many doctor calls overlap it. A doctor call counts
    // only when the launch's gate receipt was there when it was sent and still there when it
    // answered, before the launch answered: the receipt exists exactly while the gate does.
    let gate_receipt = h.data_dir.join("data/browser/gate-dir");
    let start = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url.clone() }),
        60_000,
    );
    tokio::pin!(start);
    let mut doctors_during_launch = 0usize;
    let mut launching_reported = false;
    let disposed = loop {
        if !gate_receipt.exists() {
            tokio::select! {
                biased;
                started = &mut start => break started,
                () = tokio::task::yield_now() => continue,
            }
        }
        tokio::select! {
            biased;
            started = &mut start => break started,
            doctor = integration_call(&client, "browser::doctor", json!({}), 10_000) => {
                let doctor = doctor.expect("doctor during a launch");
                if gate_receipt.exists() {
                    doctors_during_launch += 1;
                    launching_reported |= doctor["network_confinement"]["reason"]
                        == "a Chromium launch is in progress";
                }
            }
        }
    }
    .expect("start a browser for dispose cleanup while doctor runs");
    eprintln!("doctor calls completed while the launch held its gate: {doctors_during_launch}");
    assert!(
        doctors_during_launch >= 1,
        "no doctor call completed while the launch held its gate"
    );
    assert!(
        launching_reported,
        "doctor during the launch did not report the launch in progress"
    );
    proof_marker("doctor-during-launch-keeps-the-gate");
    let disposed_id = disposed["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read the running browser namespace");
    assert_eq!(doctor["ok"], true, "{doctor}");
    let pid = assert_real_chromium_confinement(worker_pid, &doctor);
    let status = integration_call(&client, "browser::chromium::status", json!({}), 10_000)
        .await
        .expect("read Chromium sandbox and namespace status");
    assert_eq!(status["network_confinement"], doctor["network_confinement"]);
    assert_eq!(
        status["sandboxed"],
        !process_arguments(pid)
            .iter()
            .any(|arg| arg == "--no-sandbox"),
        "sandbox status must agree with Chromium independently of confinement"
    );
    let disposed_pids = descendant_process_ids(worker_pid);
    assert!(
        !disposed_pids.is_empty(),
        "no namespace launcher processes were found"
    );
    integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": disposed_id }),
        15_000,
    )
    .await
    .expect("dispose the browser session");
    wait_for_processes_to_exit(&disposed_pids).await;
    let after_dispose = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("check namespace cleanup after dispose");
    assert_eq!(after_dispose["browser_running"], false, "{after_dispose}");
    assert_eq!(
        after_dispose["network_confinement"]["active"], false,
        "{after_dispose}"
    );

    let crashed = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url.clone() }),
        60_000,
    )
    .await
    .expect("start a browser for crash cleanup");
    let crashed_id = crashed["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read the browser before stopping it");
    let chromium_pid = assert_real_chromium_confinement(worker_pid, &doctor);
    let crashed_pids = descendant_process_ids(worker_pid);
    // SAFETY: this is the Chromium child launched by this test's worker.
    let killed = unsafe { libc::kill(chromium_pid as i32, libc::SIGKILL) };
    assert_eq!(killed, 0, "stop the Chromium process");
    wait_for_processes_to_exit(&crashed_pids).await;
    let after_crash = timeout(Duration::from_secs(15), async {
        loop {
            let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
                .await
                .expect("read browser diagnostics after a crash");
            if doctor["browser_running"] == false {
                break doctor;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("doctor did not observe the crashed browser");
    assert_eq!(
        after_crash["network_confinement"]["active"], false,
        "{after_crash}"
    );
    let _ = integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": crashed_id }),
        15_000,
    )
    .await;

    let terminated = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url.clone() }),
        60_000,
    )
    .await
    .expect("start a browser for SIGTERM cleanup");
    let _ = terminated["session_id"].as_str().expect("session id");
    let terminated_pids = descendant_process_ids(worker_pid);
    assert!(
        !terminated_pids.is_empty(),
        "no namespace launcher processes were found"
    );
    // SAFETY: this is the browser worker process launched by this test.
    assert_eq!(unsafe { libc::kill(worker_pid as i32, libc::SIGTERM) }, 0);
    let status = wait_for_child_exit(&mut h.worker).await;
    assert!(status.success(), "SIGTERM exit status: {status}");
    wait_for_processes_to_exit(&terminated_pids).await;

    let Some(mut hard_stopped) = boot_seeded(&seed).await else {
        panic!("the browser integration harness could not restart after SIGTERM");
    };
    let hard_client = register_worker(&hard_stopped.engine_ws, InitOptions::default());
    let opened = integration_call(
        &hard_client,
        "browser::sessions::start",
        json!({ "url": page.url }),
        60_000,
    )
    .await
    .expect("start a browser for worker-death cleanup");
    let _ = opened["session_id"].as_str().expect("session id");
    let hard_stopped_pids = descendant_process_ids(hard_stopped.worker.id());
    assert!(
        !hard_stopped_pids.is_empty(),
        "no namespace launcher processes were found"
    );
    // SAFETY: this is the browser worker process launched by this test.
    assert_eq!(
        unsafe { libc::kill(hard_stopped.worker.id() as i32, libc::SIGKILL) },
        0
    );
    let status = wait_for_child_exit(&mut hard_stopped.worker).await;
    assert!(
        !status.success(),
        "SIGKILL unexpectedly exited successfully"
    );
    wait_for_processes_to_exit(&hard_stopped_pids).await;
    proof_marker("forward-lifecycle-dispose-crash-sigterm-and-worker-death");
    client.shutdown_async().await;
    hard_client.shutdown_async().await;
}

#[tokio::test]
async fn listed_hub_paths_load_and_unlisted_paths_are_refused() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }
    print_chromium_under_test();

    let hub_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind IPv4 hub stand-in");
    let hub_port = hub_listener.local_addr().unwrap().port();
    let hub_v6_listener = tokio::net::TcpListener::bind((Ipv6Addr::LOCALHOST, hub_port))
        .await
        .ok();
    let hub_origin = format!("http://127.0.0.1:{hub_port}");
    let localhost_origin = format!("http://localhost:{hub_port}");
    let path_marker = "callback-private-segment";
    let code_marker = "oauth-code-redaction-marker";
    let callback_url =
        format!("{hub_origin}/connect/{path_marker}?code={code_marker}#callback-fragment-marker");
    let page_script = r#"
      window.childLoaded = new Promise((resolve) => {
        const child = document.createElement('iframe');
        child.onload = () => resolve(true);
        child.src = 'http://localhost:__PORT__/connect/child';
        document.body.append(child);
      });
      window.probes = (async () => {
        const path = '/mcp/request-private-segment';
        const fetchProbe = fetch(path)
          .then((response) => response.status >= 400 ? 'blocked' : 'loaded', () => 'blocked');
        const imageProbe = new Promise((resolve) => {
          const image = new Image();
          image.onload = () => resolve('loaded');
          image.onerror = () => resolve('blocked');
          image.src = path + '/image';
        });
        const socketProbe = new Promise((resolve) => {
          const socket = new WebSocket(location.origin.replace(/^http/, 'ws') + path + '/socket');
          socket.onopen = () => { socket.close(); resolve('opened'); };
          socket.onerror = () => resolve('blocked');
          socket.onclose = () => resolve('closed');
        });
        const formProbe = (async () => {
          const frame = document.createElement('iframe');
          frame.name = 'blocked-form';
          await new Promise((resolve) => {
            frame.onload = resolve;
            document.body.append(frame);
          });
          return new Promise((resolve) => {
            frame.onload = () => resolve('settled');
            const form = document.createElement('form');
            form.method = 'POST';
            form.target = frame.name;
            form.action = path + '/form';
            const input = document.createElement('input');
            input.name = 'probe';
            input.value = 'host-exception-form';
            form.append(input);
            document.body.append(form);
            form.submit();
          });
        })();
        return Promise.all([fetchProbe, imageProbe, socketProbe, formProbe]);
      })();
    "#;
    let page_script = page_script.replace("__PORT__", &hub_port.to_string());
    let sign_in_html = format!(
        "<!doctype html><title>{callback_url}</title><body><script>{page_script}</script></body>"
    );
    let hub_hits = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut hub_servers = vec![spawn_host_exception_hub(
        hub_listener,
        hub_hits.clone(),
        sign_in_html.clone(),
    )];
    if let Some(listener) = hub_v6_listener {
        hub_servers.push(spawn_host_exception_hub(
            listener,
            hub_hits.clone(),
            sign_in_html,
        ));
    }

    let sibling_url = serve_html("<!doctype html><title>shared profile tab</title>");
    let sibling_parsed = url::Url::parse(&sibling_url).unwrap();
    let sibling_authority = format!(
        "{}:{}",
        sibling_parsed.host_str().unwrap(),
        sibling_parsed.port_or_known_default().unwrap()
    );
    let connect_prefix = format!("{hub_origin}/connect/");
    let localhost_prefix = format!("{localhost_origin}/connect/");
    let seed = format!(
        "browser:\n  host_exceptions:\n    connect:\n      - {}\n      - {}\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&connect_prefix).unwrap(),
        serde_json::to_string(&localhost_prefix).unwrap(),
        serde_json::to_string(&sibling_authority).unwrap()
    );
    let Some(h) = boot_seeded_with_worker_log(&seed, "hub-exception-worker.log").await else {
        for server in hub_servers {
            server.abort();
        }
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };

    let client = register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(WorkerMetadata {
                name: "browser-test".to_string(),
                ..WorkerMetadata::default()
            }),
            identity: WorkerIdentityMode::Explicit,
            ..InitOptions::default()
        },
    );
    client
        .wait_until_registered(Duration::from_secs(30))
        .await
        .expect("browser-test worker did not register");

    let connector = register_worker(
        &h.engine_ws,
        InitOptions {
            metadata: Some(WorkerMetadata {
                name: "connect".to_string(),
                ..WorkerMetadata::default()
            }),
            identity: WorkerIdentityMode::Explicit,
            ..InitOptions::default()
        },
    );
    let forwarding_client = connector.clone();
    connector.register_function(
        "connect::browser-call",
        RegisterFunction::new_async(move |request: serde_json::Value| {
            let forwarding_client = forwarding_client.clone();
            async move {
                let function_id = request["function_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let mut payload = request["payload"].clone();
                if payload["synthesize_callback"] == true {
                    let origin = payload["hub_origin"].as_str().unwrap_or_default();
                    let callback = format!(
                        "{origin}/connect/{path_marker}?code={code_marker}#callback-fragment-marker",
                        path_marker = "callback-private-segment",
                        code_marker = "oauth-code-redaction-marker"
                    );
                    let object = payload
                        .as_object_mut()
                        .expect("test connector payload is an object");
                    object.remove("synthesize_callback");
                    object.remove("hub_origin");
                    object.insert("url".to_string(), json!(callback));
                }
                let result = forwarding_client
                    .call(CallRequest {
                        function_id,
                        payload,
                        action: None,
                        timeout_ms: Some(50_000),
                    })
                    .await;
                Ok::<_, iii_sdk::errors::Error>(match result {
                    Ok(output) => json!({ "ok": true, "output": output }),
                    Err(error) => json!({ "ok": false, "error": error.to_string() }),
                })
            }
        }),
    );
    connector
        .wait_until_registered(Duration::from_secs(30))
        .await
        .expect("connect stand-in did not register");

    client.register_function(
        "iii::browser-test::connect-ready",
        RegisterFunction::new_async(|_: serde_json::Value| async {
            Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
        }),
    );
    let connect_ready = client.observe(
        Source::function("connect::browser-call"),
        "iii::browser-test::connect-ready",
    );
    await_active(&connect_ready).await;

    let (event_tx, mut event_rx) =
        tokio::sync::mpsc::unbounded_channel::<(String, serde_json::Value)>();
    let mut event_observers = Vec::new();
    for function_id in [
        "browser::on-session-started",
        "browser::on-navigated",
        "browser::on-session-updated",
        "browser::on-network-event",
    ] {
        let event_name = function_id.to_string();
        let target_id = format!(
            "iii::browser-test::{}",
            function_id.strip_prefix("browser::").unwrap_or(function_id)
        );
        let sender = event_tx.clone();
        let captured_name = event_name.clone();
        client.register_function(
            target_id.clone(),
            RegisterFunction::new_async(move |event: serde_json::Value| {
                let sender = sender.clone();
                let event_name = captured_name.clone();
                async move {
                    let _ = sender.send((event_name, event["output"].clone()));
                    Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
                }
            }),
        );
        let observer = client.observe(
            Source::function(function_id).capture([Capture::Output]),
            target_id,
        );
        await_active(&observer).await;
        event_observers.push(observer);
    }

    let unlisted = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "allow": [connect_prefix] }),
        20_000,
    )
    .await;
    let unlisted_error = match unlisted {
        Ok(value) => value.to_string(),
        Err(error) => error.to_string(),
    };
    assert!(
        unlisted_error.contains(
            "per-tab host exceptions require the invocation caller to be listed in `host_exceptions`"
        ),
        "{unlisted_error}"
    );

    let mismatched = browser_as_connect(
        &client,
        "browser::sessions::start",
        json!({ "allow": [format!("{hub_origin}/mcp/")] }),
    )
    .await;
    assert_eq!(mismatched["ok"], false, "{mismatched}");
    assert!(
        mismatched["error"]
            .as_str()
            .unwrap_or_default()
            .contains("allow entry is not listed for the invocation caller in `host_exceptions`"),
        "{mismatched}"
    );

    let sibling = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": sibling_url }),
        60_000,
    )
    .await
    .expect("shared-profile sibling tab did not load");
    assert!(sibling["error"].is_null(), "{sibling}");
    let sibling_id = sibling["session_id"].as_str().expect("sibling id");

    let started = browser_as_connect(
        &client,
        "browser::sessions::start",
        json!({
            "hub_origin": hub_origin,
            "synthesize_callback": true,
            "allow": [connect_prefix, localhost_prefix]
        }),
    )
    .await;
    assert_eq!(started["ok"], true, "{started}");
    let started = started["output"].clone();
    assert!(started["error"].is_null(), "{started}");
    let session_id = started["session_id"].as_str().expect("session id");
    let hub_origin_only = hub_origin.clone();
    assert_eq!(started["url"], hub_origin_only, "{started}");

    let recording_stop = integration_call(
        &client,
        "browser::recording::stop",
        json!({ "session_id": session_id }),
        20_000,
    )
    .await;
    let recording_stop_error = format!(
        "{:?}",
        recording_stop.expect_err("another worker must not stop a host-exception tab")
    );
    assert!(
        recording_stop_error
            .contains("this host-exception tab may only be used by its starting worker"),
        "{recording_stop_error}"
    );

    let list = integration_call(&client, "browser::sessions::list", json!({}), 20_000)
        .await
        .expect("list sessions");
    let exception_row = list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["session_id"] == session_id)
        .expect("exception session row");
    assert_eq!(exception_row["host_exception"], true, "{exception_row}");
    assert_eq!(
        exception_row["host_exception_starter"], "connect",
        "{exception_row}"
    );
    assert_eq!(exception_row["url"], hub_origin_only, "{exception_row}");
    assert_eq!(exception_row["title"], hub_origin_only, "{exception_row}");
    assert!(!list.to_string().contains(path_marker), "{list}");
    assert!(!list.to_string().contains(code_marker), "{list}");

    let elements = browser_as_connect(
        &client,
        "browser::elements",
        json!({ "session_id": session_id }),
    )
    .await;
    assert_eq!(elements["ok"], true, "{elements}");
    assert_eq!(elements["output"]["url"], hub_origin_only, "{elements}");
    assert_eq!(elements["output"]["title"], hub_origin_only, "{elements}");
    assert!(!elements.to_string().contains(path_marker), "{elements}");
    assert!(!elements.to_string().contains(code_marker), "{elements}");

    let snapshot = browser_as_connect(
        &client,
        "browser::snapshot",
        json!({ "session_id": session_id }),
    )
    .await;
    assert_eq!(snapshot["ok"], true, "{snapshot}");
    assert_eq!(snapshot["output"]["url"], hub_origin_only, "{snapshot}");
    assert_eq!(snapshot["output"]["title"], hub_origin_only, "{snapshot}");
    assert!(!snapshot.to_string().contains(path_marker), "{snapshot}");
    assert!(!snapshot.to_string().contains(code_marker), "{snapshot}");

    let dom = browser_as_connect(
        &client,
        "browser::dom::read",
        json!({ "session_id": session_id, "depth": 10 }),
    )
    .await;
    assert_eq!(dom["ok"], true, "{dom}");
    assert!(!dom.to_string().contains(path_marker), "{dom}");
    assert!(!dom.to_string().contains(code_marker), "{dom}");

    let evaluated = browser_as_connect(
        &client,
        "browser::evaluate",
        json!({
            "session_id": session_id,
            "expression": "({ url: location.href, title: document.title })"
        }),
    )
    .await;
    assert_eq!(evaluated["ok"], true, "{evaluated}");
    assert_eq!(evaluated["output"]["value"]["url"], hub_origin_only);
    assert_eq!(evaluated["output"]["value"]["title"], hub_origin_only);
    assert!(!evaluated.to_string().contains(path_marker), "{evaluated}");
    assert!(!evaluated.to_string().contains(code_marker), "{evaluated}");

    let executed = browser_as_connect(
        &client,
        "browser::execute",
        json!({
            "session_id": session_id,
            "code": "log(location.href); state.callback = location.href; return { url: location.href, title: document.title };"
        }),
    )
    .await;
    assert_eq!(executed["ok"], true, "{executed}");
    assert_eq!(executed["output"]["result"]["url"], hub_origin_only);
    assert_eq!(executed["output"]["result"]["title"], hub_origin_only);
    assert_eq!(executed["output"]["logs"][0], hub_origin_only);
    assert_eq!(executed["output"]["state"]["callback"], hub_origin_only);
    assert!(!executed.to_string().contains(path_marker), "{executed}");
    assert!(!executed.to_string().contains(code_marker), "{executed}");

    let run = browser_as_connect(
        &client,
        "browser::run",
        json!({
            "session_id": session_id,
            "goal": "Read the current page",
            "max_steps": 1,
            "timeout_ms": 5_000
        }),
    )
    .await;
    assert_eq!(run["ok"], true, "{run}");
    assert_eq!(run["output"]["page"]["url"], hub_origin_only);
    assert_eq!(run["output"]["page"]["title"], hub_origin_only);
    assert!(!run.to_string().contains(path_marker), "{run}");
    assert!(!run.to_string().contains(code_marker), "{run}");

    let tabs = integration_call(
        &client,
        "browser::tabs::list",
        json!({ "cdp_url": "ws://127.0.0.1:1" }),
        20_000,
    )
    .await;
    let tabs_error = match tabs {
        Ok(value) => value.to_string(),
        Err(error) => error.to_string(),
    };
    assert!(tabs_error.contains("unavailable while a host-exception tab is open"));
    assert!(!tabs_error.contains(path_marker));
    assert!(!tabs_error.contains(code_marker));

    let probes = browser_as_connect(
        &client,
        "browser::evaluate",
        json!({
            "session_id": session_id,
            "expression": "(async()=>[await window.childLoaded,await window.probes])()",
            "timeout_ms": 30_000
        }),
    )
    .await;
    assert_eq!(probes["ok"], true, "{probes}");
    assert_eq!(probes["output"]["ok"], true, "{probes}");
    assert_eq!(probes["output"]["value"][0], true, "{probes}");
    assert_eq!(
        probes["output"]["value"][1].as_array().map(Vec::len),
        Some(4),
        "{probes}"
    );
    let probe_results = probes["output"]["value"][1]
        .as_array()
        .expect("probe results");
    assert_eq!(probe_results[0], "blocked", "{probe_results:?}");
    assert_eq!(probe_results[1], "blocked", "{probe_results:?}");
    assert_ne!(probe_results[2], "opened", "{probe_results:?}");
    assert_eq!(probe_results[3], "settled", "{probe_results:?}");

    for (function_id, payload) in [
        ("browser::snapshot", json!({ "session_id": session_id })),
        ("browser::elements", json!({ "session_id": session_id })),
        ("browser::screenshot", json!({ "session_id": session_id })),
        (
            "browser::act",
            json!({ "session_id": session_id, "action": "click", "ref": "e1" }),
        ),
        (
            "browser::navigate",
            json!({
                "session_id": session_id,
                "url": format!("{hub_origin}/connect/owner-check")
            }),
        ),
        (
            "browser::evaluate",
            json!({ "session_id": session_id, "expression": "true" }),
        ),
        (
            "browser::sessions::stop",
            json!({ "session_id": session_id }),
        ),
    ] {
        let refused = integration_call(&client, function_id, payload, 20_000).await;
        let error = match refused {
            Ok(value) => value.to_string(),
            Err(error) => error.to_string(),
        };
        assert!(
            error.contains("this host-exception tab may only be used by its starting worker"),
            "{function_id}: {error}"
        );
    }

    let history = browser_as_connect(
        &client,
        "browser::history::list",
        json!({ "session_id": session_id }),
    )
    .await;
    assert_eq!(history["ok"], true, "{history}");
    assert_eq!(
        history["output"]["visits"][0]["url"], hub_origin_only,
        "{history}"
    );
    assert!(!history.to_string().contains(path_marker), "{history}");
    assert!(!history.to_string().contains(code_marker), "{history}");

    let blocked_navigation = browser_as_connect(
        &client,
        "browser::navigate",
        json!({
            "session_id": session_id,
            "url": format!("{hub_origin}/mcp/navigation-private-segment")
        }),
    )
    .await;
    assert_eq!(blocked_navigation["ok"], true, "{blocked_navigation}");
    assert_eq!(
        blocked_navigation["output"]["url"], hub_origin_only,
        "{blocked_navigation}"
    );
    assert!(!blocked_navigation.to_string().contains(path_marker));
    assert!(!blocked_navigation.to_string().contains(code_marker));

    let unexcepted_tab = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": format!("{hub_origin}/connect/no-allow") }),
        60_000,
    )
    .await
    .expect("ordinary tab request failed before reaching Chromium");

    let recorded = hub_hits
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    assert!(
        recorded
            .iter()
            .any(|request| request.starts_with("GET /connect/")),
        "the worker did not fetch the listed hub path: {recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .any(|request| request == "GET /connect/child"),
        "the allowed child-frame request was not fulfilled: {recorded:?}"
    );
    assert!(
        !recorded.iter().any(|request| request.contains("/mcp/")),
        "a forbidden hub path reached the stand-in: {recorded:?}"
    );
    assert!(
        !recorded
            .iter()
            .any(|request| request == "GET /connect/no-allow"),
        "a tab without allow reached the stand-in: {recorded:?}"
    );

    let required_events = [
        "browser::on-session-started",
        "browser::on-navigated",
        "browser::on-session-updated",
        "browser::on-network-event",
    ];
    let observed_events = timeout(Duration::from_secs(15), async {
        let mut outputs = Vec::new();
        let mut observed = std::collections::HashSet::new();
        while observed.len() < required_events.len() {
            let (function_id, output) = event_rx.recv().await.expect("event observer closed");
            if output["session_id"] == session_id {
                observed.insert(function_id.clone());
                outputs.push((function_id, output));
            }
        }
        outputs
    })
    .await
    .expect("not all host-exception events were observed");
    for (_, output) in &observed_events {
        let text = output.to_string();
        assert!(!text.contains(path_marker), "{text}");
        assert!(!text.contains(code_marker), "{text}");
    }

    let log_path = h.data_dir.join("hub-exception-worker.log");
    let logs = std::fs::read_to_string(log_path).expect("read captured worker logs");
    assert!(!logs.contains(path_marker), "{logs}");
    assert!(!logs.contains(code_marker), "{logs}");

    let stopped = browser_as_connect(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": session_id }),
    )
    .await;
    assert_eq!(stopped["ok"], true, "{stopped}");
    assert_eq!(stopped["output"]["ok"], true, "{stopped}");
    let after_stop = integration_call(&client, "browser::sessions::list", json!({}), 20_000)
        .await
        .expect("list remaining tabs");
    let sibling_row = after_stop["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["session_id"] == sibling_id)
        .expect("regular sibling tab remains open");
    assert_eq!(sibling_row["active"], true, "{sibling_row}");
    let cookie = integration_call(
        &client,
        "browser::evaluate",
        json!({ "session_id": sibling_id, "expression": "document.cookie" }),
        20_000,
    )
    .await
    .expect("read the shared profile cookie");
    assert!(
        cookie["value"]
            .as_str()
            .unwrap_or_default()
            .contains("shared=kept"),
        "{cookie}"
    );

    for row in [unexcepted_tab, sibling] {
        let _ = integration_call(
            &client,
            "browser::sessions::stop",
            json!({ "session_id": row["session_id"] }),
            20_000,
        )
        .await;
    }
    client.shutdown_async().await;
    connector.shutdown_async().await;
    drop(event_observers);
    drop(connect_ready);
    for server in hub_servers {
        server.abort();
    }
    proof_marker("connect-hub-exception-allows-listed-paths");
}

#[tokio::test]
async fn network_isolation_refuses_unconfined_browsers() {
    check_browser_isolation(true).await;
}

#[tokio::test]
async fn network_isolation_off_keeps_existing_browser_paths() {
    check_browser_isolation(false).await;
}

async fn check_browser_isolation(required: bool) {
    if which::which("iii").is_err() || !private_home::in_child() {
        return;
    }
    for engine in ["lightpanda", "obscura"] {
        // When off, reach the normal missing-executable error without starting a process.
        let executable = match (required, engine) {
            (true, "obscura") => "''", // Also cover the automatic install path.
            (true, _) => "/bin/false",
            (false, _) => "/missing/browser-engine",
        };
        let seed = format!(
            "browser:\n  engine: {engine}\n  executable: {executable}\n  block_host_networks: false\n  allow_attach: true\n  require_network_isolation: {required}\n"
        );
        let h = boot_with(Lane::Isolation, Some(seed))
            .await
            .expect("boot isolation fixture");
        let client = register_worker(&h.engine_ws, InitOptions::default());
        await_browser_config_observer(&client).await;
        let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
            .await
            .unwrap();
        let status = integration_call(&client, "browser::chromium::status", json!({}), 10_000)
            .await
            .unwrap();
        let reason = format!("isolation required: {engine} is refused");
        assert_eq!(doctor["engine"], engine);
        assert_eq!(doctor["attach_enabled"], !required);
        assert_eq!(doctor["network_confinement"], status["network_confinement"]);
        if required {
            assert_eq!(doctor["ok"], false);
            assert_eq!(status["found"], false);
            assert!(doctor.get("chromium_path").is_none());
            assert_eq!(status["network_confinement"]["reason"], reason);
            let issues = doctor["issues"].as_array().unwrap();
            assert!(issues.iter().any(|issue| issue["what"] == reason));
            assert!(
                issues.iter().any(|issue| issue["what"]
                    == "isolation required: external browser attach is refused")
            );
        } else {
            assert_eq!(status["network_confinement"]["reason"], "not running");
            assert!(!doctor.to_string().contains("isolation required"));
        }
        let start = integration_call(&client, "browser::sessions::start", json!({}), 10_000)
            .await
            .unwrap_err()
            .to_string();
        let expected = if required {
            &reason
        } else {
            "configured executable '/missing/browser-engine' does not exist"
        };
        assert!(start.contains(expected), "{start}");

        if engine == "lightpanda" {
            check_external_browser_paths(&client, required).await;
            // A cache hit exercises the installer without downloading or running Obscura.
            let cache = h
                .data_dir
                .join("cache/obscura")
                .join(browser::obscura::VERSION);
            std::fs::create_dir_all(&cache).unwrap();
            std::os::unix::fs::symlink(
                "/bin/false",
                cache.join(browser::functions::doctor::OBSCURA_BINARY),
            )
            .unwrap();
            let install =
                integration_call(&client, "browser::obscura::install", json!({}), 10_000).await;
            if required {
                let error = install.unwrap_err().to_string();
                assert!(
                    error.contains("isolation required: obscura is refused"),
                    "{error}"
                );
            } else {
                assert_eq!(install.unwrap()["status"], "already-installed");
            }
        }
        client.shutdown_async().await;
    }
}

async fn check_external_browser_paths(client: &iii_sdk::IIIClient, required: bool) {
    let remote = "ws://127.0.0.1:0";
    for id in ["browser::sessions::attach", "browser::tabs::list"] {
        let error = integration_call(client, id, json!({"cdp_url": remote}), 10_000)
            .await
            .unwrap_err()
            .to_string();
        let expected = if required {
            "isolation required: external browser attach is refused"
        } else {
            "failed to connect to 'ws://127.0.0.1:0'"
        };
        assert!(error.contains(expected), "{id}: {error}");
    }
    for (id, payload) in [
        (
            "browser::dynamic-fetch",
            json!({"url":"https://example.test/", "cdp_url":remote}),
        ),
        (
            "browser::session-open",
            json!({"type":"dynamic", "cdp_url":remote}),
        ),
    ] {
        let error = integration_call(client, id, payload, 10_000)
            .await
            .unwrap_err()
            .to_string();
        let expected = if required {
            "isolation required: Scrapling remote cdp_url is refused"
        } else {
            "require browser.scrapling.security_mode=compat"
        };
        assert!(error.contains(expected), "{id}: {error}");
    }
}

#[tokio::test]
async fn host_filter_refuses_lightpanda_and_external_browser_paths() {
    refuse_unsupported_engine("lightpanda", true).await;
}

#[tokio::test]
async fn host_filter_refuses_obscura() {
    refuse_unsupported_engine("obscura", false).await;
}

async fn refuse_unsupported_engine(engine: &str, check_external_paths: bool) {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!(
            "skipping: an iii executable, Chromium, and Linux namespace support are required"
        );
        return;
    }

    let seed = format!(
        "browser:\n  engine: {engine}\n  block_host_networks: true\n  allow_attach: true\n"
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    sleep(Duration::from_millis(500)).await;

    let start = timeout(
        Duration::from_secs(20),
        client.call(CallRequest {
            function_id: "browser::sessions::start".to_string(),
            payload: json!({ "url": "https://example.test/" }),
            action: None,
            timeout_ms: Some(20_000),
        }),
    )
    .await
    .expect("unsupported engine refusal timed out");
    let error = format!("{start:?}");
    assert!(error.contains("Chromium"), "{engine}: {error}");
    assert!(
        error.contains("block_host_networks: false"),
        "{engine}: {error}"
    );
    assert!(error.contains("route_resolver: null"), "{engine}: {error}");

    if check_external_paths {
        let attach = timeout(
            Duration::from_secs(20),
            client.call(CallRequest {
                function_id: "browser::sessions::attach".to_string(),
                payload: json!({ "cdp_url": "ws://127.0.0.1:1" }),
                action: None,
                timeout_ms: Some(20_000),
            }),
        )
        .await
        .expect("attach refusal timed out");
        let error = format!("{attach:?}");
        assert!(error.contains("block_host_networks: false"), "{error}");
        assert!(error.contains("route_resolver: null"), "{error}");

        let remote_cdp = timeout(
            Duration::from_secs(20),
            client.call(CallRequest {
                function_id: "browser::dynamic-fetch".to_string(),
                payload: json!({
                    "url": "https://example.test/",
                    "cdp_url": "ws://127.0.0.1:1"
                }),
                action: None,
                timeout_ms: Some(20_000),
            }),
        )
        .await
        .expect("raw cdp_url refusal timed out");
        let error = format!("{remote_cdp:?}");
        assert!(error.contains("block_host_networks: false"), "{error}");
        assert!(error.contains("route_resolver: null"), "{error}");
    }

    client.shutdown_async().await;
}

fn non_loopback_ipv4() -> Option<std::net::Ipv4Addr> {
    if_addrs::get_if_addrs()
        .ok()?
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            std::net::IpAddr::V4(address) => Some(address),
            std::net::IpAddr::V6(_) => None,
        })
        .find(|address| !address.is_loopback() && !address.is_unspecified())
}

fn interface_has_address(name: &str, address: IpAddr) -> bool {
    if_addrs::get_if_addrs().is_ok_and(|interfaces| {
        interfaces.into_iter().any(|interface| {
            if interface.name != name {
                return false;
            }
            let interface_address = match interface.addr {
                if_addrs::IfAddr::V4(address) => IpAddr::V4(address.ip),
                if_addrs::IfAddr::V6(address) => IpAddr::V6(address.ip),
            };
            interface_address == address
        })
    })
}

#[cfg(target_os = "linux")]
fn interface_has_ipv6_address(name: &str, address: Ipv6Addr) -> bool {
    let Ok(addresses) = std::fs::read_to_string("/proc/net/if_inet6") else {
        return false;
    };
    let address_hex = address
        .octets()
        .iter()
        .map(|octet| format!("{octet:02x}"))
        .collect::<String>();
    addresses.lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some(address_hex.as_str()) && fields.nth(4) == Some(name)
    })
}

#[cfg(not(target_os = "linux"))]
fn interface_has_ipv6_address(_name: &str, _address: Ipv6Addr) -> bool {
    false
}

fn interface_index(name: &str) -> Option<u32> {
    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: `name` is NUL-terminated and remains alive for the call.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    (index != 0).then_some(index)
}

/// A page whose `/` is answered only after `release` fires, so a test can look at the browser
/// that is loading it. Every other path is answered with an empty 404 at once.
fn serve_held_page(html: String) -> (String, std::sync::mpsc::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind held page");
    let address = listener.local_addr().expect("held page address");
    let (release, released) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        let mut released = Some(released);
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let response = if request.starts_with("GET / ") {
                if let Some(released) = released.take() {
                    let _ = released.recv_timeout(Duration::from_secs(60));
                }
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                    html.len()
                )
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            };
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (format!("http://{address}/"), release)
}

/// A listener on every address that counts connections and answers 403.
async fn counting_listener() -> (u16, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("0.0.0.0:0")
        .await
        .expect("bind counting listener");
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hit_count = hits.clone();
    let task = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            hit_count.fetch_add(1, Ordering::Relaxed);
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request).await;
            let _ = stream
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
        }
    });
    (port, hits, task)
}

#[cfg(target_os = "linux")]
fn network_namespace_inode(pid: u32) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(format!("/proc/{pid}/ns/net"))
        .unwrap_or_else(|error| panic!("read the network namespace of {pid}: {error}"))
        .ino()
}

/// Every Chromium browser process (not a subprocess) under the worker.
#[cfg(target_os = "linux")]
fn chromium_browser_processes(worker_pid: u32) -> Vec<u32> {
    let binary = chromium_binary().expect("Chromium executable");
    descendant_process_ids(worker_pid)
        .into_iter()
        .filter(|pid| {
            let args = process_arguments(*pid);
            args.first()
                .is_some_and(|program| std::path::Path::new(program) == binary)
                && !args.iter().any(|arg| arg.starts_with("--type="))
                && std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == binary)
        })
        .collect()
}

/// The kernel's view of one Chromium: another network namespace than the worker's, no route
/// but loopback, one listener (the filter's forwarded port), the DevTools pipe and no TCP
/// debugging port, a non-root uid without capabilities.
#[cfg(target_os = "linux")]
fn assert_process_confined(worker_pid: u32, pid: u32) {
    assert_ne!(
        network_namespace_inode(pid),
        network_namespace_inode(worker_pid),
        "Chromium shares the worker's network namespace"
    );
    let routes = std::fs::read_to_string(format!("/proc/{pid}/net/route"))
        .expect("read Chromium's IPv4 routes");
    for row in routes.lines().skip(1) {
        assert_eq!(
            row.split_ascii_whitespace().next(),
            Some("lo"),
            "Chromium has a route off loopback: {row}"
        );
    }
    let arguments = process_arguments(pid);
    assert!(
        arguments
            .iter()
            .any(|argument| argument == "--remote-debugging-pipe"),
        "{arguments:?}"
    );
    assert!(
        !arguments
            .iter()
            .any(|argument| argument.starts_with("--remote-debugging-port")),
        "{arguments:?}"
    );
    let proxy = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--proxy-server="))
        .expect("Chromium proxy argument");
    let proxy_port = url::Url::parse(proxy)
        .expect("Chromium proxy URL")
        .port()
        .expect("Chromium proxy port");
    assert_eq!(
        listening_tcp_ports(pid),
        std::collections::BTreeSet::from([proxy_port]),
        "Chromium TCP listeners"
    );
    let status =
        std::fs::read_to_string(format!("/proc/{pid}/status")).expect("read Chromium status");
    let uid = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|ids| ids.split_ascii_whitespace().nth(1))
        .and_then(|uid| uid.parse::<u32>().ok())
        .expect("Chromium effective uid");
    assert_ne!(uid, 0, "Chromium runs as root");
    for capability in ["CapEff:", "CapPrm:"] {
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(capability))
            .expect("Chromium capability status")
            .trim();
        assert_eq!(u64::from_str_radix(value, 16).unwrap(), 0, "{capability}");
    }
}

/// Finding: a file staged for `browser::upload` must be readable by the confined Chromium.
/// The namespace masks `/tmp`, so staging goes under the worker's data directory.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn upload_staging_is_visible_to_the_confined_chromium() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!("skipping: an iii executable and Chromium are required");
        return;
    }
    if !private_home::in_child() {
        return;
    }
    print_chromium_under_test();
    let page = serve_html_until_dropped(
        "<!doctype html><title>waiting</title><input id=f type=file>\
         <script>document.getElementById('f').addEventListener('change', async (event) => {\
         document.title = 'read:' + await event.target.files[0].text(); });</script>",
    )
    .await;
    let authority = format!("127.0.0.1:{}", page.port);
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n",
        serde_json::to_string(&authority).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    for incognito in [false, true] {
        let opened = integration_call(
            &client,
            "browser::sessions::start",
            json!({ "url": page.url.clone(), "incognito": incognito }),
            60_000,
        )
        .await
        .expect("open the upload page");
        let session_id = opened["session_id"]
            .as_str()
            .expect("session id")
            .to_string();
        use base64::Engine as _;
        let uploaded = integration_call(
            &client,
            "browser::upload",
            json!({
                "session_id": session_id,
                "selector": "#f",
                "files": [{
                    "name": "note.txt",
                    "data": base64::engine::general_purpose::STANDARD.encode("confined upload"),
                }],
            }),
            30_000,
        )
        .await
        .expect("upload a file");
        assert_eq!(uploaded["attached"], 1, "{uploaded}");
        let title = timeout(Duration::from_secs(20), async {
            loop {
                let evaluated = integration_call(
                    &client,
                    "browser::evaluate",
                    json!({ "session_id": session_id, "expression": "document.title" }),
                    10_000,
                )
                .await
                .expect("read the page title");
                if evaluated["value"] != "waiting" {
                    break evaluated["value"].clone();
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the page never read the uploaded file");
        assert_eq!(title, "read:confined upload", "incognito={incognito}");
        integration_call(
            &client,
            "browser::sessions::stop",
            json!({ "session_id": session_id }),
            15_000,
        )
        .await
        .expect("close the upload tab");
    }
    proof_marker("upload-staging-visible-to-chromium");
    client.shutdown_async().await;
}

/// Finding: an incognito download must land where the worker can see it, under its data
/// directory, not in the private `/tmp` of Chromium's namespace.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_incognito_download_lands_under_the_worker_data_directory() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!("skipping: an iii executable and Chromium are required");
        return;
    }
    if !private_home::in_child() {
        return;
    }
    let Some(h) = boot_with_fixture_access().await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let site = serve_page_and_attachment();
    let opened = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": site.clone(), "incognito": true }),
        60_000,
    )
    .await
    .expect("open an incognito tab");
    let id = opened["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let nav = integration_call(
        &client,
        "browser::navigate",
        json!({ "session_id": id, "url": format!("{site}report.csv"), "timeout_ms": 20_000 }),
        30_000,
    )
    .await
    .expect("navigate to the attachment");
    let guid = nav["download"]["guid"]
        .as_str()
        .expect("download guid")
        .to_string();
    let completed = timeout(Duration::from_secs(20), async {
        loop {
            let listed = integration_call(
                &client,
                "browser::downloads::list",
                json!({ "session_id": id }),
                10_000,
            )
            .await
            .expect("list downloads");
            if listed["downloads"].as_array().is_some_and(|all| {
                all.iter()
                    .any(|d| d["guid"] == guid.as_str() && d["state"] == "completed")
            }) {
                break listed;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the incognito download never completed");
    eprintln!("incognito download: {completed}");
    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read the data directory");
    let data_dir = PathBuf::from(doctor["data_dir"].as_str().expect("data directory"));
    let scratch = data_dir.join("tmp");
    let found = std::fs::read_dir(&scratch)
        .unwrap_or_else(|error| panic!("read {}: {error}", scratch.display()))
        .flatten()
        .map(|entry| entry.path().join(&guid))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no download {guid} under {}", scratch.display()));
    assert_eq!(std::fs::read_to_string(&found).unwrap(), "a,b\n1,2\n");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(found.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700, "{}", found.display());
    integration_call(
        &client,
        "browser::sessions::stop",
        json!({ "session_id": id }),
        15_000,
    )
    .await
    .expect("close the incognito tab");
    proof_marker("incognito-download-under-worker-data");
    client.shutdown_async().await;
}

/// Finding: a local Scrapling Chromium ran in the worker's own network namespace. It must run
/// in its own loopback-only namespace with the filter as its only way out.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn local_scrapling_chromium_is_confined_with_zero_outside_hits() {
    if which::which("iii").is_err() || !chromium_present() {
        eprintln!("skipping: an iii executable and Chromium are required");
        return;
    }
    if !private_home::in_child() {
        return;
    }
    let proof_required = std::env::var_os("BROWSER_TEST_REQUIRE_MARKERS").is_some();
    let lan_address = std::env::var("BROWSER_TEST_LAN_ADDRESS").ok();
    assert!(
        !proof_required || lan_address.is_some(),
        "the required LAN listener address was not configured"
    );
    print_chromium_under_test();
    let (decoy_port, decoy_hits, decoy_task) = counting_listener().await;
    let decoys = [
        lan_address.map(|address| format!("http://{address}:{decoy_port}")),
        Some(format!("http://10.4.5.6:{decoy_port}")),
    ];
    let probes = decoys
        .iter()
        .flatten()
        .map(|target| {
            format!(
                "<img src=\"{target}/img.png\"><script>fetch('{target}/fetch').catch(() => {{}})</script>"
            )
        })
        .collect::<String>();
    let (page_url, release) = serve_held_page(format!(
        "<!doctype html><title>scrapling confined</title><h1>scrapling-confined-marker</h1>{probes}"
    ));
    let authority = url::Url::parse(&page_url)
        .map(|url| format!("127.0.0.1:{}", url.port().unwrap()))
        .unwrap();
    let chromium = chromium_binary().expect("Chromium executable");
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n  scrapling:\n    allow_loopback: true\n    chromium_executable: {}\n",
        serde_json::to_string(&authority).unwrap(),
        serde_json::to_string(&chromium.to_string_lossy()).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        eprintln!("skipping: the browser integration harness could not start");
        return;
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let worker_pid = h.worker.id();

    let fetch = integration_call(
        &client,
        "browser::dynamic-fetch",
        json!({ "url": page_url, "timeout": 45_000, "include_html": true }),
        60_000,
    );
    tokio::pin!(fetch);
    let pid = timeout(Duration::from_secs(45), async {
        loop {
            tokio::select! {
                result = &mut fetch => panic!("the fetch ended before the page was answered: {result:?}"),
                () = tokio::task::yield_now() => {}
            }
            if let [pid] = chromium_browser_processes(worker_pid)[..] {
                break pid;
            }
        }
    })
    .await
    .expect("no Scrapling Chromium appeared");
    assert_process_confined(worker_pid, pid);
    let launched = descendant_process_ids(worker_pid);
    eprintln!("Scrapling Chromium {pid} is confined; releasing the page");
    release.send(()).expect("release the held page");
    let fetched = fetch.await.expect("Scrapling dynamic fetch");
    assert_eq!(fetched["status"], 200, "{fetched}");
    assert!(
        fetched.to_string().contains("scrapling-confined-marker"),
        "{fetched}"
    );
    wait_for_processes_to_exit(&launched).await;
    assert_eq!(
        decoy_hits.load(Ordering::Relaxed),
        0,
        "a refused target received a connection"
    );
    decoy_task.abort();
    proof_marker("scrapling-chromium-confined-with-zero-outside-hits");
    client.shutdown_async().await;
}

/// With user namespaces refused to the worker (the workflow turns AppArmor's restriction on for
/// this test alone), neither the interactive browser nor local Scrapling starts a Chromium, and
/// both diagnostics say why. Skipped unless `BROWSER_TEST_EXPECT_NO_NAMESPACE` is set.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn no_namespace_means_no_chromium_for_either_launcher() {
    if std::env::var_os("BROWSER_TEST_EXPECT_NO_NAMESPACE").is_none() {
        eprintln!("skipping: runs only when the host refuses unprivileged user namespaces");
        return;
    }
    if which::which("iii").is_err() || !chromium_present() {
        panic!("the no-namespace check needs an iii executable and Chromium");
    }
    if !private_home::in_child() {
        return;
    }
    let page = serve_html_until_dropped("<!doctype html><title>never loaded</title>").await;
    let authority = format!("127.0.0.1:{}", page.port);
    let chromium = chromium_binary().expect("Chromium executable");
    let seed = format!(
        "browser:\n  allow_host_networks:\n    - {}\n  scrapling:\n    allow_loopback: true\n    chromium_executable: {}\n",
        serde_json::to_string(&authority).unwrap(),
        serde_json::to_string(&chromium.to_string_lossy()).unwrap()
    );
    let Some(h) = boot_seeded(&seed).await else {
        panic!("the browser integration harness could not start");
    };
    let client = register_worker(&h.engine_ws, InitOptions::default());
    let worker_pid = h.worker.id();

    let refused = integration_call(
        &client,
        "browser::sessions::start",
        json!({ "url": page.url.clone() }),
        60_000,
    )
    .await
    .expect_err("no interactive Chromium without a namespace");
    eprintln!("interactive refusal: {refused:?}");
    assert!(
        format!("{refused:?}").contains("namespace creation refused"),
        "{refused:?}"
    );
    assert!(descendant_process_ids(worker_pid).is_empty());

    let scrapling = integration_call(
        &client,
        "browser::dynamic-fetch",
        json!({ "url": page.url.clone(), "timeout": 20_000 }),
        60_000,
    )
    .await;
    eprintln!("Scrapling refusal: {scrapling:?}");
    let scrapling = scrapling.expect_err("no Scrapling Chromium without a namespace");
    assert!(
        format!("{scrapling:?}").contains("namespace creation refused"),
        "{scrapling:?}"
    );
    assert!(descendant_process_ids(worker_pid).is_empty());
    assert_eq!(page.hits(), 0, "the page was fetched without a namespace");

    let doctor = integration_call(&client, "browser::doctor", json!({}), 10_000)
        .await
        .expect("read diagnostics");
    let status = integration_call(&client, "browser::chromium::status", json!({}), 10_000)
        .await
        .expect("read Chromium status");
    eprintln!("doctor without a namespace: {doctor}");
    assert_eq!(doctor["ok"], false, "{doctor}");
    assert_eq!(doctor["browser_running"], false, "{doctor}");
    assert_eq!(doctor["network_confinement"]["active"], false, "{doctor}");
    assert_eq!(status["network_confinement"], doctor["network_confinement"]);
    let reason = doctor["network_confinement"]["reason"]
        .as_str()
        .expect("a reason");
    assert!(reason.contains("AppArmor"), "{reason}");
    assert!(
        reason.contains("last launch: namespace creation refused: "),
        "{reason}"
    );
    proof_marker("no-namespace-refuses-interactive-and-scrapling");
    client.shutdown_async().await;
}
