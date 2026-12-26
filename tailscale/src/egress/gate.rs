//! A route's gate: the loopback port callers use. It forwards to the route's daemon only while
//! the route is up, and cuts what it forwarded when the route goes down.
//!
//! Three things keep it closed when it must be:
//! - A pass over the routes opens it only on what it read, and only for a lease: if passes stop
//!   (the loop is stuck or gone), the gate closes by itself.
//! - A watch on the daemon's IPN bus closes it as soon as the node leaves `Running` or its exit
//!   node changes, instead of at the next pass. A node that leaves `Running` clears its routes,
//!   and then the daemon's proxy dials directly; tailscaled reports that just before it
//!   reconfigures, so what remains is the time the report takes to reach the worker, about a
//!   millisecond. (While an exit node is set, tailscaled keeps routes that drop what it cannot
//!   send; the watch also closes the gate when the exit node loses its routes or a peer is
//!   removed, so a route that cannot work reports down at once.)
//! - Each close by the watch is counted, and a pass opens the gate only if none happened since
//!   it began reading the daemon, checked and opened in one step.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::Instant;

use super::connect;
use super::fallback::Kind;

/// `ipn.Running`.
const RUNNING: i64 = 6;
/// `NotifyInitialState | NotifyInitialPrefs`: the first message carries the state and prefs;
/// `NotifyNoNetMap`: no network maps, which on a big tailnet could make the watch lag and be cut;
/// `NotifyPeerChanges | NotifyPeerPatches`: peers replaced or removed, with routine updates
/// (online, endpoints) kept apart as patches this watch ignores.
const MASK: u32 = 2 | 4 | 1 << 13 | 1 << 12 | 1 << 15;

