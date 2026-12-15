//! A routed worker's proxy front, on the host side of its namespace. The worker's
//! `ALL_PROXY` and `HTTP(S)_PROXY` point at ports inside its namespace whose connections reach
//! the front (passed across by the outer launcher); the front reads the first request (a SOCKS5
//! `CONNECT`, an HTTP `CONNECT host:port`, or a request with an absolute `http://` URI) and:
//!
//! - dials it straight from the host when it is exactly one of the worker's `allow_direct`
//!   entries (names resolve on the host; private addresses are allowed, which is their point);
//! - otherwise relays it to the route's gate (or its fallback gate under `on_down: direct`),
//!   handing on what it read, so the gate decides as it does for any client.
//!
//! It counts what it carries ([`Stats`]), for `assignments::list`.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::egress::assignments::traffic::Traffic;
use crate::egress::proxy::{self, Form, Target};

/// How many connect times the percentile is taken over.
const WINDOW: usize = 512;

/// A worker's proxy traffic since its launcher started.
pub struct Stats {
    since: u64,
    counts: Mutex<Counts>,
}

#[derive(Default)]
struct Counts {
    connections: u64,
    failures: u64,
    times: VecDeque<u64>,
    changed: bool,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            since: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            counts: Mutex::new(Counts {
                changed: true,
                ..Counts::default()
            }),
        }
    }
}

impl Stats {
    fn opened(&self) {
        let mut counts = self.counts.lock().unwrap();
        counts.connections += 1;
        counts.changed = true;
    }

    fn failed(&self) {
        let mut counts = self.counts.lock().unwrap();
        counts.failures += 1;
        counts.changed = true;
    }

    fn answered(&self, took: Duration) {
        let mut counts = self.counts.lock().unwrap();
        if counts.times.len() == WINDOW {
            counts.times.pop_front();
        }
        counts.times.push_back(took.as_millis() as u64);
        counts.changed = true;
    }

    /// The counts now.
    pub fn snapshot(&self) -> Traffic {
        let counts = self.counts.lock().unwrap();
        let mut times: Vec<u64> = counts.times.iter().copied().collect();
        times.sort_unstable();
        let p95 = (!times.is_empty()).then(|| {
            let rank = (times.len() * 95).div_ceil(100);
            times[rank.saturating_sub(1)]
        });
        Traffic {
            connections: counts.connections,
            failures: counts.failures,
            p95_connect_ms: p95,
            since: self.since,
        }
    }

    /// The counts when they changed since the last time this answered.
    pub fn changed(&self) -> Option<Traffic> {
        let changed = std::mem::take(&mut self.counts.lock().unwrap().changed);
        changed.then(|| self.snapshot())
    }
}

/// A worker's proxy front: the destinations it may reach directly, and its counts.
pub struct Front {
    pub allow: Vec<Target>,
    pub stats: Stats,
}

