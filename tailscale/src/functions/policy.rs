//! `tailscale::policy::*`: the tailnet's access policy file.
//!
//! A wrong policy can cut a person off from their own machines, so saving is
//! guarded three ways:
//!
//! 1. **Validated first.** `set` and `rollback` run the policy and its tests
//!    through the API's validator, plus the operator's
//!    `api.policy_required_tests`, and save nothing when any fails.
//! 2. **No lost update.** `set` takes the `etag` `policy::get` returned and
//!    refuses when the policy changed since.
//! 3. **One-call rollback.** Before saving, the version being replaced is kept
//!    in a `state` scope this worker claims (`state::claim-namespace`), which the
//!    public `state::*` functions no longer reach; `rollback` puts it back with
//!    the id `set` returned, validating it like any save. Nothing is saved when
//!    it cannot be kept.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{FunctionSpec, register_api_fn, spec};
use crate::api::{Api, Body, HUJSON, Request, WORKER_NAME, hujson};

pub const GET_ID: &str = "tailscale::policy::get";
pub const VALIDATE_ID: &str = "tailscale::policy::validate";
pub const PREVIEW_ID: &str = "tailscale::policy::preview";
pub const SET_ID: &str = "tailscale::policy::set";
pub const ROLLBACK_ID: &str = "tailscale::policy::rollback";

const GET_DESC: &str =
    "Read the tailnet's access policy file as HuJSON text, with the etag policy::set needs.";
const VALIDATE_DESC: &str = "Check a policy file without saving it: Tailscale parses it and runs its tests, plus the worker's required tests. Changes nothing.";
const PREVIEW_DESC: &str = "Show which rules of a policy file (not saved) would match a user (type=user, preview_for=login) or a destination (type=ipport, preview_for=100.64.0.1:22). Changes nothing.";
const SET_DESC: &str = "Save a new access policy. It is validated first (its tests and the worker's required tests) and nothing is saved if any fails; `etag` from policy::get makes it refuse when someone changed the policy since. The replaced version is kept: policy::rollback with the returned rollback_id restores it. A policy can cut devices off, including the one you are on.";
const ROLLBACK_DESC: &str = "Restore the policy that the last policy::set replaced, by the rollback_id it returned. Refuses when the policy was changed again since, unless force=true. The version it replaces is kept in turn.";

