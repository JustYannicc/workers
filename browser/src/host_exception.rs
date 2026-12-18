//! Bounded, in-process HTTP forwarding for an operator-listed hub path.
//!
//! Chromium pauses a path-matched request before it reaches the host filter.
//! This module makes the one approved request itself and returns the response
//! to Chromium. It never logs a request URL, body, or response body.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use chromiumoxide::cdp::browser_protocol::fetch::HeaderEntry;
use chromiumoxide::cdp::browser_protocol::network::Request;
use reqwest::header::{HeaderName, HeaderValue};

const REQUEST_BODY_LIMIT: usize = 1024 * 1024;
const RESPONSE_BODY_LIMIT: usize = 2 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug)]
pub struct HubResponse {
    pub status: u16,
    pub headers: Vec<HeaderEntry>,
    pub body: Vec<u8>,
}

pub(crate) fn destination(raw_url: &str) -> Result<(String, u16, bool), ()> {
    let url = reqwest::Url::parse(raw_url).map_err(|_| ())?;
    if !url.username().is_empty()
        || url.password().is_some()
        || crate::config::raw_authority_has_userinfo(raw_url)
    {
        return Err(());
    }
    let port = url.port_or_known_default().ok_or(())?;
    // `host_str` brackets an IPv6 literal (`[::1]`), which neither parses as
    // an address nor resolves; take the address itself from `host`.
    let (host, allow_loopback) = match url.host().ok_or(())? {
        url::Host::Domain(name) => (name.to_string(), name == "localhost"),
        url::Host::Ipv4(address) => (
            address.to_string(),
            crate::network_filter::is_loopback_address(IpAddr::V4(address)),
        ),
        url::Host::Ipv6(address) => (
            address.to_string(),
            crate::network_filter::is_loopback_address(IpAddr::V6(address)),
        ),
    };
    Ok((host, port, allow_loopback))
}

pub(crate) fn destination_or_failure(raw_url: &str) -> Result<(String, u16, bool), HubResponse> {
    destination(raw_url).map_err(|_| failure_response())
}

fn client(host: &str, pinned: SocketAddr) -> Result<reqwest::Client, ()> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd();
    if host.parse::<IpAddr>().is_err() {
        builder = builder.resolve_to_addrs(host, &[pinned]);
    }
    builder.build().map_err(|_| ())
}

/// Fetch one paused Chromium request. Redirects are returned to Chromium so
/// the next hop is checked against the same path list. All sizes and the
/// complete request are time-bounded.
pub async fn fetch(
    request: &Request,
    body: Option<Vec<u8>>,
    pinned: SocketAddr,
) -> Result<HubResponse, ()> {
    let body_present = body.is_some();
    let body = body.unwrap_or_default();
    if body.len() > REQUEST_BODY_LIMIT {
        return Err(());
    }
    let method = reqwest::Method::from_bytes(request.method.as_bytes()).map_err(|_| ())?;
    if method == reqwest::Method::CONNECT || method == reqwest::Method::TRACE {
        return Err(());
    }
    let url = reqwest::Url::parse(&request.url).map_err(|_| ())?;
    if !url.username().is_empty()
        || url.password().is_some()
        || crate::config::raw_authority_has_userinfo(&request.url)
    {
        return Err(());
    }
    let host = url.host_str().ok_or(())?;
    if url.port_or_known_default() != Some(pinned.port()) {
        return Err(());
    }
    let client = client(host, pinned)?;
    let mut outgoing = client.request(method, url);

    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(values) = request.headers.inner().as_object() {
        for (name, value) in values {
            if hop_by_hop(name)
                || name.eq_ignore_ascii_case("host")
                || name.eq_ignore_ascii_case("content-length")
            {
                continue;
            }
            let Ok(name) = HeaderName::from_bytes(name.as_bytes()) else {
                return Err(());
            };
            match value {
                serde_json::Value::String(value) => {
                    let value = HeaderValue::from_str(value).map_err(|_| ())?;
                    headers.append(name, value);
                }
                serde_json::Value::Array(values) => {
                    for value in values.iter().filter_map(serde_json::Value::as_str) {
                        headers.append(name.clone(), HeaderValue::from_str(value).map_err(|_| ())?);
                    }
                }
                _ => return Err(()),
            }
        }
    }
    outgoing = outgoing.headers(headers);
    if request.has_post_data == Some(true) && !body_present {
        return Err(());
    }
    if !body.is_empty() {
        outgoing = outgoing.body(body);
    }

    tokio::time::timeout(REQUEST_TIMEOUT, async move {
        let mut response = outgoing.send().await.map_err(|_| ())?;
        if response
            .content_length()
            .is_some_and(|length| length > RESPONSE_BODY_LIMIT as u64)
        {
            return Err(());
        }

        let status = response.status().as_u16();
        let mut headers = Vec::new();
        for (name, value) in response.headers() {
            if hop_by_hop(name.as_str()) || name.as_str().eq_ignore_ascii_case("content-length") {
                continue;
            }
            if let Ok(value) = value.to_str() {
                headers.push(HeaderEntry::new(name.as_str(), value));
            }
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if body.len().saturating_add(chunk.len()) > RESPONSE_BODY_LIMIT {
                return Err(());
            }
            body.extend_from_slice(&chunk);
        }
        headers.push(HeaderEntry::new("content-length", body.len().to_string()));
        Ok(HubResponse {
            status,
            headers,
            body,
        })
    })
    .await
    .map_err(|_| ())?
}

