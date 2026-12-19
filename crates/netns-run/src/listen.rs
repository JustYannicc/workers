//! The inner launcher's listeners: one accept loop per listening socket, each connection passed
//! across the channel with its forward's index; and the outer launcher's controls, which add a
//! forward (bound and registered before the answer, accepted only after it) or remove one
//! (stopped and closed, with every connection it accepted passed across, before the answer).

use std::collections::HashMap;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::unix::AsyncFd;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::channel::{self, Control};
use crate::dynamic::{ForwardError, OP_ADD, OP_REMOVE, status_byte};
use crate::handoff::{HANDOFF_WAIT, receive_now, send_now};

/// The channel, registered for both directions.
pub type Channel = Arc<AsyncFd<Arc<OwnedFd>>>;

/// Sends with `send` once the channel has room, waiting up to [`HANDOFF_WAIT`] without holding
/// the other listeners or the reaping up.
async fn send_when_ready(
    channel: &Channel,
    send: impl Fn(&OwnedFd) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let wait = async {
        loop {
            let mut ready = channel.writable().await?;
            if let Ok(sent) = ready.try_io(|fd| send(fd.get_ref())) {
                return sent;
            }
        }
    };
    tokio::time::timeout(HANDOFF_WAIT, wait)
        .await
        .unwrap_or_else(|_| Err(std::io::ErrorKind::WouldBlock.into()))
}

/// One accept loop, and how to stop it.
struct Running {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// Accepts on `listener` and passes each connection across, until told to stop. A connection
/// being passed across when the stop comes is passed across first; the listener closes as the
/// loop ends.
async fn accept_loop(
    listener: TcpListener,
    index: u8,
    channel: Channel,
    mut stop: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => return,
            accepted = listener.accept() => match accepted {
                Ok((connection, _)) => {
                    if let Ok(connection) = connection.into_std() {
                        let _ = send_when_ready(&channel, |fd| {
                            channel::send_connection(fd.as_fd(), index, connection.as_fd())
                        })
                        .await;
                    }
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            },
        }
    }
}

/// The listeners by forward index.
pub struct Listeners {
    channel: Channel,
    by_index: HashMap<u8, Vec<Running>>,
}

impl Listeners {
    pub fn new(channel: Channel) -> Self {
        Self {
            channel,
            by_index: HashMap::new(),
        }
    }

    /// Starts accepting on `listeners`, already registered, for the forward at `index`.
    fn start(&mut self, index: u8, listeners: Vec<TcpListener>) {
        for listener in listeners {
            let (stop, stopped) = oneshot::channel();
            let task = tokio::spawn(accept_loop(listener, index, self.channel.clone(), stopped));
            self.by_index
                .entry(index)
                .or_default()
                .push(Running { stop, task });
        }
    }

    /// Registers and starts the static forwards' listeners, bound before the child started.
    pub fn start_static(&mut self, listeners: Vec<(u8, std::net::TcpListener)>) {
        for (index, listener) in listeners {
            if let Ok(listener) = TcpListener::from_std(listener) {
                self.start(index, vec![listener]);
            }
        }
    }

    /// Binds `127.0.0.1:port`, and `[::1]:port` where it can, and registers them.
    fn bind(port: u16) -> std::io::Result<Vec<TcpListener>> {
        let v4 = std::net::TcpListener::bind(("127.0.0.1", port))?;
        let mut bound = vec![v4];
        if let Ok(v6) = std::net::TcpListener::bind(("::1", port)) {
            bound.push(v6);
        }
        let mut registered = Vec::new();
        for listener in bound {
            listener.set_nonblocking(true)?;
            registered.push(TcpListener::from_std(listener)?);
        }
        Ok(registered)
    }

    /// Does one control and answers it.
    async fn control(&mut self, control: Control) {
        let result = match control.op {
            OP_ADD if self.by_index.contains_key(&control.index) => {
                Err(ForwardError::AlreadyExists)
            }
            OP_ADD => match Self::bind(control.port) {
                // Answered before anything is accepted, so nothing of this port crosses
                // before its answer. An answer that cannot be sent leaves the port closed, and
                // says so; should that not cross either, the outer launcher gives the request
                // up after its wait and shuts the caller's socket down.
                Ok(listeners) => {
                    if self.answer(control, Ok(())).await.is_ok() {
                        self.start(control.index, listeners);
                        return;
                    }
                    drop(listeners);
                    Err(ForwardError::SetupFailed)
                }
                Err(_) => Err(ForwardError::SetupFailed),
            },
            OP_REMOVE => {
                for running in self.by_index.remove(&control.index).unwrap_or_default() {
                    let _ = running.stop.send(());
                    let _ = running.task.await;
                }
                Ok(())
            }
            _ => return,
        };
        let _ = self.answer(control, result).await;
    }

    async fn answer(
        &self,
        control: Control,
        result: Result<(), ForwardError>,
    ) -> std::io::Result<()> {
        let frame = channel::answer_frame(control, status_byte(result));
        send_when_ready(&self.channel, |fd| {
            use std::os::fd::AsRawFd;
            send_now(fd.as_raw_fd(), &frame)
        })
        .await
    }

    /// Reads the outer launcher's controls and does each in turn, until the channel closes.
    pub async fn serve_controls(mut self) {
        let mut data = [0u8; 16];
        loop {
            let Ok(mut ready) = self.channel.readable().await else {
                return;
            };
            let received = match ready.try_io(|fd| receive_now(fd.get_ref().as_fd(), &mut data)) {
                Ok(Ok(received)) => received,
                Ok(Err(_)) => return,
                Err(_would_block) => continue,
            };
            if received.len == 0 && received.fds.is_empty() {
                return;
            }
            if received.truncated || !received.fds.is_empty() {
                continue;
            }
            if let Some(control) = channel::decode_control(&data[..received.len]) {
                self.control(control).await;
            }
        }
    }
}