const SCOPE: &str = "tailscale-policy";

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct GetInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct GetOutput {
    /// The policy file, HuJSON, exactly as stored.
    pub policy: String,
    /// Version tag; pass it to policy::set.
    pub etag: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PolicyInput {
    /// A whole policy file, HuJSON or JSON.
    pub policy: String,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TestFailure {
    /// The source the test ran as (a user, group, tag or address).
    pub src: String,
    /// What failed; any error makes the policy invalid.
    pub errors: Vec<String>,
    /// Warnings, which do not stop a save (for example a group not synced yet).
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ValidateOutput {
    /// Whether the policy parses and every test passes.
    pub valid: bool,
    /// Tailscale's summary when it does not.
    pub message: Option<String>,
    /// Failing tests, per source.
    pub failures: Vec<TestFailure>,
    /// How many of the worker's required tests were run with it.
    pub required_tests: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PreviewType {
    /// Rules matching a user (`preview_for` is a login name).
    User,
    /// Rules matching a destination (`preview_for` is `ip:port`).
    Ipport,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PreviewInput {
    /// A whole policy file, HuJSON or JSON.
    pub policy: String,
    /// `user` or `ipport`.
    #[serde(rename = "type")]
    pub kind: PreviewType,
    /// A login name, or `ip:port`.
    pub preview_for: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RuleMatch {
    /// Users (or sources) the rule covers.
    pub users: Vec<String>,
    /// Destinations and ports it allows.
    pub ports: Vec<String>,
    /// Line of the rule in the policy file.
    pub line: Option<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PreviewOutput {
    /// Rules that match.
    pub matches: Vec<RuleMatch>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetInput {
    /// The whole new policy file, HuJSON or JSON; saved exactly as given.
    pub policy: String,
    /// The etag policy::get returned; the save is refused when the policy changed since.
    pub etag: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RollbackInput {
    /// The rollback_id policy::set (or a previous rollback) returned.
    pub rollback_id: String,
    /// Restore even though the policy was changed again since.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SaveOutput {
    /// The validation the save passed.
    pub validation: ValidateOutput,
    /// The new version's etag; absent when the API did not say (read it with policy::get).
    pub etag: Option<String>,
    /// Pass to policy::rollback to restore the version this replaced.
    pub rollback_id: String,
    /// The replaced version's etag.
    pub previous_etag: String,
}

/// The version a save replaced, kept for rollback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    id: String,
    policy: String,
    etag: String,
    /// The etag of the version that replaced it; a different current etag means someone changed it since.
    replaced_by: Option<String>,
    kept_at: u64,
    /// Which tailnet saved it ([`tailnet_identity`]). `tailnet: "-"` names whichever tailnet
    /// the credentials reach; a version kept on another is never restored, even with force.
    #[serde(default)]
    tailnet: String,
}

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<GetInput, GetOutput>(GET_ID, GET_DESC),
        spec::<PolicyInput, ValidateOutput>(VALIDATE_ID, VALIDATE_DESC),
        spec::<PreviewInput, PreviewOutput>(PREVIEW_ID, PREVIEW_DESC),
        spec::<SetInput, SaveOutput>(SET_ID, SET_DESC),
        spec::<RollbackInput, SaveOutput>(ROLLBACK_ID, ROLLBACK_DESC),
    ]
}

pub fn register(iii: &IIIClient, api: &Arc<Api>) {
    // Claim the rollback scope at start, so nothing can be put there before the first save.
    let claiming = api.clone();
    tokio::spawn(async move {
        if let Err(error) = claim(&claiming).await {
            tracing::warn!(%error, "the policy rollback scope is not claimed yet; the first save claims it");
        }
    });
    register_api_fn!(iii, api, GET_ID, GET_DESC, GetInput, get);
    register_api_fn!(iii, api, VALIDATE_ID, VALIDATE_DESC, PolicyInput, validate);
    register_api_fn!(iii, api, PREVIEW_ID, PREVIEW_DESC, PreviewInput, preview);
    register_api_fn!(iii, api, SET_ID, SET_DESC, SetInput, set);
    register_api_fn!(
        iii,
        api,
        ROLLBACK_ID,
        ROLLBACK_DESC,
        RollbackInput,
        rollback
    );
}

fn hujson_body(policy: &str) -> Body {
    Body::Text {
        content_type: HUJSON,
        text: policy.to_string(),
    }
}

pub async fn get(api: &Api, _: GetInput) -> Result<GetOutput, String> {
    let mut request = Request::get(api.tailnet_path("/acl"));
    request.accept = Some(HUJSON);
    let response = api.send(request).await?;
    let policy = match response.body {
        Value::String(text) => text,
        Value::Null => String::new(),
        other => serde_json::to_string_pretty(&other).unwrap_or_default(),
    };
    let etag = response
        .etag
        .ok_or("api_error: the admin API answered the policy without an etag")?;
    Ok(GetOutput { policy, etag })
}

pub async fn validate(api: &Api, input: PolicyInput) -> Result<ValidateOutput, String> {
    let required = api.settings().policy_required_tests;
    let body = if required.is_empty() {
        hujson_body(&input.policy)
    } else {
        let mut parsed = match hujson::parse(&input.policy) {
            Ok(parsed) => parsed,
            Err(error) => return Ok(invalid(error, required.len())),
        };
        let Some(object) = parsed.as_object_mut() else {
            return Ok(invalid(
                "invalid_policy: a policy file is an object".into(),
                required.len(),
            ));
        };
        let tests = object.entry("tests").or_insert_with(|| json!([]));
        match tests.as_array_mut() {
            Some(list) => list.extend(required.iter().cloned()),
            None => {
                return Ok(invalid(
                    "invalid_policy: `tests` must be a list".into(),
                    required.len(),
                ));
            }
        }
        Body::Json(parsed)
    };
    let mut request = Request::new(reqwest::Method::POST, api.tailnet_path("/acl/validate"));
    request.body = body;
    match api.send(request).await {
        Ok(response) => Ok(read_validation(&response.body, required.len())),
        // The validator answers a policy that does not parse with 400.
        Err(error) if error.starts_with("invalid_request:") => Ok(invalid(error, required.len())),
        Err(error) => Err(error),
    }
}

fn invalid(message: String, required_tests: usize) -> ValidateOutput {
    ValidateOutput {
        valid: false,
        message: Some(message),
        failures: Vec::new(),
        required_tests,
    }
}

fn read_validation(body: &Value, required_tests: usize) -> ValidateOutput {
    let message = body
        .get("message")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .map(ToOwned::to_owned);
    let failures: Vec<TestFailure> = body
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|item| TestFailure {
            src: item
                .get("user")
                .or_else(|| item.get("src"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            errors: super::devices::strings(item, "errors"),
            warnings: super::devices::strings(item, "warnings"),
        })
        .collect();
    // A message with per-source findings is a summary of them ("warning(s) found"); one
    // without any is a failure of its own.
    let errors = failures.iter().any(|f| !f.errors.is_empty());
    let unexplained = message.is_some() && failures.is_empty();
    ValidateOutput {
        valid: !errors && !unexplained,
        message,
        failures,
        required_tests,
    }
}

pub async fn preview(api: &Api, input: PreviewInput) -> Result<PreviewOutput, String> {
    let kind = match input.kind {
        PreviewType::User => "user",
        PreviewType::Ipport => "ipport",
    };
    let mut request = Request::new(reqwest::Method::POST, api.tailnet_path("/acl/preview"))
        .query("type", kind)
        .query("previewFor", input.preview_for);
    request.body = hujson_body(&input.policy);
    let response = api.send(request).await?;
    let matches = response
        .body
        .get("matches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|m| RuleMatch {
            users: super::devices::strings(m, "users"),
            ports: super::devices::strings(m, "ports"),
            line: m.get("lineNumber").and_then(Value::as_u64),
        })
        .collect();
    Ok(PreviewOutput { matches })
}

pub async fn set(api: &Api, input: SetInput) -> Result<SaveOutput, String> {
    save(api, input.policy, Some(input.etag)).await
}

pub async fn rollback(api: &Api, input: RollbackInput) -> Result<SaveOutput, String> {
    let (kept, _) = read_kept(api).await?.ok_or(
        "nothing_to_roll_back: no policy saved by this worker has been kept on this tailnet",
    )?;
    if kept.tailnet.is_empty() {
        return Err(
            "conflict: the kept version predates the record of which tailnet saved it; it is not restored, even with force=true"
                .to_string(),
        );
    }
    if kept.tailnet != tailnet_identity(api).await? {
        return Err(
            "conflict: the kept version was saved on another tailnet; it is not restored, even with force=true"
                .to_string(),
        );
    }
    if kept.id != input.rollback_id.trim() {
        return Err(format!(
            "conflict: `{}` is not the version kept for rollback; the last save's rollback_id is `{}`",
            input.rollback_id, kept.id
        ));
    }
    let expected = if input.force {
        None
    } else {
        kept.replaced_by.clone()
    };
    if !input.force && expected.is_none() {
        return Err(
            "conflict: the last save did not finish recording what it saved; check policy::get and pass force=true"
                .to_string(),
        );
    }
    save(api, kept.policy, expected).await
}

/// Validate, check the version, keep what is replaced, then save.
async fn save(
    api: &Api,
    policy: String,
    expected_etag: Option<String>,
) -> Result<SaveOutput, String> {
    let validation = validate(
        api,
        PolicyInput {
            policy: policy.clone(),
        },
    )
    .await?;
    if !validation.valid {
        return Err(format!(
            "policy_invalid: nothing was saved. {}{}",
            validation.message.clone().unwrap_or_default(),
            validation
                .failures
                .iter()
                .map(|f| format!(" [{}: {}]", f.src, f.errors.join("; ")))
                .collect::<String>()
        ));
    }
    let current = get(api, GetInput {}).await?;
    if let Some(expected) = &expected_etag
        && expected != &current.etag
    {
        return Err(format!(
            "conflict: the policy changed since it was read (etag {} is now {}); nothing was saved. Read it again with policy::get",
            expected, current.etag
        ));
    }
    let id = rollback_id(&current.policy, &current.etag);
    let previous = read_kept(api).await?;
    let kept = Kept {
        id: id.clone(),
        policy: current.policy,
        etag: current.etag.clone(),
        replaced_by: None,
        kept_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        tailnet: tailnet_identity(api).await?,
    };
    write_kept(api, previous.as_ref().map(|(_, stored)| stored), &kept).await?;
    let written = serde_json::to_value(&kept).expect("kept policy serializes");

    let mut request = Request::new(reqwest::Method::POST, api.tailnet_path("/acl"));
    request.body = hujson_body(&policy);
    request.accept = Some(HUJSON);
    request.if_match = Some(current.etag.clone());
    let response = match api.send(request).await {
        Ok(response) => response,
        Err(error) => {
            // When nothing was saved, the earlier rollback point is the right one. After a
            // timeout or a 5xx the save may have landed, so the version it replaced stays
            // kept (rolling back to an unchanged policy changes nothing).
            if !may_have_landed(&error)
                && let Some((previous, _)) = &previous
            {
                let _ = write_kept(api, Some(&written), previous).await;
            }
            return Err(error);
        }
    };
    let etag = match response.etag {
        Some(etag) => Some(etag),
        // Saved either way; without the new etag, rollback asks for force=true.
        None => get(api, GetInput {}).await.ok().map(|read| read.etag),
    };
    if let Some(etag) = &etag {
        // Best effort: without it, rollback still works but asks for force=true.
        let recorded = Kept {
            replaced_by: Some(etag.clone()),
            ..kept.clone()
        };
        let _ = write_kept(api, Some(&written), &recorded).await;
    }
    Ok(SaveOutput {
        validation,
        etag,
        rollback_id: id,
        previous_etag: current.etag,
    })
}

/// The save reached the admin API and its outcome is unknown: no answer, or a 5xx.
/// Anything else (a 4xx, no credential, an unreachable token endpoint) saved nothing.
fn may_have_landed(error: &str) -> bool {
    error.starts_with("unavailable: the Tailscale admin API")
        || error.starts_with("unavailable: reading the admin API's answer")
}

fn rollback_id(policy: &str, etag: &str) -> String {
    let digest = Sha256::new()
        .chain_update(policy.as_bytes())
        .chain_update([0])
        .chain_update(etag.as_bytes())
        .finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Which tailnet a kept version belongs to. A tailnet named in `api.tailnet` is that name: the
/// API refuses its paths to credentials of another. For `-` (whichever tailnet the credentials
/// reach), its MagicDNS domain, read from its own devices; when that cannot be read, nothing is
/// saved or restored, rather than tie a version to something that does not tell tailnets apart.
async fn tailnet_identity(api: &Api) -> Result<String, String> {
    let named = api.settings().tailnet.trim().to_ascii_lowercase();
    if named != "-" {
        return Ok(format!("name:{named}"));
    }
    let unknown = |why: String| {
        format!(
            "rollback_unavailable: which tailnet the credentials reach could not be read ({why}); name it in api.tailnet, or let the credentials read devices. Nothing was changed"
        )
    };
    let answer = api
        .send(Request::get(api.tailnet_path("/devices")))
        .await
        .map_err(unknown)?;
    answer
        .body
        .get("devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        // A device shared in from another tailnet carries that tailnet's name.
        .filter(|device| device.get("isExternal").and_then(Value::as_bool) != Some(true))
        .filter_map(|device| device.get("name").and_then(Value::as_str))
        .find_map(|name| name.trim_end_matches('.').split_once('.'))
        .map(|(_, domain)| format!("tailnet:{}", domain.to_ascii_lowercase()))
        .ok_or_else(|| unknown("it has no device of its own to tell it by".to_string()))
}

fn state_key(api: &Api) -> String {
    format!("previous:{}", api.settings().tailnet)
}

/// Make the scope this worker's alone, so no other worker can plant a version to "roll back" to.
/// Takes the scope out of the public `state::*` functions, then, once per tailnet,
/// drops a record that was there before: it may have been written while the scope
/// was still public. A marker says the cleanup ran, so a cleanup cut short by a
/// failure runs again on the next call instead of trusting what it left.
pub async fn claim(api: &Api) -> Result<(), String> {
    let unavailable = |error: String| {
        format!(
            "rollback_unavailable: the state worker could not reserve a place for the previous policy ({error}); nothing was saved"
        )
    };
    let call = |function: &str, payload: Value| {
        (api.engine())(format!("{WORKER_NAME}::state::{function}"), payload)
    };
    (api.engine())(
        "state::claim-namespace".to_string(),
        json!({ "functions_prefix": WORKER_NAME, "scopes": [SCOPE] }),
    )
    .await
    .map_err(unavailable)?;
    let marker = format!("clean:{}", api.settings().tailnet);
    let cleaned = call("get", json!({ "scope": SCOPE, "key": marker }))
        .await
        .map_err(unavailable)?;
    if !cleaned.is_null() {
        return Ok(());
    }
    let key = state_key(api);
    let found = call("get", json!({ "scope": SCOPE, "key": key }))
        .await
        .map_err(unavailable)?;
    if !found.is_null() {
        call(
            "compare-and-set",
            json!({ "scope": SCOPE, "key": key, "expected": found, "value": null }),
        )
        .await
        .map_err(unavailable)?;
    }
    call(
        "compare-and-set",
        json!({ "scope": SCOPE, "key": marker, "value": true }),
    )
    .await
    .map_err(unavailable)?;
    Ok(())
}

/// The kept version, and the record as stored: a compare-and-set compares against that, which a
/// record of an older shape would not equal once read and written again.
async fn read_kept(api: &Api) -> Result<Option<(Kept, Value)>, String> {
    claim(api).await?;
    let value = (api.engine())(
        format!("{WORKER_NAME}::state::get"),
        json!({ "scope": SCOPE, "key": state_key(api) }),
    )
    .await
    .map_err(|error| format!("rollback_unavailable: reading the kept policy failed: {error}"))?;
    if value.is_null() {
        return Ok(None);
    }
    serde_json::from_value(value.clone())
        .map(|kept| Some((kept, value)))
        .map_err(|error| format!("rollback_unavailable: the kept policy is unreadable: {error}"))
}

async fn write_kept(api: &Api, expected: Option<&Value>, kept: &Kept) -> Result<(), String> {
    let mut payload = json!({
        "scope": SCOPE,
        "key": state_key(api),
        "value": serde_json::to_value(kept).expect("kept policy serializes"),
    });
    if let Some(expected) = expected {
        payload["expected"] = expected.clone();
    }
    let answer = (api.engine())(format!("{WORKER_NAME}::state::compare-and-set"), payload)
        .await
        .map_err(|error| {
            format!("rollback_unavailable: keeping the previous policy failed ({error}); nothing was saved")
        })?;
    if answer.get("swapped").and_then(Value::as_bool) != Some(true) {
        return Err(
            "conflict: another save of the policy is under way; nothing was saved".to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_reads_failures() {
        let out = read_validation(&json!({}), 0);
        assert!(out.valid);
        let out = read_validation(
            &json!({"message": "test(s) failed", "data": [{"user": "tag:tv", "errors": ["tag:hub:49134 should be denied"]}]}),
            2,
        );
        assert!(!out.valid);
        assert_eq!(out.failures[0].src, "tag:tv");
        assert_eq!(out.required_tests, 2);
        // Warnings alone do not stop a save.
        let out = read_validation(
            &json!({"message": "warning(s) found", "data": [{"user": "group:eng", "warnings": ["group not synced"]}]}),
            0,
        );
        assert!(out.valid);
        assert_eq!(out.failures[0].warnings, vec!["group not synced"]);
        // A message with nothing behind it is a failure.
        assert!(!read_validation(&json!({"message": "something is wrong"}), 0).valid);
    }

    #[test]
    fn only_an_unanswered_save_may_have_landed() {
        assert!(may_have_landed(
            "unavailable: the Tailscale admin API answered 503"
        ));
        assert!(may_have_landed(
            "unavailable: the Tailscale admin API did not answer: timeout"
        ));
        for nothing_sent in [
            "conflict: the Tailscale admin API answered 412",
            "api_error: the Tailscale admin API answered 418",
            "no_credentials: …",
            "secret_unavailable: …",
            "unavailable: the OAuth token endpoint did not answer: …",
        ] {
            assert!(!may_have_landed(nothing_sent), "{nothing_sent}");
        }
    }

    #[test]
    fn rollback_ids_are_short_and_stable() {
        let id = rollback_id("{}", "\"e1\"");
        assert_eq!(id.len(), 16);
        assert_eq!(id, rollback_id("{}", "\"e1\""));
        assert_ne!(id, rollback_id("{ }", "\"e1\""));
    }
}
