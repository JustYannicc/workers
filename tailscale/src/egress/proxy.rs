//! The first request a proxy client sends, read so something can decide where it goes: a SOCKS5
//! greeting and request, or an HTTP request head (`CONNECT host:port`, or a request with an
//! absolute `http://` URI). Shared by the fallback gates' direct proxy ([`super::direct`]) and
//! the launcher's per-worker proxy front, which either dial the destination themselves or hand
//! the bytes read on to a gate.

use std::fmt;
use std::net::IpAddr;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The most an HTTP request head may take before it is refused.
pub const MAX_HEAD: usize = 64 * 1024;

/// A destination as a client or a setting names it: a host (a name or an IP address) and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

impl Target {
    /// `host:port` or `[v6]:port`, exactly: a port from 1, a host that is an IP address or a DNS
    /// name, no wildcard.
    pub fn parse(entry: &str) -> Result<Self, String> {
        let entry = entry.trim();
        let Some((host, port)) = split_host_port(entry, None) else {
            return Err(format!("`{entry}` is not host:port"));
        };
        if port == 0 {
            return Err(format!("`{entry}`: the port must be 1 or more"));
        }
        if host.parse::<IpAddr>().is_err() && !valid_dns_name(&host) {
            return Err(format!(
                "`{entry}`: `{host}` is neither an IP address nor a host name (no wildcards)"
            ));
        }
        Ok(Self { host, port })
    }

    /// Whether `other` names the same destination: the same IP address (an IPv4-mapped IPv6
    /// address counts as its IPv4 address), or the same name ignoring case and a final dot,
    /// and the same port.
    pub fn same(&self, other: &Target) -> bool {
        if self.port != other.port {
            return false;
        }
        match (self.host.parse::<IpAddr>(), other.host.parse::<IpAddr>()) {
            (Ok(a), Ok(b)) => a.to_canonical() == b.to_canonical(),
            (Err(_), Err(_)) => {
                let name = |h: &str| h.trim_end_matches('.').to_ascii_lowercase();
                name(&self.host) == name(&other.host)
            }
            _ => false,
        }
    }
}

