#[cfg(unix)]
mod given;
mod who;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper::{Request, Response};
use serde_json::json;
use sha2::Digest;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;
use crate::{ENDPOINT, REGISTER, REVOKE};

fn me() -> Process {
    Process::now(std::process::id()).unwrap()
}

/// The agent is this process.
fn mine() -> Expected {
    only(vec![me()])
}

fn only(processes: Vec<Process>) -> Expected {
    Arc::new(move || {
        let processes = processes.clone();
        Box::pin(async move { processes })
    })
}

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
const SECRET: &str = r#"{"jsonrpc":"2.0","id":1,"method":"private-words"}"#;

/// A request as the endpoint got it.
#[derive(Debug, Clone)]
struct Got {
    line: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Vec<&str> {
        let named = self.headers.iter().filter(|(of, _)| of == name);
        named.map(|(_, value)| value.as_str()).collect()
    }
}

type Seen = Arc<Mutex<Vec<Got>>>;

/// An endpoint that answers each request with `status`, and says so in MCP's
/// own header.
async fn endpoint(status: u16) -> (String, Seen) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let seen = Seen::default();
    let kept = seen.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let kept = kept.clone();
            let service = service_fn(move |request: Request<Incoming>| {
                let kept = kept.clone();
                async move {
                    let (parts, body) = request.into_parts();
                    let body = body.collect().await.unwrap().to_bytes();
                    let headers = parts.headers.iter().map(|(name, value)| {
                        (name.to_string(), value.to_str().unwrap().to_string())
                    });
                    lock(&kept).push(Got {
                        line: format!("{} {}", parts.method, parts.uri),
                        headers: headers.collect(),
                        body: String::from_utf8(body.to_vec()).unwrap(),
                    });
                    let answer = Response::builder()
                        .status(status)
                        .header("mcp-session-id", "session-9")
                        .header("content-type", "application/json")
                        .header("location", "http://192.0.2.1/elsewhere")
                        .header("www-authenticate", "Bearer")
                        .body(Full::new(Bytes::from_static(b"{\"answer\":1}")));
                    Ok::<_, Infallible>(answer.unwrap())
                }
            });
            let served = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service);
            tokio::spawn(served);
        }
    });
    (url, seen)
}

/// The engine's functions, each call noted.
#[derive(Clone)]
struct Engine {
    url: Arc<Mutex<Option<String>>>,
    gated: bool,
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    /// Registering waits for one of these.
    go: Arc<Semaphore>,
}

impl Engine {
    fn at(url: &str) -> Self {
        Self {
            url: Arc::new(Mutex::new(Some(url.to_string()))),
            gated: true,
            calls: Arc::default(),
            go: Arc::new(Semaphore::new(100)),
        }
    }

    fn call(&self) -> Call {
        let engine = self.clone();
        Arc::new(move |function, payload| {
            let engine = engine.clone();
            Box::pin(async move {
                lock(&engine.calls).push((function.to_string(), payload));
                match function {
                    ENDPOINT => match lock(&engine.url).clone() {
                        Some(url) => Ok(json!({"url": url})),
                        None => Err("function_not_found".to_string()),
                    },
                    REGISTER => {
                        engine.go.acquire().await.unwrap().forget();
                        Ok(json!({"ok": true, "gated": engine.gated}))
                    }
                    _ => Ok(json!({"ok": true})),
                }
            })
        })
    }

    fn called(&self, function: &str) -> Vec<Value> {
        let calls = lock(&self.calls);
        let calls = calls.iter().filter(|(name, _)| name == function);
        calls.map(|(_, payload)| payload.clone()).collect()
    }

    fn door(&self) -> Door {
        Door::open(Listen::Own(None), self.call()).unwrap()
    }
}

/// `POST` to `path` with these headers beside the usual ones.
fn post(port: u16, path: &str, headers: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
        body.len()
    )
}

async fn send(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    // A refusal may close before all is read.
    let _ = stream.read_to_string(&mut answer).await;
    answer
}

fn status(answer: &str) -> u16 {
    let code = answer.split(' ').nth(1);
    code.unwrap_or_default().parse().unwrap_or(0)
}

fn path(place: &Place) -> String {
    format!("/chat/{}", place.id())
}

async fn asks(door: &Door, place: &Place) -> u16 {
    status(&send(door.port(), &post(door.port(), &path(place), "", PING)).await)
}

