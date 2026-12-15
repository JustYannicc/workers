//! The two halves of a bridge across the namespace's edge. Outside, a unix socket in the
//! launcher's private folder passes each connection on to a port on the host's loopback.
//! Inside, the same port on the namespace's own loopback passes each connection on to that
//! socket. The filesystem is shared, the network is not, so the socket is the only way across.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};

/// Outside: each connection to `listener` goes on to `127.0.0.1:<port>` on the host.
pub async fn unix_to_tcp(listener: UnixListener, port: u16) {
    loop {
        match listener.accept().await {
            Ok((client, _)) => {
                tokio::spawn(async move {
                    if let Ok(host) = TcpStream::connect(("127.0.0.1", port)).await {
                        pipe(client, host).await;
                    }
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// Inside: each connection to `listener` goes on to the unix socket at `socket`.
pub async fn tcp_to_unix(listener: TcpListener, socket: PathBuf) {
    loop {
        match listener.accept().await {
            Ok((client, _)) => {
                let socket = socket.clone();
                tokio::spawn(async move {
                    if let Ok(outside) = UnixStream::connect(&socket).await {
                        pipe(client, outside).await;
                    }
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// Copies both ways until both sides are done; a side that ends its writing is passed on as
/// the end of the other's reading.
pub async fn pipe<A, B>(mut a: A, mut b: B)
where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A TCP server on loopback that answers each connection with what it read, prefixed.
    async fn echo() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut seen = Vec::new();
                    stream.read_to_end(&mut seen).await.unwrap();
                    stream.write_all(b"echo:").await.unwrap();
                    stream.write_all(&seen).await.unwrap();
                });
            }
        });
        port
    }

    fn private_folder(name: &str) -> PathBuf {
        // Short, for the length limit of a socket's path.
        let dir = PathBuf::from("/tmp").join(format!("tsb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn a_connection_crosses_both_halves_and_back() {
        let host_port = echo().await;
        let dir = private_folder("both");
        let socket = dir.join(format!("{host_port}.sock"));
        tokio::spawn(unix_to_tcp(UnixListener::bind(&socket).unwrap(), host_port));
        let inside = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let inside_port = inside.local_addr().unwrap().port();
        tokio::spawn(tcp_to_unix(inside, socket));

        for message in ["first", "second"] {
            let mut stream = TcpStream::connect(("127.0.0.1", inside_port))
                .await
                .unwrap();
            stream.write_all(message.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).await.unwrap();
            assert_eq!(answer, format!("echo:{message}"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_port_nobody_serves_closes_the_connection() {
        let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let dir = private_folder("closed");
        let socket = dir.join("x.sock");
        tokio::spawn(unix_to_tcp(UnixListener::bind(&socket).unwrap(), port));
        let mut stream = UnixStream::connect(&socket).await.unwrap();
        let mut answer = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut answer))
            .await
            .expect("closed, not left hanging");
        assert!(read.is_ok_and(|n| n == 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