fn valid_dns_name(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// `host:port`, `[v6]:port`, or a bare host with `default` as its port.
pub fn split_host_port(authority: &str, default: Option<u16>) -> Option<(String, u16)> {
    if let Some(v6) = authority.strip_prefix('[') {
        let (host, rest) = v6.split_once(']')?;
        let port = match rest.strip_prefix(':') {
            Some(port) => port.parse().ok()?,
            None if rest.is_empty() => default?,
            None => return None,
        };
        return Some((host.to_string(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, _)) if host.is_empty() || host.contains(':') => None,
        Some((host, port)) => Some((host.to_string(), port.parse().ok()?)),
        None if !authority.is_empty() => Some((authority.to_string(), default?)),
        None => None,
    }
}

/// A SOCKS5 request, read after this side accepted the client's greeting without
/// authentication.
pub struct Socks5 {
    /// The request as the client sent it, for an upstream SOCKS5 proxy.
    pub request: Vec<u8>,
    /// It asks for `CONNECT` (not `BIND` or `UDP ASSOCIATE`).
    pub connect: bool,
    pub target: Target,
}

/// Reads a SOCKS5 greeting, accepts it without authentication, and reads the request. `None`
/// when the client went away or this side has already answered it (no method it takes, an
/// address type it does not know).
pub async fn read_socks5<S>(client: &mut S) -> std::io::Result<Option<Socks5>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut head = [0u8; 2];
    client.read_exact(&mut head).await?;
    if head[0] != 5 {
        return Ok(None);
    }
    let mut methods = vec![0u8; head[1] as usize];
    client.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        client.write_all(&[5, 0xff]).await?;
        return Ok(None);
    }
    client.write_all(&[5, 0]).await?;
    let mut request = vec![0u8; 4];
    client.read_exact(&mut request).await?;
    let host = match request[3] {
        1 => {
            let mut ip = [0u8; 4];
            client.read_exact(&mut ip).await?;
            request.extend_from_slice(&ip);
            std::net::Ipv4Addr::from(ip).to_string()
        }
        3 => {
            let mut len = [0u8; 1];
            client.read_exact(&mut len).await?;
            let mut name = vec![0u8; len[0] as usize];
            client.read_exact(&mut name).await?;
            request.push(len[0]);
            request.extend_from_slice(&name);
            String::from_utf8_lossy(&name).into_owned()
        }
        4 => {
            let mut ip = [0u8; 16];
            client.read_exact(&mut ip).await?;
            request.extend_from_slice(&ip);
            std::net::Ipv6Addr::from(ip).to_string()
        }
        _ => {
            socks5_reply(client, 8).await?;
            return Ok(None);
        }
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    request.extend_from_slice(&port);
    Ok(Some(Socks5 {
        connect: request[1] == 1,
        request,
        target: Target {
            host,
            port: u16::from_be_bytes(port),
        },
    }))
}

/// A SOCKS5 reply with `code`, bound to 0.0.0.0:0.
pub async fn socks5_reply<S: AsyncWrite + Unpin>(client: &mut S, code: u8) -> std::io::Result<()> {
    client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await
}

/// The SOCKS5 reply code for a destination that could not be reached.
pub fn socks5_code(error: &std::io::Error) -> u8 {
    match error.kind() {
        std::io::ErrorKind::ConnectionRefused => 5,
        _ => 4,
    }
}

/// What an HTTP request head asks for.
pub enum Form {
    /// `CONNECT host:port`: a tunnel.
    Connect(Target),
    /// A request with an absolute `http://` URI, and the same head in origin form with
    /// `Connection: close` and without hop-by-hop headers, for the destination itself.
    Absolute { target: Target, origin: Vec<u8> },
}

impl Form {
    pub fn target(&self) -> &Target {
        match self {
            Form::Connect(target) | Form::Absolute { target, .. } => target,
        }
    }
}

/// An HTTP request head and what came after it.
pub struct HttpHead {
    /// Everything read from the client, the head and what followed it.
    pub raw: Vec<u8>,
    /// Where the head ends in `raw`.
    pub head_end: usize,
    /// What it asks for; `None` for a head this side cannot read.
    pub form: Option<Form>,
}

impl HttpHead {
    /// What followed the head.
    pub fn rest(&self) -> &[u8] {
        &self.raw[self.head_end..]
    }
}

/// Reads an HTTP request head. `None` when the client went away before ending it, or sent one
/// too long (answered with 431).
pub async fn read_http<S>(client: &mut S) -> std::io::Result<Option<HttpHead>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut raw = Vec::with_capacity(4096);
    let head_end = loop {
        if let Some(at) = find(&raw, b"\r\n\r\n") {
            break at + 4;
        }
        if raw.len() > MAX_HEAD {
            http_answer(client, "431 Request Header Fields Too Large", "").await?;
            return Ok(None);
        }
        let mut chunk = [0u8; 4096];
        let read = client.read(&mut chunk).await?;
        if read == 0 {
            return Ok(None);
        }
        raw.extend_from_slice(&chunk[..read]);
    };
    let form = parse_head(&String::from_utf8_lossy(&raw[..head_end]));
    Ok(Some(HttpHead {
        raw,
        head_end,
        form,
    }))
}

fn parse_head(head: &str) -> Option<Form> {
    let mut lines = head.split("\r\n");
    let mut parts = lines.next()?.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(target, None)?;
        return Some(Form::Connect(Target { host, port }));
    }
    let after_scheme = target.strip_prefix("http://")?;
    let (authority, path) = match after_scheme.find(['/', '?']) {
        Some(at) => after_scheme.split_at(at),
        None => (after_scheme, "/"),
    };
    let path = if path.starts_with('?') {
        format!("/{path}")
    } else {
        path.to_string()
    };
    let (host, port) = split_host_port(authority, Some(80))?;
    let mut origin = format!("{method} {path} {version}\r\n");
    let hop = [
        "connection",
        "proxy-connection",
        "proxy-authorization",
        "keep-alive",
    ];
    for line in lines.filter(|l| !l.is_empty()) {
        let name = line.split(':').next().unwrap_or_default().trim();
        if !hop.iter().any(|h| name.eq_ignore_ascii_case(h)) {
            origin.push_str(line);
            origin.push_str("\r\n");
        }
    }
    origin.push_str("Connection: close\r\n\r\n");
    Some(Form::Absolute {
        target: Target { host, port },
        origin: origin.into_bytes(),
    })
}