#[tokio::test]
async fn the_agent_is_let_in_and_the_key_is_added() {
    let (url, seen) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(
        place.url(),
        format!("http://127.0.0.1:{}{}", door.port(), path(&place))
    );
    let headers = "Authorization: Bearer its-own\r\nMcp-Session-Id: a\r\nMcp-Protocol-Version: b\r\nAccept: c\r\nCookie: d\r\nX-Forwarded-For: e\r\n";
    let request = post(door.port(), &path(&place), headers, PING);
    let answer = send(door.port(), &request).await;
    assert_eq!(status(&answer), 200, "{answer}");
    let answer = answer.to_lowercase();
    assert!(answer.contains("mcp-session-id: session-9") && answer.ends_with("{\"answer\":1}"));
    assert!(!answer.contains("location") && !answer.contains("www-authenticate"));

    let got = lock(&seen)[0].clone();
    assert_eq!((got.line.as_str(), got.body.as_str()), ("POST /mcp", PING));
    let digest = engine.called(REGISTER)[0]["digest"].clone();
    let [authorization] = got.header("authorization")[..] else {
        panic!("{got:?}");
    };
    let key = authorization.strip_prefix("Bearer ").unwrap();
    assert_eq!(digest, crate::hex(&crate::Sha256::digest(key.as_bytes())));
    assert_eq!(got.header("host"), [url[7..].strip_suffix("/mcp").unwrap()]);
    for (name, value) in [
        ("mcp-session-id", "a"),
        ("mcp-protocol-version", "b"),
        ("accept", "c"),
    ] {
        assert_eq!(got.header(name), [value]);
    }
    assert!(got.header("cookie").is_empty() && got.header("x-forwarded-for").is_empty());
    assert!(!answer.contains(key));
}

#[tokio::test]
async fn two_first_requests_make_one_key() {
    let (url, seen) = endpoint(200).await;
    let mut engine = Engine::at(&url);
    engine.go = Arc::new(Semaphore::new(0));
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    let both = async { tokio::join!(asks(&door, &place), asks(&door, &place)) };
    let go = async {
        while engine.called(REGISTER).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        engine.go.add_permits(5);
    };
    assert_eq!(tokio::join!(both, go).0, (200, 200));
    assert_eq!(engine.called(REGISTER).len(), 1);
    assert_eq!(lock(&seen).len(), 2);
}

#[tokio::test]
async fn a_stop_uses_the_key_up() {
    let (url, seen) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    assert_eq!(asks(&door, &place).await, 503, "no turn began");
    place.begin();
    assert_eq!(asks(&door, &place).await, 200);
    place.begin();
    assert_eq!(asks(&door, &place).await, 200);
    assert_eq!(
        engine.called(REGISTER).len(),
        1,
        "the next turn has the same key"
    );
    place.end();
    assert_eq!(asks(&door, &place).await, 503);
    assert_eq!(engine.called(REGISTER).len(), 1);
    place.begin();
    assert_eq!(asks(&door, &place).await, 200);
    let keys: Vec<String> = lock(&seen)
        .iter()
        .map(|got| got.header("authorization")[0].to_string())
        .collect();
    assert_eq!(keys.len(), 3);
    assert!(keys[0] == keys[1] && keys[1] != keys[2]);
    let gone = path(&place);
    drop(place);
    let answer = send(door.port(), &post(door.port(), &gone, "", PING)).await;
    assert_eq!(status(&answer), 403);
}

// Prevents: a key made for a turn that was stopped meanwhile, still good.
#[tokio::test]
async fn a_key_that_comes_after_the_stop_is_ended() {
    let (url, seen) = endpoint(200).await;
    let mut engine = Engine::at(&url);
    engine.go = Arc::new(Semaphore::new(0));
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    let stop = async {
        while engine.called(REGISTER).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        place.end();
        place.begin();
        engine.go.add_permits(5);
    };
    assert_eq!(tokio::join!(asks(&door, &place), stop).0, 503);
    assert_eq!(engine.called(REVOKE), [json!({"session_id": "s1"})]);
    assert!(lock(&seen).is_empty());
    assert_eq!(asks(&door, &place).await, 200);
    assert_eq!(engine.called(REGISTER).len(), 2);
}

#[tokio::test]
async fn a_key_the_endpoint_refuses_is_not_replaced_before_the_next_turn() {
    let (url, seen) = endpoint(401).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(asks(&door, &place).await, 503);
    assert_eq!(asks(&door, &place).await, 503);
    assert_eq!((lock(&seen).len(), engine.called(REGISTER).len()), (1, 1));
    place.begin();
    asks(&door, &place).await;
    assert_eq!((lock(&seen).len(), engine.called(REGISTER).len()), (2, 2));
}

