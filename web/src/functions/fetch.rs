//! `web::fetch` and `web::send`: registration + handlers. Input is a raw `Value` (parsed
//! internally) so a malformed payload returns `invalid_payload` instead of
//! an SDK-level error. The whole handler is wrapped in catch_unwind so a
//! panic becomes a transport_error envelope rather than a dropped response.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use serde_json::{Value, json};

use crate::config::{SharedConfig, WebConfig};
use crate::fetch::{execute_fetch, resolve_timeout, timeout_envelope};
use crate::page_reader::{self, FunctionCaller, Origin, Outcome};
use crate::schemas::{
    FetchPayload, SEND_DESCRIPTION, TOOL_DESCRIPTION, request_schema, response_schema, send_schema,
};

/// Parse + validate + execute. Always returns an envelope (never errors).
/// With a `page_reader` configured, a page-reading request asks it first;
/// `origin` is who called, so the reader's own requests are not forwarded.
pub async fn handle(
    payload: Value,
    cfg: &WebConfig,
    caller: &dyn FunctionCaller,
    origin: &Origin,
) -> Value {
    let mut parsed: FetchPayload = match serde_json::from_value(payload) {
        Ok(p) => p,
        Err(e) => {
            return json!({ "ok": false, "error": "invalid_payload", "message": e.to_string() });
        }
    };
    if let Err(msg) = parsed.validate() {
        return json!({ "ok": false, "error": "invalid_payload", "message": msg });
    }
    match page_reader::read(caller, &parsed, cfg, origin).await {
        Outcome::Answer(envelope) => envelope,
        Outcome::Stock {
            timeout_ms: None,
            reader_error,
        } => with_reader_error(execute_fetch(parsed, cfg).await, reader_error),
        // After a reader passed or failed: the whole fetch, every redirect
        // included, within what is left, and a timeout names the caller's own
        // limit.
        Outcome::Stock {
            timeout_ms: Some(left),
            reader_error,
        } => {
            let asked = resolve_timeout(&parsed, cfg);
            let offset = parsed.offset;
            parsed.timeout_ms = Some(left);
            let fetched =
                tokio::time::timeout(Duration::from_millis(left), execute_fetch(parsed, cfg)).await;
            let envelope = match fetched {
                Ok(envelope) if envelope["error"] != "timeout" => envelope,
                _ => timeout_envelope(asked, offset),
            };
            with_reader_error(envelope, reader_error)
        }
    }
}

/// `web::fetch` where the operator keeps it to reads (`--fetch-reads-only`):
/// what may change something is refused before anything is sent.
pub async fn handle_reads(
    payload: Value,
    cfg: &WebConfig,
    caller: &dyn FunctionCaller,
    origin: &Origin,
) -> Value {
    // What does not parse is answered by `handle`, as without the flag.
    let sends = serde_json::from_value::<FetchPayload>(payload.clone())
        .is_ok_and(|p| p.validate().is_ok() && !p.only_reads());
    if sends {
        return json!({
            "ok": false,
            "error": "read_only",
            "message": "web::fetch only sends GET and HEAD here, and nothing was sent. For another \
                        method, call web::send with that `method`; a header that names one is \
                        taken by neither on a GET or HEAD",
        });
    }
    handle(payload, cfg, caller, origin).await
}

/// What `web::send` was asked to send, or why it sends nothing.
fn to_send(payload: Value) -> Result<FetchPayload, String> {
    let mut parsed: FetchPayload = serde_json::from_value(payload).map_err(|e| e.to_string())?;
    parsed.validate()?;
    if matches!(parsed.normalized_method().as_str(), "GET" | "HEAD") {
        return Err(
            "method: required, one of POST, PUT, PATCH, DELETE, OPTIONS; to read, use web::fetch"
                .to_string(),
        );
    }
    if parsed.follow_redirects == Some(true) {
        return Err(
            "follow_redirects: web::send follows none; send to the 3xx's `location` in a new call"
                .to_string(),
        );
    }
    // Reading on by `offset` would send the request again for each window.
    if parsed.offset.is_some() {
        return Err("offset: for web::fetch only; a long answer is cut at max_bytes".to_string());
    }
    parsed.follow_redirects = Some(false);
    Ok(parsed)
}

/// `web::send`: the methods that may change something, to the address given
/// and no other. A policy that asks a person before it shows them that
/// address, so a redirect comes back as the answer instead of being followed.
pub async fn send(payload: Value, cfg: &WebConfig) -> Value {
    match to_send(payload) {
        Ok(parsed) => execute_fetch(parsed, cfg).await,
        Err(message) => json!({ "ok": false, "error": "invalid_payload", "message": message }),
    }
}

/// The most characters of an address, and of a body, the line shows.
const SHOWN_ADDRESS: usize = 100;
const SHOWN_BODY: usize = 60;

/// Text as the line shows it: in quotes, cut with the number of characters
/// left out, and with what nobody sees, or what turns the line round, written
/// out, so it cannot pass for the end of the text or hide what follows.
fn shown(text: &str, most: usize) -> String {
    let length = text.chars().count();
    let mut line = String::from("\"");
    for c in text.chars().take(most) {
        let unseen = c.is_control()
            || matches!(c,
                '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}' | '\u{feff}');
        match c {
            '"' | '\\' => line.extend(['\\', c]),
            c if unseen => line.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => line.push(c),
        }
    }
    line.push('"');
    if length > most {
        line.push_str(&format!(" ({} more characters)", length - most));
    }
    line
}

