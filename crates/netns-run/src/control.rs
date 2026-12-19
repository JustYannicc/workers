//! The outer launcher's half of dynamic forwards ([`crate::dynamic`]): the table of forwards by
//! index, which the thread reading the channel routes connections by, and the thread that reads
//! the caller's requests and does them one at a time.
//!
//! An add takes a free index, tells the inner launcher, and waits: the inner binds, answers,
//! and only then accepts. A remove tells the inner, which stops and closes the port's listeners
//! and passes across every connection they accepted, then answers. The thread reading the
//! channel writes the caller's reply when the answer comes, in the order it read the channel,
//! so the reply follows every connection the inner sent before it and precedes every one after.
//!
//! Every request is answered, or the caller's socket is shut down, so the caller reads its end
//! instead of waiting for a reply that will not come: when the inner's answer has not come within
//! [`CONTROL_WAIT`] (what the inner did is then unknown, so no reply could be true), when an
//! answer comes that no request waits for (one that came too late), and when a reply cannot be
//! written to the caller's socket. Nothing more crosses to the caller after that, connections
//! included; the namespace and its child run on.

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::channel::{self, Control};
use crate::dynamic::{self, ForwardError, OP_ADD, OP_REMOVE, Request, encode_reply, from_status};
use crate::handoff::{HANDOFF_WAIT, receive_message, send_plain};
use crate::spec::{MAX_FORWARDS, Target};

/// How long a request waits for the inner's answer: a remove waits for its listeners to pass
/// their last connections across, and each answer for room on the channel, each up to
/// [`HANDOFF_WAIT`].
pub const CONTROL_WAIT: Duration = Duration::from_secs(HANDOFF_WAIT.as_secs() * 3);

/// Shuts the caller's socket down, so its end reads as closed: a request whose answer is lost
/// is never left waiting.
fn close(target: RawFd) {
    // SAFETY: shutdown(2) on the caller's socket, which it keeps open while `run` runs.
    unsafe { libc::shutdown(target, libc::SHUT_RDWR) };
}

/// Writes `reply` to the caller, or shuts its socket down when it cannot.
fn reply_or_close(target: RawFd, reply: &[u8]) {
    if send_plain(target, reply).is_err() {
        close(target);
    }
}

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
            // An answer no request waits for came after its request gave up: what the inner
            // did is not what the caller was told, so the caller's socket is shut down.
            if let Some(target) = self.target {
                close(target);
            }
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
            reply_or_close(
                target,
                &encode_reply(pending.request_id, control.port, result),
            );
        }
        let _ = done.send(());
    }
}