#[tokio::test]
async fn a_redirect_is_not_followed_nor_passed_on() {
    let (url, seen) = endpoint(307).await;
    let door = Engine::at(&url).door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(asks(&door, &place).await, 502);
    assert_eq!(lock(&seen).len(), 1);
}

#[tokio::test]
async fn an_endpoint_that_moved_is_found_again() {
    let (first, _) = endpoint(200).await;
    let engine = Engine::at("http://127.0.0.1:9/mcp");
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    assert_eq!(asks(&door, &place).await, 503, "nothing listens there");
    *lock(&engine.url) = Some(first);
    assert_eq!(asks(&door, &place).await, 200);
    let asked = engine.called(ENDPOINT).len();
    assert_eq!(asks(&door, &place).await, 200);
    assert_eq!(engine.called(ENDPOINT).len(), asked, "it is remembered");
    assert_eq!(engine.called(REGISTER).len(), 1);
}

// Prevents: a call that neither the agent nor a gate asks the person about.
#[tokio::test]
async fn an_agent_that_does_not_ask_needs_a_gate() {
    let (url, seen) = endpoint(200).await;
    let mut engine = Engine::at(&url);
    engine.gated = false;
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    assert_eq!(place.renew().await, Ok(false));
    place.leaves_question(true);
    assert_eq!(asks(&door, &place).await, 503);
    assert!(lock(&seen).is_empty());
    place.leaves_question(false);
    assert_eq!(asks(&door, &place).await, 200);
}

#[tokio::test]
async fn a_start_says_whether_there_are_tools() {
    let (url, _) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    assert_eq!(place.renew().await, Ok(true));
    assert_eq!(place.renew().await, Ok(true));
    assert_eq!(
        engine.called(REGISTER).len(),
        2,
        "each start has a key of its own"
    );
    *lock(&engine.url) = None;
    assert!(place.renew().await.unwrap_err().starts_with(ENDPOINT));
    assert_eq!(asks(&door, &place).await, 503);
}

#[tokio::test]
async fn its_own_port_is_the_same_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("state/port");
    let own = || Listen::Own(Some(file.clone())).listener().unwrap();
    let port = |listener: &std::net::TcpListener| listener.local_addr().unwrap().port();
    let first = own();
    let known = port(&first);
    let second = own();
    assert_ne!(port(&second), known, "it was taken");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        port(&second).to_string()
    );
    let remembered = port(&second);
    drop((first, second));
    assert_eq!(port(&own()), remembered);
    assert_eq!(own().local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
}

#[test]
fn it_is_off_where_it_is_not_used() {
    assert_eq!(supported_on("linux"), Ok(()));
    for system in ["macos", "windows", "freebsd"] {
        assert_eq!(supported_on(system), Err(OFF));
    }
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        lock(&self.0).extend(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Before any door opens. `tracing` caches for the whole process whether a log
/// line is wanted and asks the thread that reaches it first; a parallel test
/// with no subscriber of its own would switch the line off for the test that
/// reads the log. A global subscriber that is always willing but does no work
/// keeps every line wanted without the cost of a real sink, so it can't slow a
/// timing-sensitive test. Setting it rebuilds the interest cache, undoing an
/// earlier `never` from another test.
fn logs_reach_tests() {
    struct Always;
    impl tracing::Subscriber for Always {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, _: &tracing::Event<'_>) {}
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = tracing::subscriber::set_global_default(Always);
    });
}

#[tokio::test]
async fn the_log_names_the_chat_and_never_the_key() {
    logs_reach_tests();
    let log = Log::default();
    let to = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || to.clone())
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    let (url, seen) = endpoint(200).await;
    let engine = Engine::at(&url);
    let door = engine.door();
    let place = door.place("s1", None, mine(), None);
    place.begin();
    let secret = post(door.port(), &path(&place), "", SECRET);
    for _ in 0..3 {
        assert_eq!(status(&send(door.port(), &secret).await), 200);
    }
    let other = door.place("s2", None, only(Vec::new()), None);
    for _ in 0..3 {
        assert_eq!(asks(&door, &other).await, 403);
    }
    let text = String::from_utf8(lock(&log.0).clone()).unwrap();
    let lines = |words: &str| text.lines().filter(|line| line.contains(words)).count();
    assert_eq!(lines("the chat's agent reaches iii's tools"), 1, "{text}");
    assert_eq!(lines("was refused"), 1, "{text}");
    assert!(
        text.lines()
            .any(|line| line.contains("was refused") && line.contains("s2"))
    );
    let key = lock(&seen)[0].header("authorization")[0].replace("Bearer ", "");
    assert!(
        !text.contains(&key[..20]) && !text.contains("private-words"),
        "{text}"
    );
}
