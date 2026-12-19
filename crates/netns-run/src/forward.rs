//! The forwards' targets outside: checked before anything starts, and each connection that
//! crosses connected to its target.

use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileTypeExt;

use tokio::net::{TcpStream, UnixStream};

use crate::spec::Target;

fn invalid(message: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message)
}

/// An int socket option of `fd`, or `None`.
pub fn socket_option(fd: RawFd, option: libc::c_int) -> Option<libc::c_int> {
    let mut value: libc::c_int = 0;
    let mut len = size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: getsockopt(2) writes an int into `value`.
    let done = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            option,
            (&raw mut value).cast(),
            &raw mut len,
        )
    };
    (done == 0).then_some(value)
}

/// Checks a target before anything starts: a Unix path is a socket now; a descriptor is an open
/// Unix socket above standard error, made close-on-exec so nothing this starts inherits it.
pub fn prepare(target: &Target) -> std::io::Result<()> {
    match target {
        Target::Unix(path) => {
            let kind = std::fs::metadata(path)
                .map_err(|error| invalid(format!("target unix:{}: {error}", path.display())))?
                .file_type();
            if !kind.is_socket() {
                return Err(invalid(format!(
                    "target unix:{}: not a socket",
                    path.display()
                )));
            }
        }
        Target::Fd(fd) => {
            let unix = *fd > 2 && socket_option(*fd, libc::SO_DOMAIN) == Some(libc::AF_UNIX);
            // SAFETY: fcntl(2) on a descriptor number, which fails on one that is not open.
            if !unix || unsafe { libc::fcntl(*fd, libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
                return Err(invalid(format!(
                    "target fd:{fd}: not an open Unix socket above standard error"
                )));
            }
        }
        Target::Tcp(_) => {}
    }
    Ok(())
}

/// One connection that crossed, connected to its target.
pub async fn serve(target: Target, socket: OwnedFd) {
    if socket_option(socket.as_raw_fd(), libc::SO_TYPE) != Some(libc::SOCK_STREAM) {
        return;
    }
    let socket = std::net::TcpStream::from(socket);
    if socket.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(mut client) = TcpStream::from_std(socket) else {
        return;
    };
    match target {
        Target::Tcp(address) => {
            if let Ok(mut out) = TcpStream::connect(address).await {
                let _ = tokio::io::copy_bidirectional(&mut client, &mut out).await;
            }
        }
        Target::Unix(path) => {
            if let Ok(mut out) = UnixStream::connect(path).await {
                let _ = tokio::io::copy_bidirectional(&mut client, &mut out).await;
            }
        }
        // Handed over where it crossed.
        Target::Fd(_) => {}
    }
}