/// Reads the caller's requests on `target` until `wake` is readable or the caller's end
/// closes, and does each in turn: answered at once when it needs nothing of the namespace,
/// else sent to the inner over `channel` and waited for, up to `wait` ([`CONTROL_WAIT`]); a
/// request not answered in that time shuts the caller's socket down and ends this.
pub fn serve(
    shared: &Shared,
    channel: &OwnedFd,
    wake: &OwnedFd,
    done: &Receiver<()>,
    wait: Duration,
) {
    let Some(target) = shared.target else {
        return;
    };
    // SAFETY: the caller keeps `target` open while `run` runs, and `run` joins this thread
    // before it returns.
    let from = unsafe { BorrowedFd::borrow_raw(target) };
    let reply = |request: &Request, result| {
        reply_or_close(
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
        let waited = if sent.is_err() {
            Err(RecvTimeoutError::Disconnected)
        } else {
            done.recv_timeout(wait)
        };
        match waited {
            Ok(()) => {}
            // The namespace is gone: nothing more will be done.
            Err(RecvTimeoutError::Disconnected) => {
                if shared.pending.lock().unwrap().take().is_some() {
                    if request.op == OP_ADD {
                        shared.table.lock().unwrap().slots[index] = None;
                    }
                    reply(&request, Err(ForwardError::SetupFailed));
                }
                return;
            }
            // No answer in time: whether the inner did it is unknown, so no reply is true. The
            // request is given up (an answer that still comes finds none, and closes too), its
            // index kept from reuse, and the caller's socket shut down.
            Err(RecvTimeoutError::Timeout) => {
                if shared.pending.lock().unwrap().take().is_some() {
                    close(target);
                    return;
                }
                // Answered just as the wait ran out: the reply was written.
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dynamic::{Handed, add_forward, receive_handoff};
    use std::os::fd::AsFd;

    /// A caller's pair, the channel's two ends, and the shared state serving them.
    struct Rig {
        caller: OwnedFd,
        _target: OwnedFd,
        outer: OwnedFd,
        inner: OwnedFd,
        shared: Shared,
    }

    fn rig() -> Rig {
        let (target, caller) = crate::handoff_pair().unwrap();
        let (outer, inner) = channel::pair().unwrap();
        let shared = Shared {
            table: Arc::new(Mutex::new(Table::new([]))),
            pending: Arc::new(Mutex::new(None)),
            target: Some(target.as_raw_fd()),
        };
        Rig {
            caller,
            _target: target,
            outer,
            inner,
            shared,
        }
    }

    /// The control the inner end receives.
    fn control_received(inner: &OwnedFd) -> Control {
        let mut data = [0u8; 16];
        let received = receive_message(inner.as_fd(), &mut data).unwrap();
        channel::decode_control(&data[..received.len]).unwrap()
    }

    #[test]
    fn a_request_the_inner_never_answers_shuts_the_callers_socket_down() {
        let rig = rig();
        let (_wake, wake_read) = {
            let (read, write) = wake_pipe().unwrap();
            (write, read)
        };
        let (_done, done_wait) = std::sync::mpsc::channel::<()>();
        add_forward(rig.caller.as_fd(), 7, 9000).unwrap();
        let started = std::time::Instant::now();
        let (shared, outer) = (rig.shared.clone(), rig.outer);
        let serving = std::thread::spawn(move || {
            serve(
                &shared,
                &outer,
                &wake_read,
                &done_wait,
                Duration::from_millis(300),
            );
        });
        assert_eq!(control_received(&rig.inner).port, 9000);
        // Nothing answers: the caller reads the end of its socket, not a reply.
        assert!(matches!(receive_handoff(rig.caller.as_fd()), Ok(None)));
        assert!(started.elapsed() >= Duration::from_millis(300));
        serving.join().unwrap();
        assert!(rig.shared.pending.lock().unwrap().is_none());
    }

    #[test]
    fn an_answer_no_request_waits_for_shuts_the_callers_socket_down() {
        let rig = rig();
        let (done, _done_wait) = std::sync::mpsc::channel::<()>();
        let late = Control {
            op: OP_ADD,
            index: 0,
            port: 9000,
        };
        rig.shared.answered(late, 0, &done);
        assert!(matches!(receive_handoff(rig.caller.as_fd()), Ok(None)));
    }

    #[test]
    fn an_answer_in_time_is_replied() {
        let rig = rig();
        let (wake, wake_read) = {
            let (read, write) = wake_pipe().unwrap();
            (write, read)
        };
        let (done, done_wait) = std::sync::mpsc::channel::<()>();
        add_forward(rig.caller.as_fd(), 8, 9001).unwrap();
        let (shared, outer) = (rig.shared.clone(), rig.outer);
        let serving = std::thread::spawn(move || {
            serve(&shared, &outer, &wake_read, &done_wait, CONTROL_WAIT);
        });
        let control = control_received(&rig.inner);
        rig.shared.answered(control, 0, &done);
        match receive_handoff(rig.caller.as_fd()).unwrap() {
            Some(Handed::Reply {
                request_id,
                inner_port,
                result,
            }) => assert_eq!((request_id, inner_port, result), (8, 9001, Ok(()))),
            _ => panic!("a reply"),
        }
        // SAFETY: write(2) of one byte to a pipe this owns.
        unsafe { libc::write(wake.as_raw_fd(), [1u8].as_ptr().cast(), 1) };
        serving.join().unwrap();
    }
}
