//! An agent's answer that its account's limit is used up. Three signs are read, never
//! the words alone: ACP's "Quota exceeded" error
//! (<https://agentclientprotocol.com/rfds/quotas-and-limits>), Codex's own name for it,
//! which codex-acp sends before it knows that error, and Qwen Code's. An agent that only
//! says it, or answers a plain "too many requests", fails its turn like any other error.
//!
//! Each is a usage limit only with the time it resets. Codex says the same of a missing
//! plan, an empty balance and an API key's spend cap, with no time, and waiting fixes
//! none of those.

use std::time::SystemTime;

use serde_json::Value;

use crate::report::{Failure, FailureDetails};
use crate::rpc::RpcError;
use crate::uploads::civil_from_days;

mod times;
pub(crate) use times::rfc3339_ms;

/// Still marked unstable in ACP's schema. An agent may send it without
/// advertising the `quota` capability.
pub const QUOTA_EXCEEDED: i64 = -32003;

/// Codex's name for it (`CodexErrorInfo`), in `data.codexErrorInfo`.
const CODEX_LIMIT: &str = "usageLimitExceeded";

/// The harness's code for a turn that ended on a used-up limit.
pub const USAGE_LIMIT_CODE: &str = "llm.usage_limit";
const MINUTE_MS: u64 = 60_000;

/// The words a turn fails with when its prompt failed with `error`, and what
/// it reports when that is a usage limit that resets; nothing for any other
/// error. `zone`: the agent's own `TZ`, which its times in words are in.
pub fn exceeded(error: &RpcError, zone: Option<&str>) -> Option<(String, Option<Failure>)> {
    let RpcError::Remote {
        code,
        message,
        data,
    } = error
    else {
        return None;
    };
    let data = data.as_ref();
    let text = |key: &str| data?.get(key)?.as_str();
    let codex = text("codexErrorInfo") == Some(CODEX_LIMIT);
    // codex-acp 2.13.0 puts Codex's sentence there, and "Internal error" in front.
    let codexs = text("message").filter(|said| codex && !said.trim().is_empty());
    let message = codexs.unwrap_or(message);
    let resets_at_ms = if *code == QUOTA_EXCEEDED || codex {
        let named = text("resetsAt").and_then(rfc3339_ms);
        // The agent doesn't inherit the worker's `TZ`. In another zone its words are
        // another time than they seem, so they name none.
        let ours = std::env::var("TZ").ok();
        named.or_else(|| {
            let same = zone == ours.as_deref();
            same.then(|| times::codex_ms(message, SystemTime::now()))?
        })
    } else {
        qwen_reset(data?)?
    };
    let failure = resets_at_ms.map(|resets_at_ms| Failure {
        code: USAGE_LIMIT_CODE.to_string(),
        retryable: false,
        details: Some(FailureDetails {
            usage_limit: true,
            resets_at_ms: Some(resets_at_ms),
        }),
    });
    // Only the sentence: the data is ids and a time, not for a person.
    let words = match message.trim() {
        "" => "The agent's account has no quota left.",
        sentence => sentence,
    };
    Some((words.to_string(), failure))
}

/// The words a turn of `agent` fails with at its limit, and what it reports.
/// Without a time for the reset both leave it out.
pub(crate) fn used_up(agent: &str, resets_at_ms: Option<u64>) -> (String, Failure) {
    let reset = resets_at_ms
        .map(|at| format!(" It resets on {}.", minute(at)))
        .unwrap_or_default();
    let failure = Failure {
        code: USAGE_LIMIT_CODE.to_string(),
        retryable: false,
        details: Some(FailureDetails {
            usage_limit: true,
            resets_at_ms,
        }),
    };
    (format!("{agent}'s usage limit is reached.{reset}"), failure)
}

/// What a turn fails with whose agent told of a limit in its error's `data`,
/// as iii's own adapters do: `usage_limit`, false where trying again helps,
/// and `resets_at_ms` when that is known. The words stay the agent's.
pub(crate) fn told(error: &RpcError) -> Option<(String, Option<Failure>)> {
    let RpcError::Remote {
        message,
        data: Some(data),
        ..
    } = error
    else {
        return None;
    };
    let usage_limit = data["usage_limit"].as_bool()?;
    let resets_at_ms = data["resets_at_ms"].as_u64();
    let reset = resets_at_ms.map(|at| format!(" It resets on {}.", minute(at)));
    let failure = usage_limit.then(|| Failure {
        code: USAGE_LIMIT_CODE.to_string(),
        retryable: false,
        details: Some(FailureDetails {
            usage_limit,
            resets_at_ms,
        }),
    });
    let words = message.trim();
    let words = match reset {
        Some(reset) => format!("{}{reset}", sentence(words)),
        None => words.to_string(),
    };
    Some((words, failure))
}