impl Front {
    /// Parses the worker's `allow_direct` entries.
    pub fn new(allow_direct: &[String]) -> Result<Self, String> {
        let allow = allow_direct
            .iter()
            .map(|entry| Target::parse(entry))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            allow,
            stats: Stats::default(),
        })
    }

    fn allows(&self, target: &Target) -> bool {
        self.allow.iter().any(|allowed| allowed.same(target))
    }

    /// Serves one connection to the worker's SOCKS5 proxy; `gate` is the route's SOCKS5 gate.
    pub async fn socks5(&self, mut client: TcpStream, gate: u16) {
        let _ = self.socks5_inner(&mut client, gate).await;
    }

    async fn socks5_inner(&self, client: &mut TcpStream, gate: u16) -> std::io::Result<()> {
        let Some(request) = proxy::read_socks5(client).await? else {
            return Ok(());
        };
        self.stats.opened();
        let started = Instant::now();
        if request.connect && self.allows(&request.target) {
            let mut upstream = match self.dial(&request.target, started).await {
                Ok(upstream) => upstream,
                Err(error) => return proxy::socks5_reply(client, proxy::socks5_code(&error)).await,
            };
            proxy::socks5_reply(client, 0).await?;
            tokio::io::copy_bidirectional(client, &mut upstream).await?;
            return Ok(());
        }
        // To the gate: a greeting of its own (the client's was answered here), then the
        // client's request as it sent it; the gate's reply goes back to the client.
        let opened = async {
            let mut upstream = TcpStream::connect(("127.0.0.1", gate)).await?;
            upstream.write_all(&[5, 1, 0]).await?;
            let mut method = [0u8; 2];
            upstream.read_exact(&mut method).await?;
            if method != [5, 0] {
                return Err(std::io::Error::other("the gate wants another method"));
            }
            upstream.write_all(&request.request).await?;
            Ok::<_, std::io::Error>(upstream)
        };
        let Ok(upstream) = opened.await else {
            // Refused: a closed gate closes the connection without a byte.
            self.stats.failed();
            return proxy::socks5_reply(client, 1).await;
        };
        relay(client, upstream, started, socks5_succeeded, &self.stats).await;
        Ok(())
    }

    /// Serves one connection to the worker's HTTP proxy; `gate` is the route's HTTP gate.
    pub async fn http(&self, mut client: TcpStream, gate: u16) {
        let _ = self.http_inner(&mut client, gate).await;
    }

    async fn http_inner(&self, client: &mut TcpStream, gate: u16) -> std::io::Result<()> {
        let Some(head) = proxy::read_http(client).await? else {
            return Ok(());
        };
        self.stats.opened();
        let started = Instant::now();
        if let Some(form) = head.form.as_ref().filter(|f| self.allows(f.target())) {
            let mut upstream = match self.dial(form.target(), started).await {
                Ok(upstream) => upstream,
                Err(error) => {
                    let why = format!("{} could not be reached: {error}\n", form.target());
                    return proxy::http_answer(client, "502 Bad Gateway", &why).await;
                }
            };
            proxy::http_begin(client, &head, &mut upstream).await?;
            tokio::io::copy_bidirectional(client, &mut upstream).await?;
            return Ok(());
        }
        let judge: fn(&[u8]) -> bool = match head.form {
            Some(Form::Connect(_)) => tunnel_succeeded,
            _ => |_| true,
        };
        let Ok(mut upstream) = TcpStream::connect(("127.0.0.1", gate)).await else {
            self.stats.failed();
            return proxy::http_answer(client, "502 Bad Gateway", "").await;
        };
        upstream.write_all(&head.raw).await?;
        relay(client, upstream, started, judge, &self.stats).await;
        Ok(())
    }

    /// Dials an allowed destination from the host, counting it.
    async fn dial(&self, target: &Target, started: Instant) -> std::io::Result<TcpStream> {
        match TcpStream::connect((target.host.as_str(), target.port)).await {
            Ok(upstream) => {
                self.stats.answered(started.elapsed());
                Ok(upstream)
            }
            Err(error) => {
                self.stats.failed();
                Err(error)
            }
        }
    }
}

/// A SOCKS5 reply that says the destination was reached.
fn socks5_succeeded(first: &[u8]) -> bool {
    first.get(1).is_none_or(|code| *code == 0)
}

/// An HTTP answer to `CONNECT` that says the tunnel is open.
fn tunnel_succeeded(first: &[u8]) -> bool {
    first.starts_with(b"HTTP/1.1 2") || first.starts_with(b"HTTP/1.0 2")
}

