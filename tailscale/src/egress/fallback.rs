//! A route's fallback gates, for workers assigned to it with `on_down: direct`: a SOCKS5 and an
//! HTTP proxy port on loopback (`direct_socks5_port`, `direct_http_port`). While the route is
//! up they pass each connection to the route's daemon, exactly as its own gates do, and cut it
//! when the route goes down. While it is down they are a plain direct proxy ([`super::direct`])
//! that reaches public addresses only, and each connection it opened is cut when the route's gate
//! opens again ([`Recovery`]), so nothing keeps leaving directly once the route carries traffic.
//! Stopping a fallback gate (its route removed, its ports changed) ends every connection it
//! serves.
//! A route's own gates stay fail-closed whatever its fallback gates do.
//!
//! Their ports are bound as soon as the route has both set, whether or not a worker uses the
//! route with `direct` yet, so no other local process can take them first; while none does, they
//! refuse every connection.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::assignments::file::{Ports, direct_routes};
use super::config::EgressConfig;
use super::gate::Upstream;
use super::{direct, gate};

/// A route's recoveries, counted: it goes up by one each time the route's gate goes from closed
/// to open ([`gate::Gate::open_if`]). A connection the direct fallback opened holds the count it
/// started under and is cut when it moves, the way a cancellation token for that epoch would be.
pub type Recovery = watch::Receiver<u64>;

/// Resolves when the count moves past what `recovery` has seen, which the accept loop marks
/// before it decides where a connection goes; never, once nothing counts.
pub async fn recovered(mut recovery: Recovery) {
    if recovery.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Socks5,
    Http,
}

