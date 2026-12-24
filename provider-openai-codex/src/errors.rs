//! Upstream failure → shared ErrorKind taxonomy (spec § provider protocol
//! rule 5: five providers MUST NOT invent five taxonomies).
use iii_sdk::errors::Error;
use llm_router::types::events::{ErrorDetails, ErrorKind};
use serde_json::Value;

/// Map an OpenAI HTTP status + error body to the shared taxonomy.
/// `None` status = the request never got a response (connect/read failure).
pub fn classify(status: Option<u16>, message: &str) -> ErrorKind {
    if let Ok(v) = serde_json::from_str::<Value>(message)
        && let Some(kind) = classify_openai_value(&v, status)
    {
        return kind;
    }
    match status {
        Some(401) | Some(403) => ErrorKind::AuthExpired,
        Some(429) => ErrorKind::RateLimited,
        Some(413) => ErrorKind::ContextOverflow,
        Some(s) if s >= 500 => ErrorKind::Transient,
        Some(_) if is_context_overflow_message(message) => ErrorKind::ContextOverflow,
        Some(_) => ErrorKind::Permanent,
        None => ErrorKind::Transient,
    }
}

/// The header that says which kind of limit a `usage_limit_reached` answer is
/// about. Codex knows `rate_limit_reached` (the plan's own limit, which
/// resets), `workspace_{owner,member}_credits_depleted` and
/// `workspace_{owner,member}_usage_limit_reached` (a spend cap).
pub const LIMIT_REACHED_HEADER: &str = "x-codex-rate-limit-reached-type";

/// The message of a usage-limit error frame (see [`usage_limit_details`]).
pub const USAGE_LIMIT_REACHED: &str = "This Codex account has reached its usage limit.";

/// The details of a used-up plan, or nothing for any other error body; the
/// caller reads it on a 429 only. The backend answers a used-up plan with
/// `{"error":{"type":"usage_limit_reached","resets_at":<unix s>,"resets_in_seconds":<s>,…}}`.
/// A rate limit that passes in seconds (`rate_limit_error`) and a plan
/// without Codex (`usage_not_included`) have types of their own.
///
/// The same type also says that a workspace is out of credits or that a spend
/// cap is reached. Those need someone to pay or to raise the cap, so they are
/// no usage limit: the body's `code` is then `spend_limit_reached`, or
/// `reached`, the answer's [`LIMIT_REACHED_HEADER`], is anything but
/// `rate_limit_reached`.
///
/// The reset is `resets_at`, else `resets_in_seconds` from `now_ms`. The body
/// names no window. The reader is provider-openai's, but for those two checks:
/// each provider keeps its own error classification.
pub fn usage_limit_details(body: &str, reached: Option<&str>, now_ms: i64) -> Option<ErrorDetails> {
    let v = serde_json::from_str::<Value>(body).ok()?;
    let err = v.get("error")?;
    if err.get("type").and_then(Value::as_str) != Some("usage_limit_reached")
        || err.get("code").and_then(Value::as_str) == Some("spend_limit_reached")
        || reached.is_some_and(|reached| reached != "rate_limit_reached")
    {
        return None;
    }
    let positive_ms = |seconds: f64| {
        (seconds.is_finite() && seconds > 0.0).then(|| (seconds * 1000.0).round() as u64)
    };
    let resets_at_ms = err
        .get("resets_at")
        .and_then(Value::as_f64)
        .and_then(positive_ms)
        .or_else(|| {
            let after = err
                .get("resets_in_seconds")
                .and_then(Value::as_f64)
                .and_then(positive_ms)?;
            u64::try_from(now_ms).ok()?.checked_add(after)
        });
    Some(ErrorDetails::usage_limit(None, resets_at_ms))
}

/// Map router bus errors surfaced through `router::provider::resolve`.
pub fn classify_bus_error(err: &Error) -> ErrorKind {
    match err {
        Error::Remote { code, .. } if code == "router/registration_rejected" => {
            ErrorKind::Permanent
        }
        _ => ErrorKind::Transient,
    }
}

