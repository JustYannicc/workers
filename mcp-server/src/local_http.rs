//! What the worker's own loopback listeners share: the restricted transport
//! and the endpoint for chats read a request the same way.

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use serde_json::Value;
use tokio::sync::{Mutex, Semaphore};

use crate::jsonrpc::{self, JsonRpcRequest};

/// How long a client may take to send its body.
const BODY_TIME: Duration = Duration::from_secs(10);

/// The header's value when it was sent exactly once.
pub(crate) fn one<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

/// The request's one Host, unless its URI names another.
pub(crate) fn host(req: &Request) -> Option<&str> {
    let host = one(req.headers(), "host")?;
    req.uri()
        .authority()
        .is_none_or(|a| a.as_str().eq_ignore_ascii_case(host))
        .then_some(host)
}

/// Whether a proxy says it passed the request on.
pub(crate) fn forwarded(headers: &HeaderMap) -> bool {
    ["forwarded", "x-forwarded-for", "x-forwarded-host"]
        .iter()
        .any(|key| headers.contains_key(*key))
}

/// The token of the one Authorization header. Its shape is the caller's to check.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = one(headers, "authorization")?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token)
}

/// Slots per account. An entry is dropped once no request holds its slots.
pub(crate) type Accounts = Mutex<HashMap<String, Weak<Semaphore>>>;

pub(crate) async fn account_slots(accounts: &Accounts, id: &str, slots: usize) -> Arc<Semaphore> {
    let mut accounts = accounts.lock().await;
    accounts.retain(|_, held| held.strong_count() > 0);
    let entry = accounts.entry(id.to_owned()).or_default();
    entry.upgrade().unwrap_or_else(|| {
        let fresh = Arc::new(Semaphore::new(slots));
        *entry = Arc::downgrade(&fresh);
        fresh
    })
}

pub(crate) async fn read_body(body: Body, limit: usize) -> Result<Bytes, StatusCode> {
    match tokio::time::timeout(BODY_TIME, to_bytes(body, limit)).await {
        Err(_) => Err(StatusCode::REQUEST_TIMEOUT),
        Ok(Err(_)) => Err(StatusCode::PAYLOAD_TOO_LARGE),
        Ok(Ok(bytes)) => Ok(bytes),
    }
}

/// The body as one JSON-RPC message with a method.
pub(crate) fn rpc_message(bytes: &[u8]) -> Option<(Value, JsonRpcRequest)> {
    let body = serde_json::from_slice::<Value>(bytes).ok()?;
    let rpc = jsonrpc::is_json_rpc_request(&body)
        .then(|| jsonrpc::parse_json_rpc_request(&body))
        .flatten()?;
    Some((body, rpc))
}
