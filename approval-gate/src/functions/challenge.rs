//! `approval::challenge` — the message a decider signs for one decision,
//! once `decider_keys` is set (see [`crate::signed`]).
//!
//! The decider names the decision function and the request it will send;
//! the gate answers a nonce, an expiry and the exact text to sign, bound to
//! that request and, for `approval::resolve`, to the gate's own copy of the
//! call and the pending record as stored. Only a caller `deciders` names may
//! ask, and only while `decider_keys` is set.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{DECISION_IDS, Deps, held_binding, require_decider};
use crate::error::ApprovalError;
use crate::signed::Issued;

pub const CHALLENGE_ID: &str = "approval::challenge";
pub const CHALLENGE_DESC: &str = "Ask for the message to sign for one decision, once the gate's decider_keys are set: name the decision function and the request you will send; sign the answer's message with a decider key (ssh-keygen -Y sign -n approval) and send signature and nonce with the request. Single use, two minutes. Only a caller the gate's `deciders` names.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChallengeRequest {
    /// The decision function the signature is for (`approval::resolve`, …).
    pub function_id: String,
    /// The request that decision will be sent with, without signature and
    /// nonce.
    pub request: Value,
}

pub async fn handle(deps: &Deps, req: ChallengeRequest) -> Result<Issued, ApprovalError> {
    require_decider(deps, CHALLENGE_ID).await?;
    if !DECISION_IDS.contains(&req.function_id.as_str()) {
        return Err(ApprovalError::InvalidPayload(format!(
            "{} decides nothing; a challenge is for one of {}",
            req.function_id,
            DECISION_IDS.join(", ")
        )));
    }
    if !req.request.is_object() {
        return Err(ApprovalError::InvalidPayload(
            "request must be the decision's request object".to_string(),
        ));
    }
    if deps.config().await.decider_keys.is_empty() {
        return Err(ApprovalError::InvalidPayload(
            "no decider_keys are set, so decisions need no signature and the gate issues no challenge".to_string(),
        ));
    }
    let held = held_binding(deps, &req.function_id, &req.request).await?;
    deps.challenges
        .issue(&req.function_id, &req.request, held, deps.challenges.now())
        .map_err(ApprovalError::StateUnavailable)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use ssh_key::private::Ed25519Keypair;
    use ssh_key::{HashAlg, LineEnding, PrivateKey};

    use crate::functions::gate;
    use crate::signed::{DeciderKey, NAMESPACE};
    use crate::testkit::{BootOpts, TestStack, hook_input, log_snapshot, with_stack};
    use crate::types::{HookInput, HookOutput};

    const SEED: [u8; 32] = [7; 32];

    fn private() -> PrivateKey {
        PrivateKey::from(Ed25519Keypair::from_seed(&SEED))
    }

    fn sign(message: &str) -> String {
        private()
            .sign(NAMESPACE, HashAlg::Sha512, message.as_bytes())
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap()
    }

    async fn with_keys(stack: &TestStack) {
        let mut cfg = (*stack.config.read().await.clone()).clone();
        cfg.decider_keys = vec![DeciderKey {
            id: "laptop".into(),
            public_key: private().public_key().to_openssh().unwrap(),
            user_verification: true,
        }];
        *stack.config.write().await = std::sync::Arc::new(cfg);
    }

    async fn hold(stack: &TestStack) {
        let input: HookInput =
            serde_json::from_value(hook_input("s_1", "c_1", "shell::run")).unwrap();
        assert_eq!(
            crate::testkit::as_harness(gate::handle(&stack.deps, input))
                .await
                .unwrap(),
            HookOutput::Hold
        );
    }

    fn allow() -> serde_json::Value {
        json!({ "session_id": "s_1", "function_call_id": "c_1", "decision": "allow" })
    }

    async fn challenge(
        stack: &TestStack,
        function_id: &str,
        request: serde_json::Value,
    ) -> serde_json::Value {
        crate::testkit::call(
            &stack.iii,
            "approval::challenge",
            json!({ "function_id": function_id, "request": request }),
        )
        .await
        .unwrap()
    }

    /// Once decider_keys is set, a decision without a signature is refused,
    /// one signed over its own challenge is taken, and the same signature
    /// is not taken twice.
    #[tokio::test(flavor = "multi_thread")]
    async fn once_keys_are_set_a_decision_needs_its_own_signature() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            with_keys(&stack).await;
            for (function_id, payload) in [
                ("approval::resolve", allow()),
                (
                    "approval::set-mode",
                    json!({ "session_id": "s_1", "mode": "full" }),
                ),
            ] {
                let refused = crate::testkit::call(&stack.iii, function_id, payload)
                    .await
                    .unwrap_err()
                    .to_string();
                assert!(refused.contains("approval/not_a_decider"), "{refused}");
                assert!(refused.contains("needs a signature"), "{refused}");
            }
            assert!(log_snapshot(&stack.harness_calls).is_empty());

            let issued = challenge(&stack, "approval::resolve", allow()).await;
            let mut signed = allow();
            signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
            signed["nonce"] = issued["nonce"].clone();
            let decided = crate::testkit::call(&stack.iii, "approval::resolve", signed.clone())
                .await
                .unwrap();
            assert_eq!(decided["resolved"], json!(true), "{decided}");
            assert_eq!(
                log_snapshot(&stack.harness_calls)[0]["action"],
                json!("execute")
            );

            // Again: the call is settled, so nothing is there to act on, and
            // nothing runs twice.
            let again = crate::testkit::call(&stack.iii, "approval::resolve", signed)
                .await
                .unwrap();
            assert_eq!(again["resolved"], json!(false), "{again}");
            assert_eq!(log_snapshot(&stack.harness_calls).len(), 1);

            // A signed settings decision, sent twice: the second is refused.
            let mode = json!({ "session_id": "s_2", "mode": "full" });
            let issued = challenge(&stack, "approval::set-mode", mode.clone()).await;
            let mut signed = mode;
            signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
            signed["nonce"] = issued["nonce"].clone();
            crate::testkit::call(&stack.iii, "approval::set-mode", signed.clone())
                .await
                .unwrap();
            let replay = crate::testkit::call(&stack.iii, "approval::set-mode", signed)
                .await
                .unwrap_err()
                .to_string();
            assert!(replay.contains("already used"), "{replay}");
        })
        .await;
    }

    /// The signature is bound to the gate's own copy of the held call: a
    /// copy that changed (here, forgotten) since the challenge refuses it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_signature_is_bound_to_the_gate_s_copy_of_the_call() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            with_keys(&stack).await;
            let issued = challenge(&stack, "approval::resolve", allow()).await;
            assert!(
                issued["message"].as_str().unwrap().contains("shell::run"),
                "{issued}"
            );
            stack.deps.held.forget("s_1", "c_1");
            let mut signed = allow();
            signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
            signed["nonce"] = issued["nonce"].clone();
            let refused = crate::testkit::call(&stack.iii, "approval::resolve", signed)
                .await
                .unwrap_err()
                .to_string();
            assert!(refused.contains("not for this decision"), "{refused}");
            assert!(log_snapshot(&stack.harness_calls).is_empty());
        })
        .await;
    }

    /// Only a decider may ask for a challenge, and only for a decision.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_challenge_is_for_a_decider_and_a_decision() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            with_keys(&stack).await;
            let refused = crate::testkit::call(
                &stack.iii,
                "approval::challenge",
                json!({ "function_id": "approval::list-pending", "request": {} }),
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(refused.contains("decides nothing"), "{refused}");

            let other = iii_sdk::register_worker(&stack.url, crate::testkit::named("some-worker"));
            crate::testkit::call(&other, "approval::list-pending", json!({}))
                .await
                .unwrap();
            let refused = crate::testkit::call(
                &other,
                "approval::challenge",
                json!({ "function_id": "approval::resolve", "request": allow() }),
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(refused.contains("approval/not_a_decider"), "{refused}");
            other.shutdown();
        })
        .await;
    }

    /// With no keys a decider's name is enough, as before: a signature and
    /// nonce sent anyway are ignored.
    #[tokio::test(flavor = "multi_thread")]
    async fn without_keys_a_decider_needs_no_signature() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            let mut stray = allow();
            stray["signature"] = json!("not checked");
            stray["nonce"] = json!("none");
            let decided = crate::testkit::call(&stack.iii, "approval::resolve", stray)
                .await
                .unwrap();
            assert_eq!(decided["resolved"], json!(true), "{decided}");
            // And it hands out nothing: no challenge to read anything from.
            let refused = crate::testkit::call(
                &stack.iii,
                "approval::challenge",
                json!({ "function_id": "approval::resolve", "request": allow() }),
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(refused.contains("no decider_keys"), "{refused}");
        })
        .await;
    }

    /// A signature is bound to the stored record as well: one rewritten in
    /// the state worker since the challenge (here into a folder request for
    /// the whole disk) refuses it, and nothing is released.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_signature_is_bound_to_the_stored_record() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            with_keys(&stack).await;
            let issued = challenge(&stack, "approval::resolve", allow()).await;
            let (mut record, _) = crate::pending::read(stack.iii.as_ref(), "s_1", "c_1")
                .await
                .unwrap()
                .unwrap();
            record.turn_id = "another-turn".into();
            crate::pending::put(stack.iii.as_ref(), &record)
                .await
                .unwrap();
            let mut signed = allow();
            signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
            signed["nonce"] = issued["nonce"].clone();
            let refused = crate::testkit::call(&stack.iii, "approval::resolve", signed)
                .await
                .unwrap_err()
                .to_string();
            assert!(refused.contains("not for this decision"), "{refused}");
            assert!(log_snapshot(&stack.harness_calls).is_empty());
        })
        .await;
    }

    /// Through the engine, from a decider's own connection: the engine adds
    /// its caller id to what it delivers, which the signed request never
    /// held, and the decision is still taken.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_decider_on_its_own_connection_decides_signed() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            with_keys(&stack).await;
            let mut cfg = (*stack.config.read().await.clone()).clone();
            cfg.deciders.push("laptop-decider".into());
            *stack.config.write().await = std::sync::Arc::new(cfg);
            let decider =
                iii_sdk::register_worker(&stack.url, crate::testkit::named("laptop-decider"));
            crate::testkit::call(&decider, "approval::list-pending", json!({}))
                .await
                .unwrap();

            for (function_id, request) in [
                (
                    "approval::set-mode",
                    json!({ "session_id": "s_2", "mode": "full" }),
                ),
                ("approval::resolve", allow()),
            ] {
                let issued = crate::testkit::call(
                    &decider,
                    "approval::challenge",
                    json!({ "function_id": function_id, "request": request }),
                )
                .await
                .unwrap();
                let mut signed = request;
                signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
                signed["nonce"] = issued["nonce"].clone();
                let out = crate::testkit::call(&decider, function_id, signed).await;
                assert!(out.is_ok(), "{function_id}: {out:?}");
            }
            assert_eq!(
                log_snapshot(&stack.harness_calls)[0]["action"],
                json!("execute")
            );
            decider.shutdown();
        })
        .await;
    }

    /// While keys are set, a gate that holds no copy of the call (it
    /// restarted since the hold) takes no signed allow of it, since only the
    /// stored record would say what runs; a signed deny still settles it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_signed_allow_needs_the_gate_s_own_copy() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack).await;
            with_keys(&stack).await;
            stack.deps.held.forget("s_1", "c_1");
            let signed_as = |decision: &str, issued: &serde_json::Value| {
                let mut signed = allow();
                signed["decision"] = json!(decision);
                signed["signature"] = json!(sign(issued["message"].as_str().unwrap()));
                signed["nonce"] = issued["nonce"].clone();
                signed
            };
            let issued = challenge(&stack, "approval::resolve", allow()).await;
            let refused =
                crate::testkit::call(&stack.iii, "approval::resolve", signed_as("allow", &issued))
                    .await
                    .unwrap_err()
                    .to_string();
            assert!(
                refused.contains("no longer holds its own copy"),
                "{refused}"
            );
            assert!(log_snapshot(&stack.harness_calls).is_empty());

            let mut deny = allow();
            deny["decision"] = json!("deny");
            let issued = challenge(&stack, "approval::resolve", deny).await;
            let denied =
                crate::testkit::call(&stack.iii, "approval::resolve", signed_as("deny", &issued))
                    .await
                    .unwrap();
            assert_eq!(denied["resolved"], json!(true), "{denied}");
        })
        .await;
    }
}