/// Copies both ways between `client` and a gate, timing the gate's first answer and judging it
/// with `succeeded`; a gate that closes without a byte refused.
async fn relay(
    client: &mut TcpStream,
    mut upstream: TcpStream,
    started: Instant,
    succeeded: fn(&[u8]) -> bool,
    stats: &Stats,
) {
    let (mut client_read, mut client_write) = client.split();
    let (mut up_read, mut up_write) = upstream.split();
    let up = async {
        let _ = tokio::io::copy(&mut client_read, &mut up_write).await;
        let _ = up_write.shutdown().await;
    };
    let down = async {
        let mut first = vec![0u8; 16 * 1024];
        let read = up_read.read(&mut first).await.unwrap_or(0);
        if read == 0 {
            stats.failed();
            let _ = client_write.shutdown().await;
            return;
        }
        if succeeded(&first[..read]) {
            stats.answered(started.elapsed());
        } else {
            stats.failed();
        }
        if client_write.write_all(&first[..read]).await.is_ok() {
            let _ = tokio::io::copy(&mut up_read, &mut client_write).await;
        }
        let _ = client_write.shutdown().await;
    };
    tokio::join!(up, down);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::net::TcpListener;

    /// A server that answers each connection with `name`, then what it read up to a blank
    /// line, and closes.
    async fn server(name: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let _ = stream.write_all(name.as_bytes()).await;
                    let mut seen = Vec::new();
                    let mut chunk = [0u8; 1024];
                    while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => seen.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let _ = stream.write_all(&seen).await;
                });
            }
        });
        port
    }

    /// A port that refuses: bound, then closed.
    fn closed_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }

    async fn front_on(allow: &[String], gate: u16, socks: bool) -> (Arc<Front>, u16) {
        let front = Arc::new(Front::new(allow).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serving = front.clone();
        tokio::spawn(async move {
            loop {
                let (client, _) = listener.accept().await.unwrap();
                let front = serving.clone();
                tokio::spawn(async move {
                    if socks {
                        front.socks5(client, gate).await
                    } else {
                        front.http(client, gate).await
                    }
                });
            }
        });
        (front, port)
    }

    async fn exchange(port: u16, request: &[u8]) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request).await.unwrap();
        let mut text = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut text)).await;
        String::from_utf8_lossy(&text).into_owned()
    }

    fn socks_connect(host: &str, port: u16) -> Vec<u8> {
        let mut request = vec![5, 1, 0, 5, 1, 0, 3, host.len() as u8];
        request.extend_from_slice(host.as_bytes());
        request.extend_from_slice(&port.to_be_bytes());
        request.extend_from_slice(b"\r\n\r\n");
        request
    }

    #[tokio::test]
    async fn an_allowed_destination_is_dialled_directly_and_anything_else_goes_to_the_gate() {
        let site = server("site\n").await;
        let gate = server("gate\n").await;
        let allow = vec![format!("localhost:{site}")];
        let (front, http) = front_on(&allow, gate, false).await;

        let text = exchange(
            http,
            format!("CONNECT localhost:{site} HTTP/1.1\r\n\r\n").as_bytes(),
        )
        .await;
        assert!(
            text.starts_with("HTTP/1.1 200 Connection Established\r\n\r\nsite"),
            "{text}"
        );

        let text = exchange(
            http,
            format!("GET http://LOCALHOST:{site}/x HTTP/1.1\r\nHost: a\r\n\r\n").as_bytes(),
        )
        .await;
        assert!(
            text.contains("site\nGET /x HTTP/1.1\r\nHost: a\r\nConnection: close"),
            "{text}"
        );

        // Another port of the same host, and another host: the gate, with the bytes as sent.
        let other = format!("CONNECT localhost:{} HTTP/1.1\r\n\r\n", site + 1);
        let text = exchange(http, other.as_bytes()).await;
        assert_eq!(text, format!("gate\n{other}"));
        let get = "GET http://example.com/ HTTP/1.1\r\n\r\n";
        assert_eq!(exchange(http, get.as_bytes()).await, format!("gate\n{get}"));

        let traffic = front.stats.snapshot();
        assert_eq!(traffic.connections, 4);
        // The gate stand-in answers a CONNECT with its name, not a 200: the tunnel failed.
        assert_eq!(traffic.failures, 1);
        assert!(traffic.p95_connect_ms.is_some());
    }

    #[tokio::test]
    async fn socks5_reaches_an_allowed_destination_or_relays_to_the_gate() {
        let site = server("site\n").await;
        let (front, socks) = front_on(&[format!("127.0.0.1:{site}")], closed_port(), true).await;
        let text = exchange(socks, &socks_connect("127.0.0.1", site)).await;
        assert!(text.contains("site"), "{text}");
        // The gate refuses (nothing listens): a general failure, counted.
        let text = exchange(socks, &socks_connect("example.com", 443)).await;
        assert_eq!(text.as_bytes()[..4], [5, 0, 5, 1]);
        let traffic = front.stats.snapshot();
        assert_eq!((traffic.connections, traffic.failures), (2, 1));
    }

    #[tokio::test]
    async fn the_gate_gets_a_greeting_and_the_request_as_sent() {
        // A SOCKS5 gate stand-in: takes the greeting, then echoes the request it got.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut greeting = [0u8; 3];
            stream.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting, [5, 1, 0]);
            stream.write_all(&[5, 0]).await.unwrap();
            let mut request = vec![0u8; 4 + 1 + "example.com".len() + 2];
            stream.read_exact(&mut request).await.unwrap();
            stream
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
            stream.write_all(&request).await.unwrap();
        });
        let (front, socks) = front_on(&[], gate, true).await;
        let mut stream = TcpStream::connect(("127.0.0.1", socks)).await.unwrap();
        stream.write_all(&[5, 2, 0, 2]).await.unwrap();
        let mut method = [0u8; 2];
        stream.read_exact(&mut method).await.unwrap();
        assert_eq!(method, [5, 0]);
        let mut request = vec![5, 1, 0, 3, 11];
        request.extend_from_slice(b"example.com");
        request.extend_from_slice(&443u16.to_be_bytes());
        stream.write_all(&request).await.unwrap();
        let mut reply = [0u8; 10];
        stream.read_exact(&mut reply).await.unwrap();
        assert_eq!(reply[1], 0);
        let mut echoed = vec![0u8; request.len()];
        stream.read_exact(&mut echoed).await.unwrap();
        assert_eq!(echoed, request);
        assert_eq!(front.stats.snapshot().failures, 0);
    }

    #[test]
    fn the_percentile_is_over_the_window() {
        let stats = Stats::default();
        for ms in 1..=100 {
            stats.answered(Duration::from_millis(ms));
        }
        assert_eq!(stats.snapshot().p95_connect_ms, Some(95));
        assert!(stats.changed().is_some());
        assert!(stats.changed().is_none());
        assert!(Front::new(&["*.example.com:443".into()]).is_err());
    }
}