/// The OpenAI error envelope: `{ "error": { "message", "type", "code" } }`.
/// `code` is the precise signal; `type` and the message text are fallbacks.
fn classify_openai_value(v: &Value, status: Option<u16>) -> Option<ErrorKind> {
    let err = v.get("error")?;
    let code = err.get("code").and_then(Value::as_str).unwrap_or("");
    let err_type = err.get("type").and_then(Value::as_str).unwrap_or("");
    let msg = err.get("message").and_then(Value::as_str).unwrap_or("");
    match code {
        "context_length_exceeded" => return Some(ErrorKind::ContextOverflow),
        // 429 with insufficient_quota is a billing wall, not a rate limit:
        // the router's retry/backoff cannot fix it.
        "insufficient_quota" | "credit_balance_exhausted" => {
            return Some(ErrorKind::Permanent);
        }
        "invalid_api_key" | "account_deactivated" => return Some(ErrorKind::AuthExpired),
        _ => {}
    }
    match err_type {
        "authentication_error" | "permission_error" => Some(ErrorKind::AuthExpired),
        "rate_limit_error" => Some(ErrorKind::RateLimited),
        // `usage_limit_reached` is the ChatGPT-subscription cap (resets in
        // hours): a wall like insufficient_quota, not a backoff-able 429. A
        // chat request reads it with `usage_limit_details` first.
        "insufficient_quota" | "usage_limit_reached" => Some(ErrorKind::Permanent),
        "server_error" => Some(ErrorKind::Transient),
        "invalid_request_error" => {
            if status == Some(413) || is_context_overflow_message(msg) {
                Some(ErrorKind::ContextOverflow)
            } else {
                Some(ErrorKind::Permanent)
            }
        }
        _ => None,
    }
}

fn is_context_overflow_message(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("context length")
        || m.contains("maximum context")
        || m.contains("too many tokens")
        || m.contains("exceeds context")
        || m.contains("context window")
}

/// Invalid handler input surfaced on the bus in the `{ code, message }`
/// convention (same shape RouterError uses on the router side).
pub fn invalid_request(message: impl Into<String>) -> Error {
    Error::Remote {
        code: "provider/invalid_request".to_string(),
        message: message.into(),
        stacktrace: None,
    }
}

/// Map a serde deserialization failure to the provider's stable
/// `invalid_request` wire error. The shared typed registration adapter keeps
/// schemas emitted while preserving `provider/invalid_request`.
pub fn invalid_request_from_serde(e: serde_json::Error) -> Error {
    invalid_request(format!("bad ProviderStreamInput: {e}"))
}