/// Serves a fallback gate: refused while `active` is false (no worker uses the route with
/// `direct`), else through the route while its gate is open and straight out otherwise, to the
/// addresses `allowed` takes, until the route comes up.
pub async fn serve(
    listener: TcpListener,
    kind: Kind,
    upstream: Upstream,
    active: Arc<AtomicBool>,
    recovery: Recovery,
    allowed: direct::Allowed,
) {
    // Every connection it serves is its own task's: when this one is stopped (its route removed,
    // its ports changed), they all end with it, the direct ones included.
    let mut connections = tokio::task::JoinSet::new();
    loop {
        while connections.try_join_next().is_some() {}
        let client = match listener.accept().await {
            Ok((client, _)) => client,
            Err(error) => {
                tracing::warn!(%error, "an egress fallback gate could not accept a connection");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        if !active.load(Ordering::SeqCst) {
            drop(client);
            continue;
        }
        // Marked seen before the gate is read: a recovery after this point, even one before the
        // connection's task first runs, cuts what goes straight out.
        let mut epoch = recovery.clone();
        epoch.borrow_and_update();
        let through = upstream().filter(|(open, _)| gate::is_open(&open.borrow()));
        connections.spawn(async move {
            let Some((open, port)) = through else {
                let direct = async {
                    match kind {
                        Kind::Socks5 => direct::socks5(client, allowed).await,
                        Kind::Http => direct::http(client, allowed).await,
                    }
                };
                tokio::select! {
                    biased;
                    _ = recovered(epoch) => {}
                    _ = direct => {}
                }
                return;
            };
            gate::forward(client, kind, port, open).await;
        });
    }
}

/// A route's bound fallback gates: their ports, whether they serve, and their listeners.
type Running = (Ports, Arc<AtomicBool>, Vec<JoinHandle<()>>);

/// The fallback gates that run, by route.
#[derive(Default)]
pub struct Fallbacks {
    running: tokio::sync::Mutex<HashMap<String, Running>>,
    /// Why a route's fallback gates could not start, logged when it changes.
    failed: Mutex<HashMap<String, String>>,
}

/// What the fallback gates dial while their route is down.
const ALLOWED: direct::Allowed = direct::PUBLIC;

impl Fallbacks {
    /// Binds the fallback gates of every route that has both their ports, serving those some
    /// worker uses with `on_down: direct` and refusing on the rest, and releases the ports of
    /// routes that no longer have them. `upstream` gives a route's way through its daemon, and
    /// `recovery` its count of recoveries.
    pub async fn reconcile(
        &self,
        settings: &EgressConfig,
        upstream: impl Fn(&str, Kind) -> Upstream,
        recovery: impl Fn(&str) -> Recovery,
    ) {
        let direct = direct_routes(settings);
        let wanted: BTreeMap<String, Ports> = settings
            .routes
            .iter()
            .filter_map(|(name, route)| {
                let ports = Ports {
                    socks5_port: route.direct_socks5_port,
                    http_port: route.direct_http_port,
                };
                (ports.socks5_port != 0 && ports.http_port != 0).then(|| (name.clone(), ports))
            })
            .collect();
        let mut running = self.running.lock().await;
        let stale: Vec<String> = running
            .iter()
            .filter(|(name, (ports, _, _))| wanted.get(*name) != Some(ports))
            .map(|(name, _)| name.clone())
            .collect();
        for name in stale {
            let (_, _, tasks) = running.remove(&name).expect("listed above");
            // Their ports are free again before anything binds them.
            for task in tasks {
                task.abort();
                let _ = task.await;
            }
        }
        for (name, ports) in wanted {
            let serves = direct.contains(&name);
            if let Some((_, active, _)) = running.get(&name) {
                active.store(serves, Ordering::SeqCst);
                continue;
            }
            match bind(ports).await {
                Ok((socks, http)) => {
                    self.failed.lock().unwrap().remove(&name);
                    let active = Arc::new(AtomicBool::new(serves));
                    let tasks = vec![
                        tokio::spawn(serve(
                            socks,
                            Kind::Socks5,
                            upstream(&name, Kind::Socks5),
                            active.clone(),
                            recovery(&name),
                            ALLOWED,
                        )),
                        tokio::spawn(serve(
                            http,
                            Kind::Http,
                            upstream(&name, Kind::Http),
                            active.clone(),
                            recovery(&name),
                            ALLOWED,
                        )),
                    ];
                    running.insert(name, (ports, active, tasks));
                }
                Err(reason) => {
                    let previous = self
                        .failed
                        .lock()
                        .unwrap()
                        .insert(name.clone(), reason.clone());
                    if previous.as_ref() != Some(&reason) {
                        tracing::warn!(route = name, %reason, "egress fallback gates did not start");
                    }
                }
            }
        }
    }
}

impl Fallbacks {
    /// Stops every fallback gate, cutting what it forwards, and lets go of its ports. It never
    /// waits for the gates' lock: a reconcile stuck outside an await, which holds them, leaves
    /// them to go with the process. It waits for the gates' tasks it aborted until `until` at
    /// most.
    pub async fn shutdown(&self, until: tokio::time::Instant) {
        let Ok(mut held) = self.running.try_lock() else {
            tracing::warn!(
                "the egress fallback gates are held by a pass that did not end; leaving them"
            );
            return;
        };
        let running = std::mem::take(&mut *held);
        drop(held);
        let mut aborted = Vec::new();
        for (_, (_, active, tasks)) in running {
            active.store(false, Ordering::SeqCst);
            for task in tasks {
                task.abort();
                aborted.push(task);
            }
        }
        for task in aborted {
            let _ = tokio::time::timeout_at(until, task).await;
        }
    }
}

impl Drop for Fallbacks {
    fn drop(&mut self) {
        for (_, _, tasks) in self.running.get_mut().values() {
            for task in tasks {
                task.abort();
            }
        }
    }
}

async fn bind(ports: Ports) -> Result<(TcpListener, TcpListener), String> {
    let bind = |port: u16| async move {
        TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|error| format!("fallback port {port} is not free: {error}"))
    };
    Ok((bind(ports.socks5_port).await?, bind(ports.http_port).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio::sync::watch;
    use tokio::time::Instant;

    /// A server that answers each connection with `banner`, then with the request it read
    /// (up to the end of its head), and closes.
    async fn banner_server(banner: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    stream.write_all(banner.as_bytes()).await.unwrap();
                    let mut seen = Vec::new();
                    let mut chunk = [0u8; 1024];
                    while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut chunk).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => seen.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let _ = stream.write_all(&seen).await;
                });
            }
        });
        port
    }

    async fn gate(kind: Kind, upstream: Upstream) -> u16 {
        gate_with(kind, upstream, Arc::new(AtomicBool::new(true))).await
    }

    async fn gate_with(kind: Kind, upstream: Upstream, active: Arc<AtomicBool>) -> u16 {
        gate_full(kind, upstream, active, watch::channel(0).1, |_| true).await
    }

    /// A gate that dials what `allowed` takes, cutting its direct connections on `recovery`.
    async fn gate_full(
        kind: Kind,
        upstream: Upstream,
        active: Arc<AtomicBool>,
        recovery: Recovery,
        allowed: direct::Allowed,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(serve(listener, kind, upstream, active, recovery, allowed));
        port
    }

    /// Ends the request's head, so the server answers and closes, and reads what it sent.
    async fn finish(mut stream: TcpStream) -> String {
        stream.write_all(b"\r\n\r\n").await.unwrap();
        read_all(stream).await
    }

    async fn read_all(mut stream: TcpStream) -> String {
        let mut text = String::new();
        let _ =
            tokio::time::timeout(Duration::from_secs(5), stream.read_to_string(&mut text)).await;
        text
    }

    /// Sends a SOCKS5 CONNECT for `127.0.0.1:port` by name (`localhost`), resolved by the proxy.
    async fn socks_connect(gate: u16, port: u16) -> (TcpStream, [u8; 2]) {
        let mut stream = TcpStream::connect(("127.0.0.1", gate)).await.unwrap();
        stream.write_all(&[5, 1, 0]).await.unwrap();
        let mut greeting = [0u8; 2];
        stream.read_exact(&mut greeting).await.unwrap();
        let mut request = vec![5, 1, 0, 3, 9];
        request.extend_from_slice(b"localhost");
        request.extend_from_slice(&port.to_be_bytes());
        stream.write_all(&request).await.unwrap();
        let mut reply = [0u8; 10];
        stream.read_exact(&mut reply).await.unwrap();
        (stream, [greeting[1], reply[1]])
    }

    #[tokio::test]
    async fn through_the_route_while_it_is_up_and_straight_out_while_it_is_down() {
        let daemon = banner_server("via-route\r\n\r\n").await;
        let site = banner_server("direct\r\n").await;
        let (route_gate, open) = watch::channel(Some(Instant::now() + Duration::from_secs(60)));
        let upstream: Upstream = Arc::new(move || Some((open.clone(), daemon)));
        let socks = gate(Kind::Socks5, upstream.clone()).await;
        let http = gate(Kind::Http, upstream).await;

        // Up: both gates pass the bytes to the daemon's proxy as they are.
        let mut stream = TcpStream::connect(("127.0.0.1", socks)).await.unwrap();
        stream.write_all(b"\r\n\r\n").await.unwrap();
        assert!(read_all(stream).await.starts_with("via-route"));
        let mut stream = TcpStream::connect(("127.0.0.1", http)).await.unwrap();
        stream
            .write_all(b"GET http://example.com/ HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        assert!(read_all(stream).await.starts_with("via-route"));

        // Down: a direct proxy.
        route_gate.send_replace(None);
        let (stream, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 0], "no authentication, connected");
        assert!(finish(stream).await.starts_with("direct"));

        let mut stream = TcpStream::connect(("127.0.0.1", http)).await.unwrap();
        let connect = format!("CONNECT 127.0.0.1:{site} HTTP/1.1\r\nHost: x\r\n\r\n");
        stream.write_all(connect.as_bytes()).await.unwrap();
        let text = finish(stream).await;
        assert!(text.starts_with("HTTP/1.1 200"), "{text}");
        assert!(text.contains("direct"), "{text}");

        let mut stream = TcpStream::connect(("127.0.0.1", http)).await.unwrap();
        let get = format!(
            "GET http://localhost:{site}/page?q=1 HTTP/1.1\r\nHost: localhost\r\nProxy-Connection: keep-alive\r\n\r\n"
        );
        stream.write_all(get.as_bytes()).await.unwrap();
        let text = read_all(stream).await;
        assert!(text.contains("GET /page?q=1 HTTP/1.1\r\n"), "{text}");
        assert!(text.contains("Connection: close\r\n"), "{text}");
        assert!(!text.contains("Proxy-Connection"), "{text}");

        // A destination that refuses: the SOCKS5 reply says so.
        let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let refused = closed.local_addr().unwrap().port();
        drop(closed);
        let (_, codes) = socks_connect(socks, refused).await;
        assert_eq!(codes, [0, 5]);
    }

    #[tokio::test]
    async fn the_direct_fallback_refuses_what_is_not_public_and_names_it() {
        let site = banner_server("direct\r\n").await;
        let active = Arc::new(AtomicBool::new(true));
        let none: Upstream = Arc::new(|| None);
        let socks = gate_full(
            Kind::Socks5,
            none.clone(),
            active.clone(),
            watch::channel(0).1,
            direct::PUBLIC,
        )
        .await;
        let (_, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 2], "connection not allowed by ruleset");

        let http = gate_full(
            Kind::Http,
            none,
            active,
            watch::channel(0).1,
            direct::PUBLIC,
        )
        .await;
        let mut stream = TcpStream::connect(("127.0.0.1", http)).await.unwrap();
        let connect = format!("CONNECT 10.1.2.3:{site} HTTP/1.1\r\n\r\n");
        stream.write_all(connect.as_bytes()).await.unwrap();
        let text = read_all(stream).await;
        assert!(text.starts_with("HTTP/1.1 403"), "{text}");
        assert!(
            text.contains(&format!("10.1.2.3:{site} is not a public address")),
            "{text}"
        );
    }

    #[tokio::test]
    async fn a_direct_connection_is_cut_when_the_route_comes_back() {
        // A destination that answers and then keeps the connection open.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    stream.write_all(b"hello").await.unwrap();
                    let mut sink = Vec::new();
                    let _ = stream.read_to_end(&mut sink).await;
                });
            }
        });
        let (recoveries, recovery) = watch::channel(0u64);
        let socks = gate_full(
            Kind::Socks5,
            Arc::new(|| None),
            Arc::new(AtomicBool::new(true)),
            recovery,
            |_| true,
        )
        .await;
        let (mut stream, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 0]);
        let mut hello = [0u8; 5];
        stream.read_exact(&mut hello).await.unwrap();
        recoveries.send_modify(|n| *n += 1);
        let mut rest = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest))
            .await
            .expect("cut when the route came back");
        assert!(read.is_ok_and(|n| n == 0) || rest.is_empty());
    }

    /// A destination that answers `hello` and keeps the connection open.
    async fn holding_site() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    stream.write_all(b"hello").await.unwrap();
                    let mut sink = Vec::new();
                    let _ = stream.read_to_end(&mut sink).await;
                });
            }
        });
        site
    }

    /// Whether `stream` is cut within five seconds: the site never closes it, so only the gate
    /// can.
    async fn cut(mut stream: TcpStream) -> bool {
        let mut rest = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest))
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn a_recovery_between_the_decision_and_the_connections_task_still_cuts_it() {
        let (recoveries, recovery) = watch::channel(0u64);
        let recoveries = Arc::new(recoveries);
        // The route comes up just as the gate reads it down: after the decision, before the
        // connection's task has run.
        let raise = recoveries.clone();
        let upstream: Upstream = Arc::new(move || {
            raise.send_modify(|n| *n += 1);
            None
        });
        let socks = gate_full(
            Kind::Socks5,
            upstream,
            Arc::new(AtomicBool::new(true)),
            recovery,
            |_| true,
        )
        .await;
        let mut stream = TcpStream::connect(("127.0.0.1", socks)).await.unwrap();
        let _ = stream.write_all(&[5, 1, 0]).await;
        assert!(cut(stream).await, "cut by the recovery it raced");
    }

    #[tokio::test]
    async fn stopping_a_fallback_gate_cuts_every_connection_it_serves() {
        let site = holding_site().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socks = listener.local_addr().unwrap().port();
        let serving = tokio::spawn(serve(
            listener,
            Kind::Socks5,
            Arc::new(|| None),
            Arc::new(AtomicBool::new(true)),
            watch::channel(0).1,
            |_| true,
        ));
        let (stream, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 0]);
        // Its route is removed: the reconcile stops the gate's task.
        serving.abort();
        assert!(
            cut(stream).await,
            "the direct connection ended with its gate"
        );
    }

    #[tokio::test]
    async fn a_route_without_a_daemon_is_down() {
        let site = banner_server("direct\r\n").await;
        let socks = gate(Kind::Socks5, Arc::new(|| None)).await;
        let (stream, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 0]);
        assert!(finish(stream).await.starts_with("direct"));
    }

    #[tokio::test]
    async fn a_bound_gate_no_worker_uses_with_direct_refuses() {
        let site = banner_server("direct\r\n").await;
        let active = Arc::new(AtomicBool::new(false));
        let socks = gate_with(Kind::Socks5, Arc::new(|| None), active.clone()).await;
        let mut stream = TcpStream::connect(("127.0.0.1", socks)).await.unwrap();
        let _ = stream.write_all(&[5, 1, 0]).await;
        assert_eq!(
            read_all(stream).await,
            "",
            "refused: closed without a reply"
        );

        active.store(true, Ordering::SeqCst);
        let (stream, codes) = socks_connect(socks, site).await;
        assert_eq!(codes, [0, 0]);
        assert!(finish(stream).await.starts_with("direct"));
    }
}
