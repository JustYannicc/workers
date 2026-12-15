//! A plain direct proxy, for a fallback gate while its route is down: SOCKS5 `CONNECT`, HTTP
//! `CONNECT` and plain-HTTP forwarding, each dialled straight from this host. No
//! authentication: it listens on loopback only.
//!
//! It reaches the internet and nothing else: names resolve on this host, every address that is
//! not global unicast is refused (loopback, private, link-local, CGNAT, unique-local, multicast,
//! broadcast, documentation, and their IPv4-mapped forms, [`super::exit_address::is_public`]),
//! and it connects to the exact address it checked, so a name cannot resolve again to another.
//! A refusal names the destination: a SOCKS5 reply `2` (not allowed) and a log line, or an HTTP
//! `403` whose body says why.

use std::net::{IpAddr, SocketAddr};

use tokio::net::TcpStream;

use super::exit_address::is_public;
use super::proxy::{self, Target};

/// Why a destination was not dialled.
#[derive(Debug)]
pub enum DialError {
    /// It is not a public address; the text names it.
    Refused(String),
    /// It could not be resolved or reached.
    Failed(std::io::Error),
}

/// Which addresses a direct proxy may dial: [`is_public`] wherever it serves; tests that dial a
/// server of their own on loopback pass another.
pub type Allowed = fn(IpAddr) -> bool;

/// The policy a fallback gate dials with.
pub const PUBLIC: Allowed = is_public;

/// Resolves `target` on this host and connects to the first of its addresses that `allowed`
/// takes.
pub async fn dial_public(target: &Target, allowed: Allowed) -> Result<TcpStream, DialError> {
    let addresses: Vec<SocketAddr> = match target.host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, target.port)],
        Err(_) => tokio::net::lookup_host((target.host.as_str(), target.port))
            .await
            .map_err(DialError::Failed)?
            .collect(),
    };
    let public: Vec<SocketAddr> = addresses
        .iter()
        .copied()
        .filter(|a| allowed(a.ip()))
        .collect();
    if public.is_empty() {
        let seen: Vec<String> = addresses.iter().map(|a| a.ip().to_string()).collect();
        return Err(DialError::Refused(format!(
            "refused: {target} is not a public address ({}); the direct fallback reaches only the internet",
            if seen.is_empty() {
                "it resolves to nothing".to_string()
            } else {
                seen.join(", ")
            }
        )));
    }
    let mut last = None;
    for address in public {
        match TcpStream::connect(address).await {
            Ok(stream) => return Ok(stream),
            Err(error) => last = Some(error),
        }
    }
    Err(DialError::Failed(last.expect("one address was tried")))
}

/// Serves one SOCKS5 connection.
pub async fn socks5(mut client: TcpStream, allowed: Allowed) {
    let _ = socks5_inner(&mut client, allowed).await;
}

async fn socks5_inner(client: &mut TcpStream, allowed: Allowed) -> std::io::Result<()> {
    let Some(request) = proxy::read_socks5(client).await? else {
        return Ok(());
    };
    if !request.connect {
        // Only CONNECT: no BIND, no UDP ASSOCIATE.
        return proxy::socks5_reply(client, 7).await;
    }
    let mut upstream = match dial_public(&request.target, allowed).await {
        Ok(upstream) => upstream,
        Err(DialError::Refused(why)) => {
            tracing::warn!(destination = %request.target, "{why}");
            return proxy::socks5_reply(client, 2).await;
        }
        Err(DialError::Failed(error)) => {
            return proxy::socks5_reply(client, proxy::socks5_code(&error)).await;
        }
    };
    proxy::socks5_reply(client, 0).await?;
    tokio::io::copy_bidirectional(client, &mut upstream).await?;
    Ok(())
}

/// Serves one HTTP proxy connection: a `CONNECT` tunnel, or one plain-HTTP request forwarded
/// with `Connection: close`, so the next request on the client's side opens a connection of its
/// own (to whatever host it names).
pub async fn http(mut client: TcpStream, allowed: Allowed) {
    let _ = http_inner(&mut client, allowed).await;
}

async fn http_inner(client: &mut TcpStream, allowed: Allowed) -> std::io::Result<()> {
    let Some(head) = proxy::read_http(client).await? else {
        return Ok(());
    };
    let Some(form) = &head.form else {
        return proxy::http_answer(client, "400 Bad Request", "").await;
    };
    let mut upstream = match dial_public(form.target(), allowed).await {
        Ok(upstream) => upstream,
        Err(DialError::Refused(why)) => {
            tracing::warn!(destination = %form.target(), "{why}");
            return proxy::http_answer(client, "403 Forbidden", &format!("{why}\n")).await;
        }
        Err(DialError::Failed(_)) => {
            return proxy::http_answer(client, "502 Bad Gateway", "").await;
        }
    };
    proxy::http_begin(client, &head, &mut upstream).await?;
    tokio::io::copy_bidirectional(client, &mut upstream).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_public_addresses_are_dialled() {
        for host in [
            "127.0.0.1",
            "localhost",
            "10.0.0.1",
            "192.168.1.1",
            "100.100.100.100",
            "169.254.169.254",
            "::1",
            "fd7a:115c:a1e0::1",
            "::ffff:127.0.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "192.0.2.1",
        ] {
            let target = Target {
                host: host.into(),
                port: 80,
            };
            match dial_public(&target, PUBLIC).await {
                Err(DialError::Refused(why)) => {
                    assert!(why.contains(&target.to_string()), "{why}")
                }
                other => panic!("{host}: {other:?}"),
            }
        }
    }
}