/// Discovery hit a transient upstream failure — caller keeps the old slice.
pub fn upstream_unavailable(message: impl Into<String>) -> Error {
    Error::Remote {
        code: "provider/upstream_unavailable".to_string(),
        message: message.into(),
        stacktrace: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes_map_to_the_shared_taxonomy() {
        assert_eq!(classify(Some(401), ""), ErrorKind::AuthExpired);
        assert_eq!(classify(Some(403), ""), ErrorKind::AuthExpired);
        assert_eq!(classify(Some(429), ""), ErrorKind::RateLimited);
        assert_eq!(classify(Some(413), ""), ErrorKind::ContextOverflow);
        assert_eq!(classify(Some(500), ""), ErrorKind::Transient);
        assert_eq!(classify(Some(503), ""), ErrorKind::Transient);
        assert_eq!(classify(Some(400), "bad request"), ErrorKind::Permanent);
        assert_eq!(classify(None, "connect refused"), ErrorKind::Transient);
    }

    #[test]
    fn openai_envelope_codes_are_honored() {
        let body = r#"{"error":{"message":"This model's maximum context length is 400000 tokens.","type":"invalid_request_error","code":"context_length_exceeded"}}"#;
        assert_eq!(classify(Some(400), body), ErrorKind::ContextOverflow);

        let body = r#"{"error":{"message":"You exceeded your current quota.","type":"insufficient_quota","code":"insufficient_quota"}}"#;
        assert_eq!(classify(Some(429), body), ErrorKind::Permanent);

        let body = r#"{"error":{"message":"You have no credits remaining.","type":"insufficient_quota","code":"credit_balance_exhausted"}}"#;
        assert_eq!(classify(Some(429), body), ErrorKind::Permanent);
        assert_eq!(classify(None, body), ErrorKind::Permanent);

        let body = r#"{"error":{"type":"usage_limit_reached","message":"The usage limit has been reached","plan_type":"pro","resets_at":1788773623,"eligible_promo":null,"resets_in_seconds":40037}}"#;
        assert_eq!(classify(Some(429), body), ErrorKind::Permanent);

        let body = r#"{"error":{"message":"Incorrect API key provided.","type":"invalid_request_error","code":"invalid_api_key"}}"#;
        assert_eq!(classify(Some(401), body), ErrorKind::AuthExpired);
    }

    /// The backend's answer for a used-up plan.
    const USAGE_LIMIT_BODY: &str = r#"{"error":{"type":"usage_limit_reached","message":"The usage limit has been reached","plan_type":"pro","resets_at":1788773623,"eligible_promo":null,"resets_in_seconds":40037}}"#;

    #[test]
    fn a_usage_limit_body_has_its_reset() {
        assert_eq!(
            usage_limit_details(USAGE_LIMIT_BODY, None, 0),
            Some(ErrorDetails::usage_limit(None, Some(1_788_773_623_000)))
        );
        let body =
            r#"{"error":{"type":"usage_limit_reached","message":"x","resets_in_seconds":60}}"#;
        assert_eq!(
            usage_limit_details(body, None, 1_000),
            Some(ErrorDetails::usage_limit(None, Some(61_000)))
        );
        // No readable reset still reports the limit.
        let body =
            r#"{"error":{"type":"usage_limit_reached","resets_at":"soon","resets_in_seconds":-5}}"#;
        assert_eq!(
            usage_limit_details(body, None, 1_000),
            Some(ErrorDetails::usage_limit(None, None))
        );
    }

    #[test]
    fn a_spend_limit_is_not_a_usage_limit() {
        let body = r#"{"error":{"type":"usage_limit_reached","code":"spend_limit_reached","message":"You've reached your spend limit.","resets_at":1788773623}}"#;
        assert_eq!(usage_limit_details(body, None, 0), None);
        assert_eq!(
            usage_limit_details(body, Some("rate_limit_reached"), 0),
            None
        );
        assert_eq!(classify(Some(429), body), ErrorKind::Permanent);
    }

    #[test]
    fn only_the_plans_own_limit_in_the_header_is_a_usage_limit() {
        let read = |reached| usage_limit_details(USAGE_LIMIT_BODY, Some(reached), 0);
        assert!(read("rate_limit_reached").is_some());
        for reached in [
            "workspace_owner_credits_depleted",
            "workspace_member_credits_depleted",
            "workspace_owner_usage_limit_reached",
            "workspace_member_usage_limit_reached",
            "something_new",
        ] {
            assert_eq!(read(reached), None, "{reached}");
        }
    }

    #[test]
    fn other_error_bodies_are_not_a_usage_limit() {
        for body in [
            "",
            "not json",
            // The words alone don't make it one.
            r#"{"detail":"usage limit"}"#,
            r#"{"error":{"message":"The usage limit has been reached","type":"server_error"}}"#,
            r#"{"error":{"message":"Rate limit reached. Try again in 2s.","type":"rate_limit_error"}}"#,
            r#"{"error":{"message":"Rate limit reached. Try again in 2s.","type":"tokens","code":"rate_limit_exceeded"}}"#,
            // The plan has no Codex at all.
            r#"{"error":{"type":"usage_not_included","message":"Codex is not included in your plan","plan_type":"free"}}"#,
            r#"{"error":{"message":"You exceeded your current quota.","type":"insufficient_quota","code":"insufficient_quota"}}"#,
        ] {
            assert_eq!(usage_limit_details(body, None, 0), None, "{body}");
        }
    }

    #[test]
    fn context_overflow_detected_from_message_on_4xx() {
        assert_eq!(
            classify(
                Some(400),
                "This model's maximum context length is 128000 tokens"
            ),
            ErrorKind::ContextOverflow
        );
        // generic "context" in tool validation must not false-positive
        assert_eq!(
            classify(Some(400), r#"tool_call_id "ctx-1" not found in context"#),
            ErrorKind::Permanent
        );
        // 5xx wins over message sniffing
        assert_eq!(classify(Some(500), "context blah"), ErrorKind::Transient);
    }

    #[test]
    fn registration_rejected_is_permanent_on_the_bus() {
        let err = Error::Remote {
            code: "router/registration_rejected".into(),
            message: "bad token".into(),
            stacktrace: None,
        };
        assert_eq!(classify_bus_error(&err), ErrorKind::Permanent);
        let err = Error::Remote {
            code: "engine/timeout".into(),
            message: "t".into(),
            stacktrace: None,
        };
        assert_eq!(classify_bus_error(&err), ErrorKind::Transient);
    }

    #[test]
    fn bus_error_codes_are_worker_prefixed() {
        match invalid_request("x") {
            Error::Remote { code, .. } => assert_eq!(code, "provider/invalid_request"),
            other => panic!("want Remote, got {other:?}"),
        }
        match upstream_unavailable("x") {
            Error::Remote { code, .. } => assert_eq!(code, "provider/upstream_unavailable"),
            other => panic!("want Remote, got {other:?}"),
        }
    }
}