/// Whether a peer, as the bus sends it, still carries the routes an exit node needs. Without
/// them the daemon has no route for the traffic and its proxy dials directly.
fn offers_exit(node: &Value) -> bool {
    let allowed: Vec<&str> = node
        .get("AllowedIPs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    allowed.contains(&"0.0.0.0/0") && allowed.contains(&"::/0")
}

/// How long an up verdict holds the gate open unless a pass renews it: long enough for a pass
/// over `routes` routes each slow to answer, short enough that a loop that stopped closes it.
pub fn lease(check_seconds: u64, routes: usize) -> Duration {
    Duration::from_secs(60 + 4 * check_seconds + 60 * routes as u64)
}

pub struct Gate {
    /// Open until this instant; `None` is closed.
    open: watch::Sender<Option<Instant>>,
    /// How many times the bus watch has closed the gate.
    closes: AtomicU64,
    /// The bus watch is connected and the node is running.
    running: AtomicBool,
    /// The route's count of recoveries, raised each time this gate goes from closed (shut, or its
    /// lease run out) to open: the route's fallback gates cut what they sent straight out
    /// while it was closed.
    recoveries: Arc<watch::Sender<u64>>,
}

impl Gate {
    #[cfg(test)]
    pub fn new() -> Arc<Self> {
        Self::counting(Arc::new(watch::channel(0).0))
    }

    /// A gate that raises `recoveries` each time it opens.
    pub fn counting(recoveries: Arc<watch::Sender<u64>>) -> Arc<Self> {
        Arc::new(Self {
            open: watch::channel(None).0,
            closes: AtomicU64::new(0),
            running: AtomicBool::new(false),
            recoveries,
        })
    }

    /// Taken before a pass reads the daemon; see [`Gate::may_open`].
    pub fn epoch(&self) -> u64 {
        self.closes.load(Ordering::SeqCst)
    }

    /// Whether the bus watch follows the daemon and says its node runs.
    pub fn watching(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Opens the gate for `lease` for a pass that took `epoch` before reading the daemon, if
    /// the bus watch says the node runs and has closed nothing since. The check and the opening
    /// happen under the gate's lock, which [`Gate::close`] takes too.
    /// A gate that was closed, whether shut, closed by the bus watch or past its lease, counts
    /// a recovery as it opens; a renewal does not.
    pub fn open_if(&self, epoch: u64, lease: Duration) -> bool {
        self.open.send_if_modified(|open| {
            if self.running.load(Ordering::SeqCst) && self.epoch() == epoch {
                if !is_open(open) {
                    self.recoveries.send_modify(|n| *n += 1);
                }
                *open = Some(Instant::now() + lease);
                true
            } else {
                false
            }
        })
    }

    /// Closes the gate after a pass found the route down.
    pub fn shut(&self) {
        self.open.send_replace(None);
    }

    /// Follows whether the gate is open, for a connection that must be cut when it closes.
    pub(super) fn subscribe(&self) -> watch::Receiver<Option<Instant>> {
        self.open.subscribe()
    }

    /// Whether the gate is open now.
    pub fn is_open(&self) -> bool {
        is_open(&self.open.borrow())
    }

    /// Closes the gate, and keeps any pass under way from opening it again.
    pub fn close(&self) {
        self.open.send_modify(|open| {
            self.closes.fetch_add(1, Ordering::SeqCst);
            *open = None;
        });
    }
}

pub(super) fn is_open(until: &Option<Instant>) -> bool {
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

/// Where a connection to a route's port goes: whether the route's gate is open, and the daemon's
/// own proxy port behind it. `None` while the route has no daemon.
pub type Upstream = Arc<dyn Fn() -> Option<(watch::Receiver<Option<Instant>>, u16)> + Send + Sync>;

/// Forwards each connection to the daemon's own proxy while the route's gate is open; refuses
/// it otherwise (no daemon yet, or the route down), and cuts it when the gate closes. The
/// listener is bound as soon as the route is defined, so the port is the worker's before the
/// route ever comes up.
pub async fn serve(listener: TcpListener, kind: Kind, upstream: Upstream) {
    // Every connection it passes on is its own task's: when this one is stopped (its route
    // removed, its port changed), they all end with it.
    let mut connections = tokio::task::JoinSet::new();
    loop {
        while connections.try_join_next().is_some() {}
        let client = match listener.accept().await {
            Ok((client, _)) => client,
            Err(error) => {
                // Out of file descriptors and the like: wait instead of spinning.
                tracing::warn!(%error, "an egress gate could not accept a connection");
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let Some((open, inner_port)) = upstream().filter(|(open, _)| is_open(&open.borrow()))
        else {
            drop(client);
            continue;
        };
        connections.spawn(forward(client, kind, inner_port, open));
    }
}

/// Passes one connection on to the daemon's proxy at `inner_port` while `open` says the gate is
/// open, and cuts it when the gate closes. A SOCKS5 connection the daemon leaves unanswered gets a
/// second one ([`connect::carry`]).
pub(super) async fn forward(
    client: TcpStream,
    kind: Kind,
    inner_port: u16,
    open: watch::Receiver<Option<Instant>>,
) {
    let still = open.clone();
    let carried = async move {
        match kind {
            Kind::Socks5 => {
                let open = || is_open(&still.borrow());
                connect::carry(client, inner_port, connect::SECOND_AFTER, open).await
            }
            Kind::Http => pipe(client, inner_port, &still).await,
        }
    };
    tokio::select! {
        // A close wins over bytes waiting to be passed on.
        biased;
        _ = closed(open) => {}
        _ = carried => {}
    }
}

/// Passes `client` on as it comes.
async fn pipe(
    mut client: TcpStream,
    inner_port: u16,
    open: &watch::Receiver<Option<Instant>>,
) -> std::io::Result<()> {
    let mut inner = TcpStream::connect(("127.0.0.1", inner_port)).await?;
    // Closed while connecting: nothing is passed on.
    if is_open(&open.borrow()) {
        tokio::io::copy_bidirectional(&mut client, &mut inner).await?;
    }
    Ok(())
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

/// The daemon's LocalAPI socket.
#[cfg(unix)]
async fn connect(socket: &std::path::Path) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(socket).await
}

/// Off Unix there is no socket to follow, so the node never counts as running and the gate
/// stays closed.
#[cfg(not(unix))]
async fn connect(_socket: &std::path::Path) -> std::io::Result<TcpStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "following a route daemon's bus needs a Unix socket",
    ))
}

async fn follow(socket: &std::path::Path, gate: &Gate) -> Result<(), String> {
    let mut stream = connect(socket).await.map_err(|e| e.to_string())?;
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
    // A pass that read the daemon before this watch began cannot open the gate on that.
    gate.close();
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
        // The exit node in use stopped offering its routes (unapproved, turned off, expired).
        let exit = exit_node.as_deref().unwrap_or_default();
        if !exit.is_empty()
            && notify
                .get("PeersChanged")
                .and_then(Value::as_array)
                .is_some_and(|nodes| {
                    nodes.iter().any(|node| {
                        node.get("StableID").and_then(Value::as_str) == Some(exit)
                            && !offers_exit(node)
                    })
                })
        {
            gate.close();
        }
        // A removal names a peer by a number this watch cannot tie to the exit node: any removal
        // closes the gate, and the next pass opens it again if the exit node is still there.
        if notify
            .get("PeersRemoved")
            .and_then(Value::as_array)
            .is_some_and(|removed| !removed.is_empty())
        {
            gate.close();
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
        gate.running.store(true, Ordering::SeqCst);
        assert!(gate.open_if(gate.epoch(), Duration::from_millis(50)));
        let open = gate.open.subscribe();
        assert!(is_open(&open.borrow()));
        tokio::time::timeout(Duration::from_secs(2), closed(open))
            .await
            .expect("closed when the lease ran out");
    }

    #[tokio::test]
    async fn each_opening_of_a_closed_gate_counts_a_recovery_and_a_renewal_does_not() {
        let recoveries = Arc::new(watch::channel(0u64).0);
        let count = recoveries.subscribe();
        let gate = Gate::counting(recoveries);
        gate.running.store(true, Ordering::SeqCst);
        let lease = Duration::from_secs(60);
        assert!(gate.open_if(gate.epoch(), lease));
        assert_eq!(*count.borrow(), 1, "closed to open");
        assert!(gate.open_if(gate.epoch(), lease));
        assert_eq!(*count.borrow(), 1, "a renewal");
        // Closed by the bus watch, then opened by a pass.
        gate.close();
        assert!(gate.open_if(gate.epoch(), lease));
        assert_eq!(*count.borrow(), 2);
        // Shut by a pass that found the route down.
        gate.shut();
        assert!(gate.open_if(gate.epoch(), lease));
        assert_eq!(*count.borrow(), 3);
        // Its lease ran out while nothing renewed it, so it was closed meanwhile.
        assert!(gate.open_if(gate.epoch(), Duration::from_millis(1)));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!gate.is_open());
        assert!(gate.open_if(gate.epoch(), lease));
        assert_eq!(*count.borrow(), 4, "past its lease, then open");
    }

    #[tokio::test]
    async fn a_close_by_the_bus_stops_a_pass_from_opening_the_gate() {
        let gate = Gate::new();
        let lease = Duration::from_secs(60);
        assert!(
            !gate.open_if(gate.epoch(), lease),
            "not while the bus is not followed"
        );
        gate.running.store(true, Ordering::SeqCst);
        let epoch = gate.epoch();
        gate.close();
        assert!(
            !gate.open_if(epoch, lease),
            "what that pass read may be stale"
        );
        assert!(!gate.is_open());
        assert!(gate.open_if(gate.epoch(), lease));
        assert!(gate.is_open());
    }
}
