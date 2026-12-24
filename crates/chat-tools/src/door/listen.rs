//! Where the listener comes from: one the worker was started with, else its own.

use std::fs;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};

/// Names the number of an open file: a socket that already listens on 127.0.0.1.
pub const LISTEN_FD: &str = "III_CHAT_TOOLS_LISTEN_FD";

/// Never on another address than 127.0.0.1.
#[derive(Debug)]
pub enum Listen {
    /// The socket the worker was started with.
    Given(TcpListener),
    /// It was started with something else. It then listens nowhere: whoever set
    /// it up expects the agents there.
    Wrong(String),
    /// Its own, on a port the system picks, and on the same one after a restart
    /// if this file remembers it: agents that run on know that one.
    Own(Option<PathBuf>),
}

impl Listen {
    /// The socket [`LISTEN_FD`] names, or its own. No program this process starts
    /// inherits the socket or the variable.
    ///
    /// # Safety
    ///
    /// Only while no other thread runs: it changes the environment.
    pub unsafe fn from_environment() -> Self {
        let Some(number) = std::env::var_os(LISTEN_FD) else {
            return Self::Own(None);
        };
        // SAFETY: the caller's word.
        unsafe { std::env::remove_var(LISTEN_FD) };
        match number.to_str().and_then(|number| number.parse().ok()) {
            Some(number) => given(number).map_or_else(Self::Wrong, Self::Given),
            None => Self::Wrong("it is no number".into()),
        }
    }

    /// With its own listener: remember the port in `file`.
    pub fn remembered_in(self, file: PathBuf) -> Self {
        match self {
            Self::Own(_) => Self::Own(Some(file)),
            given => given,
        }
    }

    pub(super) fn listener(self) -> Result<TcpListener, String> {
        match self {
            Self::Given(listener) => Ok(listener),
            Self::Wrong(why) => Err(format!("{LISTEN_FD} names no listener to use: {why}")),
            Self::Own(file) => own(file.as_deref())
                .map_err(|error| format!("can't listen on {}: {error}", Ipv4Addr::LOCALHOST)),
        }
    }
}

fn own(file: Option<&Path>) -> std::io::Result<TcpListener> {
    let remembered = file
        .and_then(|file| fs::read_to_string(file).ok()?.trim().parse::<u16>().ok())
        .filter(|port| *port != 0);
    if let Some(port) = remembered {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            Ok(listener) => return Ok(listener),
            Err(error) => {
                tracing::warn!(port, %error, "the port of iii's tools is taken: agents that still run have no tools until they start again");
            }
        }
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    if let Some(file) = file {
        let port = listener.local_addr()?.port();
        let folder = file.parent().map_or(Ok(()), fs::create_dir_all);
        if let Err(error) = folder.and_then(|()| fs::write(file, port.to_string())) {
            tracing::warn!(%error, "the port of iii's tools can't be remembered: agents that outlive a restart lose them");
        }
    }
    Ok(listener)
}

#[cfg(unix)]
pub(super) fn given(number: i32) -> Result<TcpListener, String> {
    use std::os::fd::{BorrowedFd, FromRawFd as _, OwnedFd};

    if number <= 2 {
        return Err("it is one of the standard files".into());
    }
    // SAFETY: only asks for, and sets, a flag of whatever file has this number.
    let flags = unsafe { libc::fcntl(number, libc::F_GETFD) };
    if flags == -1 || unsafe { libc::fcntl(number, libc::F_SETFD, flags | libc::FD_CLOEXEC) } == -1
    {
        return Err("no file is open with this number".into());
    }
    if option(number, libc::SO_TYPE) != Some(libc::SOCK_STREAM) {
        return Err("it is no TCP socket".into());
    }
    if option(number, libc::SO_ACCEPTCONN) != Some(1) {
        return Err("it does not listen".into());
    }
    // SAFETY: it is open, as just seen, and nothing closes it here.
    let copy = unsafe { BorrowedFd::borrow_raw(number) }.try_clone_to_owned();
    let address = copy.and_then(|copy| TcpListener::from(copy).local_addr());
    match address {
        Ok(at) if at.ip() == Ipv4Addr::LOCALHOST && at.port() != 0 => {
            // SAFETY: it is open, and was opened for this worker alone.
            Ok(TcpListener::from(unsafe { OwnedFd::from_raw_fd(number) }))
        }
        _ => Err(format!("it is not on {}", Ipv4Addr::LOCALHOST)),
    }
}

#[cfg(unix)]
fn option(number: i32, name: libc::c_int) -> Option<libc::c_int> {
    let mut value: libc::c_int = 0;
    let mut size = size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: the size given is that of the buffer.
    let read = unsafe {
        libc::getsockopt(
            number,
            libc::SOL_SOCKET,
            name,
            (&raw mut value).cast(),
            &mut size,
        )
    };
    // macOS answers a yes with the option's own number.
    (read == 0).then(|| {
        if name == libc::SO_ACCEPTCONN {
            i32::from(value != 0)
        } else {
            value
        }
    })
}

#[cfg(not(unix))]
fn given(_: i32) -> Result<TcpListener, String> {
    Err("this system hands over no open files".into())
}