/// `words` with an end, so that another sentence can follow.
pub(crate) fn sentence(words: &str) -> String {
    match words.ends_with(['.', '!', '?', '…']) {
        true => words.to_string(),
        false => format!("{words}."),
    }
}

/// The first full minute that isn't before `ms`: `2026-11-09 at 01:05 UTC`.
fn minute(ms: u64) -> String {
    let minutes = ms.div_ceil(MINUTE_MS);
    let (year, month, day) = civil_from_days((minutes / (24 * 60)) as i64);
    let (hour, minute) = (minutes / 60 % 24, minutes % 60);
    format!("{year:04}-{month:02}-{day:02} at {hour:02}:{minute:02} UTC")
}

/// The reset in a Qwen Code error whose `data.subscriptionQuota` says the
/// subscription's credits are used up, if it names one (`resetAt`, unix
/// seconds); nothing when the error isn't that. Qwen Code sets the field only
/// for its subscription's own answer, never for a rate limit.
fn qwen_reset(data: &Value) -> Option<Option<u64>> {
    let quota = data.get("subscriptionQuota")?;
    if quota.get("type").and_then(Value::as_str) != Some("subscription_quota") {
        return None;
    }
    let seconds = quota.get("resetAt").and_then(Value::as_u64);
    Some(
        seconds
            .filter(|at| *at > 0)
            .and_then(|at| at.checked_mul(1000)),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// An agent in the worker's own time zone.
    fn exceeded(error: &RpcError) -> Option<(String, Option<Failure>)> {
        super::exceeded(error, std::env::var("TZ").ok().as_deref())
    }

    fn remote(code: i64, message: &str, data: Option<Value>) -> RpcError {
        RpcError::Remote {
            code,
            message: message.into(),
            data,
        }
    }

    #[test]
    fn quota_exceeded_is_a_used_up_limit_with_its_reset() {
        let data =
            json!({"poolId": "plan", "meterId": "primary", "resetsAt": "2026-10-06T18:00:00Z"});
        let (words, failure) =
            exceeded(&remote(QUOTA_EXCEEDED, "5-hour limit reached", Some(data))).unwrap();
        assert_eq!(
            serde_json::to_value(failure).unwrap(),
            json!({"code": "llm.usage_limit", "retryable": false,
                "details": {"usage_limit": true, "resets_at_ms": 1_791_309_600_000_u64}})
        );
        assert_eq!(words, "5-hour limit reached");
    }

    #[test]
    fn without_a_readable_reset_only_the_words_are_left() {
        for data in [
            None,
            Some(Value::Null),
            Some(json!("soon")),
            Some(json!({"poolId": "plan"})),
            Some(json!({"resetsAt": null})),
            Some(json!({"resetsAt": 1_791_309_600})),
            Some(json!({"resetsAt": "tomorrow"})),
        ] {
            // A missing plan or an empty balance looks like this.
            let said = exceeded(&remote(QUOTA_EXCEEDED, "used up", data.clone()));
            assert_eq!(said, Some(("used up".to_string(), None)), "{data:?}");
        }
        let (words, _) = exceeded(&remote(QUOTA_EXCEEDED, " ", None)).unwrap();
        assert_eq!(words, "The agent's account has no quota left.");
    }

    #[cfg(unix)]
    #[test]
    fn codexs_limit_resets_when_its_sentence_says() {
        let words = "You've hit your usage limit. Try again at Dec 27th, 2026 6:49 AM.";
        let named = json!({"message": words, "codexErrorInfo": CODEX_LIMIT});
        for error in [
            // codex-acp 2.13.0 and 2.18.0.
            remote(-32603, "Internal error", Some(named)),
            remote(QUOTA_EXCEEDED, words, None),
        ] {
            let (said, failure) = exceeded(&error).unwrap();
            let failure = failure.expect("it resets");
            assert_eq!(
                (said.as_str(), failure.code.as_str()),
                (words, USAGE_LIMIT_CODE)
            );
            let resets_at_ms = failure.details.unwrap().resets_at_ms;
            assert_eq!(resets_at_ms, times::codex_ms(words, SystemTime::now()));
        }
        // Its clock isn't the worker's: the words stay, without a time.
        let elsewhere = super::exceeded(&remote(QUOTA_EXCEEDED, words, None), Some("Mars/Base"));
        assert_eq!(elsewhere, Some((words.to_string(), None)));
        // No plan, or no credits: nothing resets.
        let later = "You've hit your usage limit. Upgrade to Plus or try again later.";
        let named = json!({"message": later, "codexErrorInfo": CODEX_LIMIT});
        let said = exceeded(&remote(-32603, "Internal error", Some(named)));
        assert_eq!(said, Some((later.to_string(), None)));
        // The same words with another name are another error.
        let named = json!({"message": words, "codexErrorInfo": "serverOverloaded"});
        assert_eq!(exceeded(&remote(-32603, words, Some(named))), None);
    }

    #[test]
    fn qwen_codes_used_up_credits_are_a_limit() {
        let words = "You've used up your weekly credits.";
        let used_up = |quota: Value| {
            let data = json!({"details": words, "subscriptionQuota": quota});
            exceeded(&remote(-32603, words, Some(data)))
        };
        let quota =
            json!({"type": "subscription_quota", "memberType": "plus", "resetAt": 1_791_309_600});
        let (said, failure) = used_up(quota).unwrap();
        let failure = failure.unwrap();
        assert_eq!(failure.code, USAGE_LIMIT_CODE);
        assert_eq!(
            failure.details.unwrap().resets_at_ms,
            Some(1_791_309_600_000)
        );
        assert_eq!(said, words);
        for reset in [json!(null), json!(0), json!(-5), json!("soon")] {
            let quota = json!({"type": "subscription_quota", "resetAt": reset});
            assert_eq!(used_up(quota), Some((words.to_string(), None)), "{reset}");
        }
        for quota in [json!(null), json!({}), json!({"type": "other"})] {
            assert_eq!(used_up(quota.clone()), None, "{quota}");
        }
    }

    #[test]
    fn a_limit_an_adapter_tells_of_keeps_its_words() {
        let error = |data: serde_json::Value| RpcError::Remote {
            code: -32603,
            message: "Usage limit exceeded".into(),
            data: Some(data),
        };
        let used = json!({"usage_limit": true, "resets_at_ms": 1_794_186_300_000_u64});
        let (words, failure) = told(&error(used)).unwrap();
        assert!(
            words.starts_with("Usage limit exceeded. It resets on 2026-11-09 at"),
            "{words}"
        );
        let failure = failure.unwrap();
        assert_eq!(
            (failure.code.as_str(), failure.retryable),
            (USAGE_LIMIT_CODE, false)
        );
        assert_eq!(
            failure.details.unwrap().resets_at_ms,
            Some(1_794_186_300_000)
        );
        // Busy for now: no used-up limit, and no JSON in the words.
        let busy = told(&error(json!({"usage_limit": false}))).unwrap();
        assert_eq!(busy, ("Usage limit exceeded".to_string(), None));
        assert_eq!(told(&error(json!({"details": "x"}))), None);
    }

    #[test]
    fn a_used_up_limit_names_its_reset_only_when_it_is_known() {
        let (words, failure) = used_up("Fake", Some(1_794_186_300_000));
        assert_eq!(
            words,
            "Fake's usage limit is reached. It resets on 2026-11-09 at 01:05 UTC."
        );
        assert_eq!(
            serde_json::to_value(failure).unwrap(),
            json!({"code": "llm.usage_limit", "retryable": false,
                "details": {"usage_limit": true, "resets_at_ms": 1_794_186_300_000_u64}})
        );
        let (words, failure) = used_up("Fake", None);
        assert_eq!(words, "Fake's usage limit is reached.");
        assert_eq!(
            serde_json::to_value(failure).unwrap()["details"],
            json!({"usage_limit": true})
        );
        // Never a minute that is too early.
        assert_eq!(minute(1_794_186_300_001), "2026-11-09 at 01:06 UTC");
    }

    #[test]
    fn no_other_error_is_a_limit_whatever_it_says() {
        for error in [
            // Only words.
            remote(-32603, "You've hit your usage limit.", None),
            // What Gemini CLI sends for a busy moment and a used-up day alike.
            remote(429, "Rate limit exceeded. Try again later.", None),
            // Goose's empty prepaid balance: a bill, not a limit that resets.
            remote(
                -32603,
                "Please add credits.",
                Some(json!({"reason": "credits_exhausted"})),
            ),
            // ACP's "Overloaded", and its sign-in.
            remote(-32004, "Overloaded", None),
            remote(RpcError::AUTH_REQUIRED, "Authentication required", None),
            RpcError::Closed,
        ] {
            assert_eq!(exceeded(&error), None, "{error:?}");
        }
    }
}