/// One line for the person who decides on a `web::send`: the method, whose
/// address, the address, and what is sent. Headers are named without their
/// values, and a sign-in in the address is left out and said, since the line
/// goes wherever the approval is shown.
pub fn describe(payload: Value) -> String {
    let parsed = match to_send(payload) {
        Ok(parsed) => parsed,
        Err(why) => return format!("Send nothing: web::send refuses this call ({why})"),
    };
    let Ok(mut url) = url::Url::parse(&parsed.url) else {
        return "Send nothing: web::send refuses this call (url: not an address)".to_string();
    };
    let signed_in = !url.username().is_empty() || url.password().is_some();
    // Neither fails for an http address, and a sign-in is never shown.
    if signed_in && (url.set_username("").is_err() || url.set_password(None).is_err()) {
        return "Send nothing: web::send refuses this call (url: not an address)".to_string();
    }
    let body = match (&parsed.json, &parsed.body) {
        (Some(json), _) => Some(json.to_string()),
        (None, body) => body.clone(),
    };
    let headers: Vec<&str> = parsed
        .headers
        .iter()
        .flat_map(|h| h.keys().map(String::as_str))
        .collect();
    format!(
        "{} to {}: {}{}, {}{}",
        parsed.normalized_method(),
        url.host_str().unwrap_or("no host"),
        shown(url.as_str(), SHOWN_ADDRESS),
        if signed_in {
            ", with a sign-in in the address"
        } else {
            ""
        },
        body.map_or_else(
            || "without a body".to_string(),
            |body| format!("body {}", shown(&body, SHOWN_BODY))
        ),
        if headers.is_empty() {
            String::new()
        } else {
            format!(
                ", {} own headers: {}",
                headers.len(),
                shown(&headers.join(", "), 60)
            )
        },
    )
}

/// The stock fetch's answer, with why the reader failed beside it when it
/// did, so a caller tells a reader's refusal from a page that is only short.
fn with_reader_error(mut envelope: Value, reader_error: Option<Value>) -> Value {
    if let (Some(why), Some(o)) = (reader_error, envelope.as_object_mut()) {
        o.insert("reader_error".into(), why);
    }
    envelope
}

/// A panic must become an envelope, not a dropped response: the SDK runs a
/// handler in a bare spawn with no catch_unwind, so the caller would hang.
async fn guarded(handler: impl Future<Output = Value>) -> Result<Value, Error> {
    let result = AssertUnwindSafe(handler).catch_unwind().await;
    Ok(result.unwrap_or_else(
        |_| json!({ "ok": false, "error": "transport_error", "message": "internal error" }),
    ))
}

pub fn register(iii: &Arc<IIIClient>, shared: &SharedConfig, reads_only: bool) {
    register_send(iii, shared.clone());
    let shared = shared.clone();
    let caller: Arc<dyn FunctionCaller> = iii.clone();
    iii.register_function(
        "web::fetch",
        RegisterFunction::new_async(move |payload: Value| {
            let cfg = shared.load_full(); // single snapshot per request
            let caller = caller.clone();
            async move {
                // Read inside the future: the SDK sets the invocation for
                // the task that polls it.
                let origin = Origin::current();
                if reads_only {
                    return guarded(handle_reads(payload, &cfg, caller.as_ref(), &origin)).await;
                }
                guarded(handle(payload, &cfg, caller.as_ref(), &origin)).await
            }
        })
        .description(TOOL_DESCRIPTION)
        .metadata(json!({ "display": true }))
        .request_format(request_schema())
        .response_format(response_schema()),
    );
}

fn register_send(iii: &Arc<IIIClient>, shared: SharedConfig) {
    iii.register_function(
        "web::send",
        RegisterFunction::new_async(move |payload: Value| {
            let cfg = shared.load_full();
            async move { guarded(send(payload, &cfg)).await }
        })
        .description(SEND_DESCRIPTION)
        .metadata(json!({ "display": true, "approval_describe": DESCRIBE_SEND }))
        .request_format(send_schema())
        .response_format(response_schema()),
    );
    iii.register_function(
        DESCRIBE_SEND,
        RegisterFunction::new_async(|call: DescribeCall| async move {
            Ok::<Value, Error>(json!({ "summary": describe(call.arguments) }))
        })
        .description(
            "Describes a call of web::send in one line, for the person approving it. Sends nothing.",
        )
        .metadata(json!({ "internal": true, "read_only": true })),
    );
}

/// What approval-gate calls for the line it shows beside a held `web::send`.
const DESCRIBE_SEND: &str = "web::send::describe";

/// A held call, as approval-gate hands it over.
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct DescribeCall {
    arguments: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WebConfig;

    /// No page reader configured, so nothing may be called.
    struct Never;
    impl FunctionCaller for Never {
        fn call<'a>(
            &'a self,
            _: &'a str,
            _: Value,
            _: u64,
        ) -> futures::future::BoxFuture<'a, Result<Value, Error>> {
            panic!("no page reader is configured")
        }
    }

    #[tokio::test]
    async fn invalid_payload_missing_url() {
        let out = handle(
            serde_json::json!({}),
            &WebConfig::default(),
            &Never,
            &Origin::default(),
        )
        .await;
        assert_eq!(out["ok"], false);
        assert_eq!(out["error"], "invalid_payload");
    }

    #[tokio::test]
    async fn invalid_payload_bad_method() {
        let out = handle(
            serde_json::json!({ "url": "https://x.test/", "method": "FETCH" }),
            &WebConfig::default(),
            &Never,
            &Origin::default(),
        )
        .await;
        assert_eq!(out["error"], "invalid_payload");
    }

    #[tokio::test]
    async fn invalid_url_scheme() {
        let out = handle(
            serde_json::json!({ "url": "ftp://x.test/" }),
            &WebConfig::default(),
            &Never,
            &Origin::default(),
        )
        .await;
        assert_eq!(out["error"], "invalid_url");
    }
}
