//! A tab of the real `browser` binary for one test, and who asks about it.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::loopback::{Engine, Worker};

const PAGE: &str = "<!doctype html><title>Sign in</title>\
     <input aria-label='Name' style='position:absolute;left:10px;top:10px;width:200px;height:30px'>\
     <button style='position:absolute;left:10px;top:60px;width:200px;height:30px' \
     onclick='document.title=\"Pressed\";console.log(\"typed 4711\");fetch(\"/code?id=4711\")'>\
     Go on</button>\
     <select aria-label='Size' style='position:absolute;left:10px;top:110px;width:200px;height:30px'>\
     <option>S<option>M</select>";
pub const HELD: &str = "a person has control of this tab";

/// A page that is there at once and loads for as long as `/slow`, with a link.
const WAITS: &str = "<!doctype html><title>Waits</title>\
     <a href='/account?id=4711' style='position:absolute;left:10px;top:10px;width:200px;height:30px'>\
     Account</a><img src='/slow'>";

/// How long the page at `/slow` takes to come, and the one at `/later` from the
/// second time on: longer than a step is waited for.
const SLOW: Duration = Duration::from_secs(9);
/// How long the site takes to send somebody elsewhere, or away: longer than a
/// list of the tabs waits for the title of one that loads.
const A_WHILE: Duration = Duration::from_secs(6);

/// A turn of a conversation, and a call the harness makes for its observer.
pub fn turn() -> Value {
    json!({ "baggage": "iii.session.id=s-agent" })
}
pub fn observer() -> Value {
    json!({ "metadata": { "__harness_session": "s-agent" } })
}
/// A page of the console: the engine puts the connection's name on each call.
pub fn person() -> Value {
    json!({ "caller": { "worker_id": "w-1", "worker_name": "browser:0a1b2c3d" } })
}

/// Everybody who is no person: a turn, an agent's observer, a worker that calls
/// for others, a call through an observer, and one nobody signs.
pub fn no_persons() -> [Value; 5] {
    let named = |name: &str| json!({ "worker_id": "w-2", "worker_name": name });
    let through = json!({ "observer_id": "o", "activation_id": "a" });
    [
        turn(),
        observer(),
        json!({ "caller": named("code-runner") }),
        json!({ "caller": named("caller"), "activation": through }),
        json!({}),
    ]
}

/// A turn whose harness says how long it waits for this call.
pub fn patient_turn() -> Value {
    json!({ "baggage": "iii.session.id=s-agent", "metadata": { "__harness_timeout_ms": 900_000 } })
}

pub struct Tab {
    pub engine: Arc<Engine>,
    pub id: String,
    pub url: String,
    /// What the site was asked for, in order: the paths.
    pub asked: Arc<Mutex<Vec<String>>>,
    pub folder: PathBuf,
    _worker: Worker,
}

/// Answer one request to the site, and note its path in `asked`.
async fn answer(mut tcp: TcpStream, port: u16, asked: Arc<Mutex<Vec<String>>>) {
    let mut request = [0; 4096];
    let read = tcp.read(&mut request).await.unwrap_or(0);
    if read == 0 {
        return;
    }
    // It speaks no TLS, and takes a while to say so.
    if request[0] == 0x16 {
        tokio::time::sleep(A_WHILE).await;
        let _ = tcp.write_all(b"no").await;
        return;
    }
    let request = String::from_utf8_lossy(&request[..read]).into_owned();
    let path = request.split(' ').nth(1).unwrap_or_default().to_string();
    let again = {
        let mut asked = asked.lock().unwrap();
        let again = asked.contains(&path);
        asked.push(path.clone());
        again
    };
    let is = |page: &str| path.starts_with(page);
    if is("/slow") || (is("/later") && again) {
        tokio::time::sleep(SLOW).await;
    }
    let mut status = "200 OK";
    let mut headers = "Content-Type: text/html\r\n".to_string();
    if is("/file") {
        headers = "Content-Type: application/pdf\r\n\
             Content-Disposition: attachment; filename=statement.pdf\r\n"
            .to_string();
    } else if is("/moves") {
        tokio::time::sleep(A_WHILE).await;
        status = "302 Found";
        // The same machine by another name.
        headers = format!("Location: http://localhost:{port}/elsewhere\r\n");
    }
    let body = if is("/waits") { WAITS } else { PAGE };
    let page = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = tcp.write_all(page.as_bytes()).await;
}

