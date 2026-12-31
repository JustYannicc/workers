//! The secrets worker's side of it: whether a value is meant for GitHub at all, and
//! the value itself. It is in no error, and nothing here logs it.

use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient};
use serde_json::{Value, json};

use crate::functions::collaborators::CANNOT_TELL;
use crate::reads::gh::failure;
use crate::repo::ValueFrom;
use crate::token;

const STATUS: &str = "secrets::status";
const GET: &str = "secrets::get";
const RESOLVE: &str = "secrets::resolve";
const DELETE: &str = "secrets::delete";
const TIMEOUT_MS: u64 = 3_000;

/// The code for one that this worker signs in with.
pub(super) const OWN_SIGN_IN: &str = "own_sign_in";
pub(super) const OWN_SIGN_IN_WORDS: &str =
    "That is what this worker signs in to GitHub with, and it goes to no repository.";

/// Asks the secrets worker. Its own words are not handed on.
async fn asked(iii: &IIIClient, function: &str, payload: Value) -> Result<Value, Error> {
    let request = CallRequest {
        function_id: function.into(),
        payload,
        action: None,
        timeout_ms: Some(TIMEOUT_MS),
    };
    iii.call(request).await.map_err(|error| match error {
        Error::Remote { code, .. } if !code.eq_ignore_ascii_case("function_not_found") => {
            failure("secrets_refused", "The secrets worker said no.")
        }
        _ => failure("secrets_unavailable", "The secrets worker doesn't answer."),
    })
}

/// Whether `mark` is one that the secrets worker makes.
pub(super) fn is_mark(mark: &str) -> bool {
    let is_hex = |sign: u8| sign.is_ascii_digit() || (b'a'..=b'f').contains(&sign);
    mark.len() == 16 && mark.bytes().all(is_hex)
}

/// What tells the value there from another one, when a repository can have it: this
/// worker alone may read it, no worker made it for itself, and it is not what this one
/// signs in with. Names prove nothing, so none of it goes by them.
pub(super) async fn mark_of(
    iii: &IIIClient,
    from: &ValueFrom,
    signs_in_with: &str,
) -> Result<String, Error> {
    let own = token::reference(signs_in_with).and_then(Result::ok);
    if own.is_some_and(|own| own == from.as_str()) {
        return Err(failure(OWN_SIGN_IN, OWN_SIGN_IN_WORDS));
    }
    let status = asked(iii, STATUS, json!({})).await?;
    let asked_for = json!({ "name": from.name(), "store": "vault" });
    let said = asked(iii, GET, asked_for).await?;
    mark_in(from, &status, &said, &crate::worker_name())
}

fn mark_in(from: &ValueFrom, status: &Value, said: &Value, me: &str) -> Result<String, Error> {
    if !status["manager"].is_object() {
        return Err(failure(
            "secrets_too_old",
            "This secrets worker lets any worker put itself among those who may read a value, so nobody can tell whom one is meant for. It needs a newer one.",
        ));
    }
    if said.is_null() {
        return Err(failure(
            "no_such_value",
            format!("Nothing is stored as {}.", from.as_str()),
        ));
    }
    if said["name"] != from.name() || said["store"] != "vault" {
        return Err(failure(
            CANNOT_TELL,
            "The secrets worker's answer is about another value.",
        ));
    }
    if said["consumers"] != json!([me]) || !said["created_by"].is_null() {
        return Err(failure(
            "not_meant_for_it",
            format!(
                "{} goes to no repository: only a value that a person stored for `{me}` alone does.",
                from.as_str()
            ),
        ));
    }
    let mark = said["fingerprint"].as_str().filter(|mark| is_mark(mark));
    let mark = mark.ok_or_else(|| {
        let why = "The secrets worker doesn't say what tells this value from another.";
        failure(CANNOT_TELL, why)
    })?;
    Ok(mark.to_string())
}

/// The value, as it is stored: line breaks at its end belong to some keys.
pub(super) async fn value_of(iii: &IIIClient, from: &ValueFrom) -> Result<String, Error> {
    let mut said = asked(iii, RESOLVE, json!({ "ref": from.as_str() })).await?;
    match said.get_mut("value").map(Value::take) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value),
        _ => Err(failure(
            "no_such_value",
            "The secrets worker gave no value.",
        )),
    }
}

/// A value whose name begins with `copy.` is deleted once GitHub has it.
pub(super) fn is_copy(from: &ValueFrom) -> bool {
    from.name().starts_with("copy.")
}

/// Whether a copy was deleted; none for any other value, which stays. That it stays
/// changes nothing of what was done.
pub(super) async fn delete_a_copy(iii: &IIIClient, from: &ValueFrom) -> Option<bool> {
    if !is_copy(from) {
        return None;
    }
    let asked_for = json!({ "name": from.name(), "store": "vault" });
    let said = asked(iii, DELETE, asked_for).await;
    Some(said.is_ok_and(|said| said["deleted"] == true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_person_stored_for_this_worker_alone_goes_to_a_repository() {
        let from: ValueFrom = "secret://NPM_PUBLISH".parse().unwrap();
        let status = json!({ "manager": { "token_source": "file" } });
        let good = json!({
            "name": "NPM_PUBLISH", "ref": "secret://NPM_PUBLISH", "store": "vault",
            "consumers": ["github"], "hint": "npm_\u{2026}9f2c", "fingerprint": "00ff00ff00ff00ff"
        });
        let of = |status: &Value, said: &Value| {
            mark_in(&from, status, said, "github").map_err(|error| match error {
                Error::Remote { code, message, .. } => {
                    // Not even the masked value.
                    assert!(!message.contains("9f2c"), "{message}");
                    code
                }
                other => panic!("{other}"),
            })
        };
        assert_eq!(of(&status, &good), Ok("00ff00ff00ff00ff".into()));
        for old in [json!({}), json!({ "manager": null }), json!(null)] {
            assert_eq!(of(&old, &good), Err("secrets_too_old".into()), "{old}");
        }
        assert_eq!(of(&status, &json!(null)), Err("no_such_value".into()));
        for (part, value, wants) in [
            ("consumers", json!([]), "not_meant_for_it"),
            ("consumers", json!(["connect"]), "not_meant_for_it"),
            (
                "consumers",
                json!(["github", "connect"]),
                "not_meant_for_it",
            ),
            (
                "consumers",
                json!(["connect", "github"]),
                "not_meant_for_it",
            ),
            ("consumers", json!("github"), "not_meant_for_it"),
            ("consumers", json!(null), "not_meant_for_it"),
            ("created_by", json!("github"), "not_meant_for_it"),
            ("created_by", json!("connect"), "not_meant_for_it"),
            ("name", json!("NPM_PUBLISH_2"), "cannot_tell"),
            ("store", json!("env"), "cannot_tell"),
            ("store", json!(null), "cannot_tell"),
            ("fingerprint", json!(null), "cannot_tell"),
            ("fingerprint", json!("00ff"), "cannot_tell"),
            ("fingerprint", json!("00FF00FF00FF00FF"), "cannot_tell"),
        ] {
            let mut said = good.clone();
            said[part] = value;
            assert_eq!(of(&status, &said), Err(wants.into()), "{part}: {said}");
        }
    }
}