pub fn failure_response() -> HubResponse {
    let body = b"Hub request failed.".to_vec();
    HubResponse {
        status: 502,
        headers: vec![
            HeaderEntry::new("content-type", "text/plain; charset=utf-8"),
            HeaderEntry::new("content-length", body.len().to_string()),
            HeaderEntry::new("cache-control", "no-store"),
        ],
        body,
    }
}

fn hop_by_hop(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "proxy-connection"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn a_destination_with_any_userinfo_delimiter_is_refused() {
        for refused in [
            "https://@hub.example.test:3111/connect/start",
            "https://:@hub.example.test:3111/connect/start",
            "https://user@hub.example.test:3111/connect/start",
        ] {
            assert!(destination(refused).is_err(), "{refused}");
        }
        assert_eq!(
            destination("https://hub.example.test:3111/connect/a@b"),
            Ok(("hub.example.test".to_string(), 3111, false))
        );
    }

    #[test]
    fn a_literal_loopback_destination_is_unbracketed_and_marked_loopback() {
        assert_eq!(
            destination("http://[::1]:3111/connect/start"),
            Ok(("::1".to_string(), 3111, true))
        );
        assert_eq!(
            destination("http://127.0.0.1:3111/connect/start"),
            Ok(("127.0.0.1".to_string(), 3111, true))
        );
        assert_eq!(
            destination("https://[2001:db8::1]:3111/connect/start"),
            Ok(("2001:db8::1".to_string(), 3111, false))
        );
    }

    #[test]
    fn failure_response_is_generic_and_bounded() {
        let response = failure_response();
        assert_eq!(response.status, 502);
        assert_eq!(response.body, b"Hub request failed.");
        assert!(
            response
                .headers
                .iter()
                .any(|header| header.name.eq_ignore_ascii_case("cache-control")
                    && header.value == "no-store")
        );
    }

    #[test]
    fn a_destination_failure_has_a_generic_response_ready_for_fulfillment() {
        let response = destination_or_failure("not a URL").unwrap_err();
        assert_eq!(response.status, 502);
        assert_eq!(response.body, b"Hub request failed.");
        assert!(
            response.headers.iter().any(|header| {
                header.name.eq_ignore_ascii_case("cache-control") && header.value == "no-store"
            }),
            "{response:?}"
        );
    }

    #[tokio::test]
    async fn pinned_client_dials_the_checked_address_and_preserves_the_host() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = stream.read(&mut buffer).await.unwrap();
                assert_ne!(read, 0, "client closed before sending headers");
                request.extend_from_slice(&buffer[..read]);
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await
                .unwrap();
            String::from_utf8(request).unwrap()
        });

        let client = client("hub.example.test", address).unwrap();
        let response = client
            .get(format!(
                "http://hub.example.test:{}/connect/start",
                address.port()
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.text().await.unwrap(), "ok");
        let request = server.await.unwrap();
        assert!(request.starts_with("GET /connect/start HTTP/1.1\r\n"));
        let expected_host = format!("hub.example.test:{}", address.port());
        assert!(
            request.lines().any(|line| {
                line.split_once(':').is_some_and(|(name, value)| {
                    name.eq_ignore_ascii_case("host") && value.trim() == expected_host
                })
            }),
            "{request}"
        );
    }
}