impl Drop for Tab {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

impl Tab {
    pub async fn open(name: &str) -> Self {
        Self::open_with(name, "", json!({})).await
    }

    /// With `config` (YAML under `browser:`), and `more` for the tab's start.
    pub async fn open_with(name: &str, config: &str, more: Value) -> Self {
        let engine = Engine::start().await;
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("take-control-{name}-{}", std::process::id()));
        let worker = engine.worker(&folder, config).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}/");
        let paths = Arc::<Mutex<Vec<String>>>::default();
        let log = paths.clone();
        tokio::spawn(async move {
            // Each on its own: Chromium opens connections it sends nothing on.
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(answer(tcp, port, log.clone()));
            }
        });
        let mut start = json!({ "url": url });
        let more = more.as_object().unwrap().clone();
        start.as_object_mut().unwrap().extend(more);
        let started = engine
            .call(&person(), "browser::sessions::start", start)
            .await
            .expect("a tab");
        let tab = Self {
            engine,
            id: started["session_id"].as_str().expect("its id").to_string(),
            url,
            asked: paths,
            folder,
            _worker: worker,
        };
        tab.shown().await;
        tab
    }

    /// The start answers while the page still takes the place of the blank one:
    /// what is asked in between can find neither.
    async fn shown(&self) {
        let mut last = None;
        for _ in 0..100 {
            let title = json!({ "expression": "document.title" });
            let title = self.ask(&person(), "evaluate", title).await;
            if title
                .as_ref()
                .is_ok_and(|title| title["value"] == "Sign in")
            {
                return;
            }
            last = Some(title);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the page never came: {last:?}");
    }

    pub async fn ask(&self, who: &Value, function: &str, more: Value) -> Result<Value, String> {
        let mut data = json!({ "session_id": self.id });
        let more = more.as_object().unwrap().clone();
        data.as_object_mut().unwrap().extend(more);
        let function_id = format!("browser::{function}");
        self.engine.call(who, &function_id, data).await
    }

    pub async fn hold(&self, holder: &str, seconds: u64) -> Value {
        let asked = json!({ "holder": holder, "seconds": seconds });
        let held = self.ask(&person(), "sessions::hold", asked).await;
        held.expect("a person may ask")["hold"].clone()
    }

    pub async fn listed(&self, who: &Value, holder: &str) -> Value {
        let listed = self.ask(who, "sessions::list", json!({ "holder": holder }));
        listed.await.expect("a list")["sessions"][0].clone()
    }

    /// The tab opened after this one, as a person sees it, once `shows` says so.
    pub async fn second(&self, shows: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..200 {
            let listed = self.ask(&person(), "sessions::list", json!({})).await;
            let second = listed.expect("a list")["sessions"][1].clone();
            if second.is_object() && shows(&second) {
                return second;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no second tab like that");
    }

    pub fn log_lines(&self, saying: &str) -> usize {
        let log = std::fs::read_to_string(self.folder.join("worker.log")).unwrap();
        log.lines().filter(|line| line.contains(saying)).count()
    }

    pub async fn ref_of(&self, label: &str) -> String {
        let table = self
            .ask(&turn(), "elements", json!({}))
            .await
            .expect("read");
        let found = table["elements"].as_array().unwrap().iter();
        let mut named = found.filter(|e| e["label"] == label);
        named.next().expect(label)["ref"]
            .as_str()
            .unwrap()
            .to_string()
    }
}
