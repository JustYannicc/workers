//! One check: `router::goal-check` reads the end of a turn's reply.

use serde_json::{Value, json};

use super::record::{Checked, Goal, tail};
use crate::deps::Deps;
use crate::types::event::Usage;
use crate::types::turn::TurnRecord;

const CHECK_ID: &str = "router::goal-check";
/// The router answers within 100 seconds.
const CHECK_TIMEOUT_MS: u64 = 120_000;
/// The end of a reply that is sent. A check reads the last 24,000 characters
/// and tells the model when there was more, so it has to get more.
const SENT_CHARS: usize = 25_000;

/// The end of the turn's own reply. Its result holds text blocks only, so a
/// model's thoughts are never in it.
pub(super) fn reply(record: &TurnRecord) -> String {
    let text = match &record.result {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(result) => result.to_string(),
    };
    match text.trim() {
        "" => "(The turn ended without a reply.)".to_string(),
        text => tail(text, SENT_CHARS).to_string(),
    }
}

/// Where the chat belongs: the person can have chosen a model for it.
pub(super) async fn scope(deps: &Deps, session_id: &str) -> Vec<String> {
    let metadata = deps.session().await.metadata_of(session_id).await;
    let metadata = metadata.ok().flatten().unwrap_or_default();
    metadata
        .get("project_id")
        .and_then(Value::as_str)
        .filter(|project| !project.is_empty() && *project != crate::projects::NONE)
        .map(|project| format!("project:{project}"))
        .into_iter()
        .collect()
}

/// Whether the chat's model runs on this machine: then its replies stay here,
/// and only such a model checks them. `Err`: nobody can say, so nothing is sent.
async fn stays_here(deps: &Deps, record: &TurnRecord) -> Result<bool, String> {
    let local = async {
        let provider = match &record.options.provider {
            Some(provider) => provider.clone(),
            None => answered_by(deps, record).await?,
        };
        deps.router().await.is_local(&provider).await
    };
    local.await.map_err(|error| {
        let session_id = record.session_id.as_str();
        tracing::warn!(session_id, %error, "no goal check: where the chat's model runs is unknown");
        "it can't be told whether the chat's model runs on this machine".into()
    })
}

/// The provider that wrote the turn's last answer. The router chose one when
/// the chat names only a model, and the answer says which.
async fn answered_by(deps: &Deps, record: &TurnRecord) -> Result<String, String> {
    let entry_id = crate::ids::assistant_entry_id(&record.turn_id, record.step);
    let session = deps.session().await;
    let entry = session.entry(&record.session_id, &entry_id).await;
    let entry = entry.map_err(|error| error.to_string())?;
    let provider = entry
        .as_ref()
        .and_then(|entry| entry["message"]["provider"].as_str());
    provider
        .filter(|provider| !provider.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{entry_id} names no provider"))
}

/// Ask the router's small model whether `text`, the end of `record`'s reply, shows that
/// the goal is met. `Err`: nobody could check, and why. What it cost counts as the chat's.
pub(super) async fn check(
    deps: &Deps,
    goal: &Goal,
    record: &TurnRecord,
    text: &str,
    scope: &[String],
) -> Result<Checked, String> {
    let mut payload = json!({ "goal": goal.objective, "text": text });
    if !scope.is_empty() {
        payload["scope"] = json!(scope);
    }
    if stays_here(deps, record).await? {
        payload["local_only"] = json!(true);
    }
    let call = iii_sdk::protocol::CallRequest {
        function_id: CHECK_ID.into(),
        payload,
        action: None,
        timeout_ms: Some(CHECK_TIMEOUT_MS),
    };
    let answer = match deps.iii.call(call).await {
        Ok(answer) => answer,
        Err(iii_sdk::Error::Remote { code, .. })
            if code.eq_ignore_ascii_case("function_not_found") =>
        {
            return Err("it needs a running llm-router that is up to date".into());
        }
        Err(iii_sdk::Error::Remote { code, .. }) if code == "router/no_model" => {
            return Err("no model could answer".into());
        }
        Err(iii_sdk::Error::Remote { code, .. }) if code == "router/bad_answer" => {
            return Err("the model gave no usable answer".into());
        }
        Err(error) => {
            return Err(crate::description::one_line(&error.to_string(), 200));
        }
    };
    let usage = serde_json::from_value::<Usage>(answer["usage"].clone()).ok();
    if let (Some(model), Some(usage)) = (answer["model"].as_str(), usage.as_ref()) {
        crate::usage_daily::record_check(deps, &goal.session_id, model, usage).await;
    }
    let reason = answer["reason"].as_str().unwrap_or_default();
    let reason = crate::description::one_line(reason, 300);
    // `met` has to be there, also as `null`: a missing one is no verdict.
    let met = match answer.get("met") {
        Some(Value::Null) => None,
        Some(Value::Bool(met)) => Some(*met),
        _ => return Err("the check gave no verdict".into()),
    };
    if reason.is_empty() {
        return Err("the check gave no reason".into());
    }
    let cost = usage.and_then(|usage| usage.cost_usd).unwrap_or_default();
    Ok(Checked {
        met,
        asks: answer["asks"] == true,
        reason,
        cost_micros: (cost * 1_000_000.0).round().max(0.0) as u64,
    })
}
