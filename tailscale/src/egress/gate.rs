//! A route's gate: the loopback port callers use. It forwards to the route's daemon only while
//! the route is up, and cuts what it forwarded when the route goes down.
//!
//! Three things keep it closed when it must be:
//! - A pass over the routes opens it only on what it read, and only for a lease: if passes stop
//!   (the loop is stuck or gone), the gate closes by itself.
//! - A watch on the daemon's IPN bus closes it the moment the node leaves `Running` or its exit
//!   node changes. tailscaled says so before it drops its routes, after which its proxy would
//!   dial directly; waiting for the next pass would leave that open for seconds.
//! - Each close by the watch is counted, so a pass that read the daemon before the change cannot
//!   open the gate again on what it read.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UnixStream};
use tokio::sync::watch;
use tokio::time::Instant;

/// `ipn.Running`.
const RUNNING: i64 = 6;
/// `NotifyInitialState | NotifyInitialPrefs`: the first message carries the state and prefs.
const MASK: u32 = 2 | 4;

/// How long an up verdict holds the gate open unless a pass renews it.
pub fn lease(check_seconds: u64) -> Duration {
    Duration::from_secs(60 + 4 * check_seconds)
}

pub struct Gate {
    /// Open until this instant; `None` is closed.
    open: watch::Sender<Option<Instant>>,
    /// How many times the bus watch has closed the gate.
    closes: AtomicU64,
    /// The bus watch is connected and the node is running.
    running: AtomicBool,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            open: watch::channel(None).0,
            closes: AtomicU64::new(0),
            running: AtomicBool::new(false),
        })
    }

    /// Taken before a pass reads the daemon; see [`Gate::may_open`].
    pub fn epoch(&self) -> u64 {
        self.closes.load(Ordering::SeqCst)
    }

    /// Whether a pass that took `epoch` before reading the daemon may open the gate: the bus
    /// watch says the node runs, and has closed nothing since.
    pub fn may_open(&self, epoch: u64) -> bool {
        self.running.load(Ordering::SeqCst) && self.epoch() == epoch
    }

    /// Opens the gate for `lease`, or closes it.
    pub fn set(&self, up: bool, lease: Duration) {
        self.open.send_replace(up.then(|| Instant::now() + lease));
    }

    /// Closes the gate, and keeps any pass under way from opening it again.
    pub fn close(&self) {
        self.closes.fetch_add(1, Ordering::SeqCst);
        self.open.send_replace(None);
    }
}

fn is_open(until: &Option<Instant>) -> bool {
    until.is_some_and(|until| Instant::now() < until)
}

/// Resolves once the gate is closed, its lease runs out, or the gate is gone.
async fn closed(mut open: watch::Receiver<Option<Instant>>) {
    loop {
        let until = *open.borrow_and_update();
        let Some(until) = until.filter(|_| is_open(&until)) else {
            return;
        };
        tokio::select! {
            changed = open.changed() => if changed.is_err() { return },
            _ = tokio::time::sleep_until(until) => {}
        }
    }
}

/// Forwards each connection to the daemon's own proxy while the gate is open; refuses it
/// otherwise, and cuts it when the gate closes.
pub async fn serve(listener: TcpListener, inner_port: u16, gate: Arc<Gate>) {
    loop {
        let mut client = match listener.accept().await {
            Ok((client, _)) => client,
            Err(error) => {
                // Out of file descriptors and the like: wait instead of spinning.
                tracing::warn!(%error, "an egress gate could not accept a connection");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let open = gate.open.subscribe();
        if !is_open(&open.borrow()) {
            drop(client);
            continue;
        }
        tokio::spawn(async move {
            if let Ok(mut inner) = TcpStream::connect(("127.0.0.1", inner_port)).await {
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut client, &mut inner) => {}
                    // Both ends close here.
                    _ = closed(open) => {}
                }
            }
        });
    }
}

/// Follows the daemon's IPN bus at `socket` for as long as the route runs. While it cannot,
/// the node counts as not running.
pub async fn watch_bus(socket: PathBuf, gate: Arc<Gate>) {
    loop {
        if let Err(error) = follow(&socket, &gate).await {
            tracing::debug!(%error, socket = %socket.display(), "egress route's bus watch stopped");
        }
        if gate.running.swap(false, Ordering::SeqCst) {
            gate.close();
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn follow(socket: &std::path::Path, gate: &Gate) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket)
        .await
        .map_err(|e| e.to_string())?;
    let request = format!(
        "GET /localapi/v0/watch-ipn-bus?mask={MASK} HTTP/1.0\r\nHost: local-tailscaled.sock\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut lines = BufReader::new(stream).lines();
    let status = lines
        .next_line()
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("the bus answered `{status}`"));
    }
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        if line.trim().is_empty() {
            break;
        }
    }
    let mut exit_node: Option<String> = None;
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        let Ok(notify) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(state) = notify.get("State").and_then(Value::as_i64) {
            let running = state == RUNNING;
            if gate.running.swap(running, Ordering::SeqCst) && !running {
                gate.close();
            }
        }
        if let Some(prefs) = notify.get("Prefs").filter(|p| p.is_object()) {
            let id = prefs
                .get("ExitNodeID")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if exit_node.as_ref().is_some_and(|seen| *seen != id) {
                gate.close();
            }
            exit_node = Some(id);
        }
    }
    Err("the daemon closed its bus".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_unrenewed_lease_closes_the_gate() {
        let gate = Gate::new();
        gate.set(true, Duration::from_millis(50));
        let open = gate.open.subscribe();
        assert!(is_open(&open.borrow()));
        tokio::time::timeout(Duration::from_secs(2), closed(open))
            .await
            .expect("closed when the lease ran out");
    }

    #[tokio::test]
    async fn a_close_by_the_bus_stops_a_pass_from_opening_the_gate() {
        let gate = Gate::new();
        gate.running.store(true, Ordering::SeqCst);
        let epoch = gate.epoch();
        assert!(gate.may_open(epoch));
        gate.close();
        assert!(!gate.may_open(epoch), "what that pass read may be stale");
        assert!(gate.may_open(gate.epoch()));
    }
}
