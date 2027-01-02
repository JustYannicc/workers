//! Who may call: the `identity` worker for what carries a token, and a person
//! for signing in.
//!
//! A call names the connection it came over, and the engine knows which one
//! holds a name: one running worker at a time in each namespace. So a worker
//! that says it is `identity` gets nothing beside the real one, or from
//! another namespace. On a listener that trusts every worker nothing stops one
//! that takes the name while `identity` is away.
use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient, InvocationCtx, current_invocation};
use serde_json::{Value, json};

use crate::error::{OidcError, codes};

/// This worker's own name. It is never the one that asks.
const OWN: &str = "identity-oidc";
const NAME_MAX: usize = 64;
/// The engine's namespace for workers that name none.
const DEFAULT_NAMESPACE: &str = "default";
/// `identity` waits 15 seconds, and most of them are for what comes after.
const LOOKUP_TIMEOUT_MS: u64 = 1_000;
/// A worker's first call can get here before the engine has its name.
const TRIES: u32 = 4;
const WAIT: Duration = Duration::from_millis(50);

/// The name the `identity` worker runs under, from the start line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityName(String);

impl Default for IdentityName {
    fn default() -> Self {
        Self("identity".to_owned())
    }
}

impl std::fmt::Display for IdentityName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for IdentityName {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        if name.is_empty() || name.len() > NAME_MAX || !name.bytes().all(plain) {
            return Err(format!(
                "a worker's name has 1 to {NAME_MAX} letters, digits, - _ or ."
            ));
        }
        if name == OWN || std::env::var("III_WORKER_NAME").is_ok_and(|own| own == name) {
            return Err("that is this worker's own name".to_owned());
        }
        Ok(Self(name.to_owned()))
    }
}

/// Refuses whoever is not the `identity` worker of this worker's namespace.
pub async fn only_identity(iii: &IIIClient, name: &IdentityName) -> Result<(), OidcError> {
    let call = current_invocation();
    let Some(connection) = call.as_ref().and_then(|call| connection(call, name)) else {
        return Err(not_identity());
    };
    let namespace = iii.namespace().filter(|name| !name.trim().is_empty());
    let namespace = namespace.unwrap_or_else(|| DEFAULT_NAMESPACE.to_owned());
    let mut taken = false;
    for tried in 0..TRIES {
        if tried > 0 {
            tokio::time::sleep(WAIT).await;
        }
        let request = CallRequest {
            function_id: "engine::workers::info".into(),
            payload: json!({ "name": name.0, "namespace": namespace }),
            action: None,
            timeout_ms: Some(LOOKUP_TIMEOUT_MS),
        };
        match iii.call(request).await {
            Ok(info) if holds(&info, &connection) => return Ok(()),
            Ok(_) => taken = true,
            // Nobody has the name: `identity` may be starting.
            Err(Error::Remote { code, .. }) if code == "NOT_FOUND" => taken = false,
            Err(error) => {
                tracing::warn!(%error, "the engine did not say who is calling");
                return Err(not_known());
            }
        }
    }
    Err(if taken { not_identity() } else { not_known() })
}

/// The connection a call came over, unless it can't be `identity`'s own.
fn connection(call: &InvocationCtx, name: &IdentityName) -> Option<String> {
    // Who made an observer chose what it calls, and not the worker it is on.
    if call.activation.is_some() {
        return None;
    }
    let caller = call.caller.as_ref()?;
    match caller.worker_name.as_deref() {
        // No name: it has just connected.
        None => caller.worker_id.clone(),
        Some(given) if given == name.0 => caller.worker_id.clone(),
        Some(_) => None,
    }
}

fn holds(info: &Value, connection: &str) -> bool {
    info["worker"]["id"] == connection
}

fn not_known() -> OidcError {
    OidcError::new(
        codes::CALLER_LOOKUP_FAILED,
        "the engine did not say who is calling; try again",
    )
}

fn not_identity() -> OidcError {
    OidcError::new(
        codes::NOT_ALLOWED,
        "only the identity worker calls this: ask identity::token or identity::verify",
    )
}

/// A call made in an agent's turn, by the marks the harness puts on it.
fn by_agent(call: &InvocationCtx) -> bool {
    let baggage = call.baggage.as_deref().unwrap_or_default();
    let in_a_turn = baggage.split(',').any(|entry| {
        let entry = entry.split(';').next().unwrap_or_default();
        entry
            .split_once('=')
            .is_some_and(|(key, chat)| key.trim() == "iii.session.id" && !chat.trim().is_empty())
    });
    let mark = call.metadata.as_ref().map(|all| &all["__harness_session"]);
    in_a_turn || mark.is_some_and(|chat| !chat.is_null())
}

pub fn persons_only() -> Result<(), OidcError> {
    if current_invocation().is_some_and(|call| by_agent(&call)) {
        return Err(OidcError::new(
            codes::PERSON_ONLY,
            "signing in is for a person: ask them to do it",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iii_sdk::protocol::{Activation, Caller};

    fn call(name: Option<&str>) -> InvocationCtx {
        InvocationCtx {
            function_id: "identity-oidc::token".into(),
            invocation_id: "1".into(),
            caller: Some(Caller {
                worker_id: Some("w1".into()),
                worker_name: name.map(str::to_owned),
                ..Caller::default()
            }),
            activation: None,
            observe_depth: 0,
            metadata: None,
            traceparent: None,
            baggage: None,
        }
    }

    #[test]
    fn only_a_call_that_can_be_identitys_own_is_looked_up() {
        let connection = |call: &InvocationCtx| connection(call, &IdentityName::default());
        let own = call(Some("identity"));
        assert_eq!(connection(&own).as_deref(), Some("w1"));
        assert_eq!(connection(&call(None)).as_deref(), Some("w1"));
        assert_eq!(connection(&call(Some("kanban"))), None);
        let activation = Some(Activation {
            observer_id: "o1".into(),
            activation_id: None,
        });
        let observed = InvocationCtx {
            activation,
            ..own.clone()
        };
        assert_eq!(connection(&observed), None);
        assert_eq!(
            connection(&InvocationCtx {
                caller: None,
                ..own
            }),
            None
        );
    }

    #[test]
    fn with_another_name_on_the_start_line_only_that_one_is_looked_up() {
        let teams: IdentityName = "teams".parse().unwrap();
        let asked = |name| connection(&call(name), &teams);
        assert_eq!(asked(Some("teams")).as_deref(), Some("w1"));
        assert_eq!(asked(None).as_deref(), Some("w1"));
        for other in ["identity", "team", "teams2", "Teams", "x:teams", ""] {
            assert_eq!(asked(Some(other)), None, "{other}");
        }
    }

    #[test]
    fn a_name_is_one_that_a_worker_can_have_and_not_this_workers_own() {
        assert_eq!(IdentityName::default().to_string(), "identity");
        for good in ["identity", "teams", "team_2.eu", &"a".repeat(NAME_MAX)] {
            assert_eq!(good.parse::<IdentityName>().unwrap().to_string(), good);
        }
        let long = "a".repeat(NAME_MAX + 1);
        for bad in [
            "",
            " ",
            " teams",
            "a,b",
            "a b",
            "*",
            "a::b",
            "identity-oidc",
            &long,
        ] {
            assert!(bad.parse::<IdentityName>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_name_counts_only_at_the_connection_that_holds_it() {
        let info = json!({ "worker": { "id": "w1", "name": "identity" } });
        assert!(holds(&info, "w1"));
        assert!(!holds(&info, "w2"));
        assert!(!holds(&json!({}), "w1"));
    }
}
