//! The outer launcher's half of dynamic forwards ([`crate::dynamic`]): the table of forwards by
//! index, which the thread reading the channel routes connections by, and the thread that reads
//! the caller's requests and does them one at a time.
//!
//! An add takes a free index, tells the inner launcher, and waits: the inner binds, answers,
//! and only then accepts. A remove tells the inner, which stops and closes the port's listeners
//! and passes across every connection they accepted, then answers. The thread reading the
//! channel writes the caller's reply when the answer comes, in the order it read the channel,
//! so the reply follows every connection the inner sent before it and precedes every one after.

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::channel::{self, Control};
use crate::dynamic::{self, ForwardError, OP_ADD, OP_REMOVE, Request, encode_reply, from_status};
use crate::handoff::{receive_message, send_plain};
use crate::spec::{MAX_FORWARDS, Target};

/// The forwards by index: port and target, the static ones first.
pub struct Table {
    slots: Vec<Option<(u16, Target)>>,
    statics: usize,
}

impl Table {
    pub fn new(statics: impl IntoIterator<Item = (u16, Target)>) -> Self {
        let mut slots: Vec<Option<(u16, Target)>> = statics.into_iter().map(Some).collect();
        let statics = slots.len();
        slots.resize(MAX_FORWARDS.max(statics), None);
        Self { slots, statics }
    }

    /// Where a connection accepted for the forward at `index` goes.
    pub fn route(&self, index: u8) -> Option<(u16, Target)> {
        self.slots.get(usize::from(index)).cloned().flatten()
    }

    fn find(&self, port: u16) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|(p, _)| *p == port))
    }
}

/// The request the inner launcher is doing, and whom to tell.
pub struct Pending {
    request_id: u64,
    control: Control,
}

/// What both threads share.
#[derive(Clone)]
pub struct Shared {
    pub table: Arc<Mutex<Table>>,
    pub pending: Arc<Mutex<Option<Pending>>>,
    /// The caller's socket ([`crate::NetnsSpec::dynamic_forwards`]).
    pub target: Option<RawFd>,
}

impl Shared {
    /// On the thread reading the channel: the inner's answer to `control`. Updates the table,
    /// writes the caller's reply, and lets the request thread go on.
    pub fn answered(&self, control: Control, status: u8, done: &Sender<()>) {
        let Some(pending) = self
            .pending
            .lock()
            .unwrap()
            .take_if(|p| p.control == control)
        else {
            return;
        };
        let result = from_status(status).unwrap_or(Err(ForwardError::SetupFailed));
        let index = usize::from(control.index);
        if control.op == OP_REMOVE || result.is_err() {
            let mut table = self.table.lock().unwrap();
            if table.slots[index]
                .as_ref()
                .is_some_and(|(p, _)| *p == control.port)
            {
                table.slots[index] = None;
            }
        }
        if let Some(target) = self.target {
            let _ = send_plain(
                target,
                &encode_reply(pending.request_id, control.port, result),
            );
        }
        let _ = done.send(());
    }
}

/// Reads the caller's requests on `target` until `wake` is readable or the caller's end
/// closes, and does each in turn: answered at once when it needs nothing of the namespace,
/// else sent to the inner over `channel` and waited for.
pub fn serve(shared: &Shared, channel: &OwnedFd, wake: &OwnedFd, done: &Receiver<()>) {
    let Some(target) = shared.target else {
        return;
    };
    // SAFETY: the caller keeps `target` open while `run` runs, and `run` joins this thread
    // before it returns.
    let from = unsafe { BorrowedFd::borrow_raw(target) };
    let reply = |request: &Request, result| {
        let _ = send_plain(
            target,
            &encode_reply(request.request_id, request.inner_port, result),
        );
    };
    loop {
        let mut ready = [
            libc::pollfd {
                fd: target,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: poll(2) on two descriptors held while it runs.
        if unsafe { libc::poll(ready.as_mut_ptr(), 2, -1) } < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        if ready[1].revents != 0 {
            return;
        }
        let mut data = [0u8; 16];
        let Ok(received) = receive_message(from, &mut data) else {
            return;
        };
        if received.len == 0 && received.fds.is_empty() {
            return;
        }
        let Some(request) = (!received.truncated)
            .then(|| dynamic::decode_request(&data[..received.len]))
            .flatten()
        else {
            continue;
        };
        if request.inner_port == 0 {
            reply(&request, Err(ForwardError::InvalidPort));
            continue;
        }
        let index = {
            let mut table = shared.table.lock().unwrap();
            let found = table.find(request.inner_port);
            match (request.op, found) {
                (OP_ADD, Some(_)) => Err(Err(ForwardError::AlreadyExists)),
                (OP_ADD, None) => match table.slots.iter().position(Option::is_none) {
                    Some(free) => {
                        table.slots[free] = Some((request.inner_port, Target::Fd(target)));
                        Ok(free)
                    }
                    None => Err(Err(ForwardError::Capacity)),
                },
                (_, None) => Err(Ok(())),
                (_, Some(at)) if at < table.statics => Err(Err(ForwardError::InvalidPort)),
                (_, Some(at)) => Ok(at),
            }
        };
        let index = match index {
            Ok(index) => index,
            Err(result) => {
                reply(&request, result);
                continue;
            }
        };
        let control = Control {
            op: request.op,
            index: index as u8,
            port: request.inner_port,
        };
        *shared.pending.lock().unwrap() = Some(Pending {
            request_id: request.request_id,
            control,
        });
        let sent = channel::send_control(
            // SAFETY: `channel` is borrowed for the call.
            unsafe { BorrowedFd::borrow_raw(channel.as_raw_fd()) },
            control,
        );
        if sent.is_err() || done.recv().is_err() {
            // The namespace is gone: nothing more will be done.
            if shared.pending.lock().unwrap().take().is_some() {
                if request.op == OP_ADD {
                    shared.table.lock().unwrap().slots[index] = None;
                }
                reply(&request, Err(ForwardError::SetupFailed));
            }
            return;
        }
    }
}

/// A pipe whose write end wakes [`serve`] to end it.
pub fn wake_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors, owned from here on.
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])))
    }
}
