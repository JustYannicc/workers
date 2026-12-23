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
use crate::functions::describe::describe;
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

/// What `web::send` sends of a request, or why it sends nothing. The reason
/// names fields and never repeats what they hold.
pub(crate) fn to_send(mut parsed: FetchPayload) -> Result<FetchPayload, String> {
    parsed.validate()?;
    if matches!(parsed.normalized_method().as_str(), "GET" | "HEAD") {
        return Err(
            "method: required, one of POST, PUT, PATCH, DELETE, OPTIONS; to read, use web::fetch"
                .to_string(),
        );
    }
    if parsed.overrides_method() {
        return Err(
            "headers: one names another method; give the method that is meant as `method`"
                .to_string(),
        );
    }
    if parsed.overrides_address_or_body() {
        return Err(
            "headers: one can make a server read another address or body than the ones given; \
             leave it out, the length is set for you"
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
    let parsed = serde_json::from_value(payload).map_err(|e| e.to_string());
    match parsed.and_then(to_send) {
        Ok(parsed) => execute_fetch(parsed, cfg).await,
        Err(message) => json!({ "ok": false, "error": "invalid_payload", "message": message }),
    }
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