/// Starts what `head` asked for on `upstream`, a connection to its destination: answers a
/// `CONNECT` with 200, or sends the request in origin form; then what followed the head.
pub async fn http_begin<C, U>(
    client: &mut C,
    head: &HttpHead,
    upstream: &mut U,
) -> std::io::Result<()>
where
    C: AsyncWrite + Unpin,
    U: AsyncWrite + Unpin,
{
    match &head.form {
        Some(Form::Connect(_)) => {
            client
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
        }
        Some(Form::Absolute { origin, .. }) => upstream.write_all(origin).await?,
        None => {}
    }
    upstream.write_all(head.rest()).await
}

/// An HTTP answer with `status` and `body`, closing the connection.
pub async fn http_answer<S: AsyncWrite + Unpin>(
    client: &mut S,
    status: &str,
    body: &str,
) -> std::io::Result<()> {
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(text.as_bytes()).await
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorities_are_split() {
        assert_eq!(
            split_host_port("example.com:443", None),
            Some(("example.com".into(), 443))
        );
        assert_eq!(
            split_host_port("example.com", Some(80)),
            Some(("example.com".into(), 80))
        );
        assert_eq!(split_host_port("example.com", None), None);
        assert_eq!(
            split_host_port("[::1]:8080", None),
            Some(("::1".into(), 8080))
        );
        assert_eq!(split_host_port(":80", None), None);
        assert_eq!(split_host_port("::1:80", None), None, "v6 needs brackets");
    }

    #[test]
    fn a_target_is_exact_host_and_port() {
        assert_eq!(
            Target::parse("db.internal:5432").unwrap(),
            Target {
                host: "db.internal".into(),
                port: 5432
            }
        );
        assert_eq!(
            Target::parse("[fd00::1]:80").unwrap().to_string(),
            "[fd00::1]:80"
        );
        for bad in [
            "*.example.com:443",
            "example.com",
            "example.com:0",
            "a b:1",
            ":1",
            "x:y",
        ] {
            assert!(Target::parse(bad).is_err(), "{bad}");
        }
        let allowed = Target::parse("Db.Internal.:5432").unwrap();
        assert!(allowed.same(&Target::parse("db.internal:5432").unwrap()));
        assert!(!allowed.same(&Target::parse("db.internal:5433").unwrap()));
        assert!(!allowed.same(&Target::parse("x.db.internal:5432").unwrap()));
        let ip = Target::parse("10.0.0.5:22").unwrap();
        assert!(ip.same(&Target::parse("[::ffff:10.0.0.5]:22").unwrap()));
        assert!(!ip.same(&Target::parse("10.0.0.6:22").unwrap()));
    }

    #[test]
    fn heads_are_read_as_connect_or_absolute() {
        let Some(Form::Connect(target)) = parse_head("CONNECT example.com:443 HTTP/1.1\r\n\r\n")
        else {
            panic!("connect");
        };
        assert_eq!(target.to_string(), "example.com:443");
        let Some(Form::Absolute { target, origin }) = parse_head(
            "GET http://example.com:8080/a?b HTTP/1.1\r\nHost: example.com\r\nProxy-Connection: keep-alive\r\n\r\n",
        ) else {
            panic!("absolute");
        };
        assert_eq!(target.to_string(), "example.com:8080");
        assert_eq!(
            String::from_utf8(origin).unwrap(),
            "GET /a?b HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n"
        );
        assert!(parse_head("GET / HTTP/1.1\r\n\r\n").is_none());
        assert!(parse_head("GET https://example.com/ HTTP/1.1\r\n\r\n").is_none());
    }
}
