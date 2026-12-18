//! Bounded, in-process HTTP forwarding for an operator-listed hub path.
//!
//! Chromium pauses a path-matched request before it reaches the host filter.
//! This module makes the one approved request itself and returns the response
//! to Chromium. It never logs a request URL, body, or response body.

use std::sync::OnceLock;
use std::time::Duration;

use chromiumoxide::cdp::browser_protocol::fetch::HeaderEntry;
use chromiumoxide::cdp::browser_protocol::network::Request;
use reqwest::header::{HeaderName, HeaderValue};

const REQUEST_BODY_LIMIT: usize = 1024 * 1024;
const RESPONSE_BODY_LIMIT: usize = 2 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const SESSION_HEADER: &str = "iii-browser-session";

#[derive(Debug)]
pub struct HubResponse {
    pub status: u16,
    pub headers: Vec<HeaderEntry>,
    pub body: Vec<u8>,
}

fn client() -> Result<&'static reqwest::Client, ()> {
    static CLIENT: OnceLock<Result<reqwest::Client, ()>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(REQUEST_TIMEOUT)
                .no_gzip()
                .no_brotli()
                .no_deflate()
                .no_zstd()
                .build()
                .map_err(|_| ())
        })
        .as_ref()
        .map_err(|_| ())
}

/// Fetch one paused Chromium request. Redirects are returned to Chromium so
/// the next hop is checked against the same path list. All sizes and the
/// complete request are time-bounded. The worker-owned session header
/// replaces any copy supplied by the page.
pub async fn fetch(
    request: &Request,
    body: Option<Vec<u8>>,
    session_id: &str,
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
    let mut outgoing = client()?.request(method, url);

    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(values) = request.headers.inner().as_object() {
        for (name, value) in values {
            if hop_by_hop(name)
                || name.eq_ignore_ascii_case("host")
                || name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case(SESSION_HEADER)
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
    headers.insert(
        HeaderName::from_static(SESSION_HEADER),
        HeaderValue::from_str(session_id).map_err(|_| ())?,
    );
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
}
