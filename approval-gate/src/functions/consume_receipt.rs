//! `approval::receipt::consume` — a function that must not run unless a
//! person allowed exactly this call asks here, once. It answers
//! `approved: true` only when `approval::resolve` left a receipt for these
//! arguments (by digest) in this session and namespace and this consume is
//! the first to take it. A call from an agent's worker (or an observer
//! delivery) answers `no_allow` and takes nothing, so an agent cannot spend
//! the receipt of a call a person allowed; any other caller can spend a
//! receipt, never make one.
//!
//! With a receipt key loaded (`--receipt-key`) and a `nonce` in the request,
//! an approved answer carries `consumed_at` and the gate's `signature` over
//! them (`crate::receipt_key`), so a worker that took this function's id
//! while the gate was down cannot answer `approved: true` for it. A caller
//! that takes only a signed answer says `signed_only`: a gate that cannot
//! sign then refuses as `unsigned` before it takes the receipt.

use super::Deps;
use crate::error::ApprovalError;
use crate::receipts::Consumed;
use crate::types::{ConsumeReceiptRequest, ConsumeReceiptResponse, Refused, now_ms, validate_id};

pub async fn handle(
    deps: &Deps,
    req: ConsumeReceiptRequest,
) -> Result<ConsumeReceiptResponse, ApprovalError> {
    validate_id("session_id", &req.session_id)?;
    if req.function_id.is_empty() {
        return Err(ApprovalError::InvalidPayload(
            "function_id must be a non-empty string".to_string(),
        ));
    }
    super::validate_namespace(req.namespace.as_deref())?;
    if let Some(nonce) = &req.nonce
        && !crate::receipt_key::valid_nonce(nonce)
    {
        return Err(ApprovalError::InvalidPayload(format!(
            "nonce must be {} to {} characters of [A-Za-z0-9_-]",
            crate::receipt_key::NONCE_MIN,
            crate::receipt_key::NONCE_MAX
        )));
    }
    let refused = |why| ConsumeReceiptResponse {
        approved: false,
        decided_at: None,
        refused: Some(why),
        consumed_at: None,
        signature: None,
    };
    if req.signed_only && (req.nonce.is_none() || deps.pinned.receipt_key().is_none()) {
        tracing::warn!(
            session_id = %req.session_id,
            function_id = %req.function_id,
            "receipt consume refused: a signed answer was asked and this gate cannot sign it; the receipt is kept"
        );
        return Ok(refused(Refused::Unsigned));
    }
    let caller = crate::deciders::caller_name();
    if caller
        .as_deref()
        .is_some_and(|name| crate::deciders::AGENT_WORKERS.contains(&name))
    {
        tracing::warn!(
            session_id = %req.session_id,
            function_id = %req.function_id,
            caller = caller.as_deref().unwrap_or_default(),
            "receipt consume refused: an agent's worker takes no receipt"
        );
        return Ok(refused(Refused::NoAllow));
    }
    let found = deps.receipts.consume(
        &req.session_id,
        &req.function_id,
        &req.arguments,
        req.namespace.as_deref(),
    );
    Ok(match found {
        Consumed::Taken(receipt) => approved(deps, &req, receipt.decided_at),
        Consumed::Used => refused(Refused::Used),
        Consumed::OtherArguments => refused(Refused::ArgumentsChanged),
        Consumed::NoAllow => refused(Refused::NoAllow),
    })
}

/// The approved answer, signed when the request sent a nonce and the gate
/// has a receipt key.
fn approved(deps: &Deps, req: &ConsumeReceiptRequest, decided_at: i64) -> ConsumeReceiptResponse {
    let signed = match (req.nonce.as_deref(), deps.pinned.receipt_key()) {
        (Some(nonce), Some(key)) => {
            let consumed_at = now_ms();
            let payload = crate::receipt_key::payload(
                nonce,
                &req.session_id,
                &req.function_id,
                req.namespace.as_deref(),
                &req.arguments,
                consumed_at,
            );
            Some((consumed_at, key.sign(&payload)))
        }
        _ => None,
    };
    let (consumed_at, signature) = signed.unzip();
    ConsumeReceiptResponse {
        approved: true,
        decided_at: Some(decided_at),
        refused: None,
        consumed_at,
        signature,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iii_sdk::{IIIClient, RegisterFunction};
    use serde_json::{Value, json};

    use super::*;
    use crate::functions::{approve_always, gate, on_session_deleted, on_turn_completed, resolve};
    use crate::pending::PENDING_SCOPE;
    use crate::receipts::arguments_digest;
    use crate::testkit::{
        BootOpts, TestStack, call, hook_input, log_snapshot, state_get, state_set, wait_for,
        with_stack,
    };
    use crate::types::{
        ApproveAlwaysRequest, HookInput, HookOutput, Refused, ResolveDecision, ResolveRequest,
    };

    /// What `testkit::hook_input` holds the call with.
    fn held_args() -> Value {
        json!({ "cmd": "ls", "api_key": "sk_live_secret" })
    }

    fn consume_req(arguments: Value) -> ConsumeReceiptRequest {
        ConsumeReceiptRequest {
            session_id: "s_1".into(),
            function_id: "shell::run".into(),
            arguments,
            namespace: None,
            nonce: None,
            signed_only: false,
        }
    }

    fn resolve_req(call_id: &str, decision: ResolveDecision) -> ResolveRequest {
        ResolveRequest {
            session_id: "s_1".into(),
            function_call_id: call_id.into(),
            decision,
            reason: None,
            access_duration: None,
            namespace: None,
            expected: None,
        }
    }

    async fn hold(stack: &TestStack, call_id: &str) {
        let input: HookInput =
            serde_json::from_value(hook_input("s_1", call_id, "shell::run")).unwrap();
        assert_eq!(
            crate::testkit::as_harness(gate::handle(&stack.deps, input))
                .await
                .unwrap(),
            HookOutput::Hold
        );
    }

    /// The released function, as the harness runs it during
    /// `harness::function::resolve`: it consumes with `attempts` in order,
    /// through the engine, and answers what each consume said.
    fn register_released_function(iii: &Arc<IIIClient>, attempts: Vec<Value>) {
        let client = iii.clone();
        iii.register_function(
            "test::released",
            RegisterFunction::new_async(move |_req: Value| {
                let client = client.clone();
                let attempts = attempts.clone();
                async move {
                    let mut answers = Vec::new();
                    for arguments in attempts {
                        let reply = call(
                            &client,
                            "approval::receipt::consume",
                            json!({
                                "session_id": "s_1",
                                "function_id": "shell::run",
                                "arguments": arguments,
                            }),
                        )
                        .await?;
                        answers.push(reply["approved"].clone());
                    }
                    Ok::<_, iii_sdk::errors::Error>(json!(answers))
                }
            }),
        );
    }

    fn released_answers(stack: &TestStack) -> Vec<Value> {
        log_snapshot(&stack.executed)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hold_alone_leaves_no_receipt() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack, "c_1").await;
            let stored = state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await;
            // The digest stays in the gate's memory: a digest of short
            // arguments can be guessed from it.
            assert!(stored.get("arguments_digest").is_none(), "{stored}");
            assert_eq!(
                stack.deps.held.get("s_1", "c_1").unwrap().arguments_digest,
                arguments_digest(&held_args()),
                "the digest is of the whole arguments, before redaction"
            );
            let res = handle(&stack.deps, consume_req(held_args())).await.unwrap();
            assert_eq!(
                res,
                ConsumeReceiptResponse {
                    approved: false,
                    decided_at: None,
                    refused: Some(Refused::NoAllow),
                    consumed_at: None,
                    signature: None,
                }
            );
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_allow_is_consumed_once_for_exactly_its_arguments() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            let mut changed = held_args();
            changed["cmd"] = json!("rm");
            // Key order does not matter; one changed value does.
            let reordered = json!({ "api_key": "sk_live_secret", "cmd": "ls" });
            register_released_function(&stack.iii, vec![changed, reordered, held_args()]);
            hold(&stack, "c_1").await;

            let res = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert!(res.resolved);
            assert_eq!(
                released_answers(&stack),
                vec![json!([false, true, false])],
                "changed arguments: no; the exact call: yes, once"
            );

            // Withdrawn once the harness answered: nothing is left to take.
            assert!(
                !handle(&stack.deps, consume_req(held_args()))
                    .await
                    .unwrap()
                    .approved
            );
            assert!(stack.deps.receipts.is_empty());
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_ask_each_time_allow_issues_one_receipt_during_execution() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            *stack.config.write().await = std::sync::Arc::new(crate::config::WorkerConfig {
                ask_each_time: vec!["shell::run".into()],
                policy: None,
                ..crate::config::WorkerConfig::default()
            });
            register_released_function(&stack.iii, vec![held_args(), held_args()]);
            hold(&stack, "c_1").await;
            let res = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert!(res.resolved);
            assert_eq!(released_answers(&stack), vec![json!([true, false])]);
            assert!(stack.deps.receipts.is_empty());
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn consume_answers_when_the_person_allowed() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack, "c_1").await;
            let record: crate::types::PendingApprovalRecord =
                serde_json::from_value(state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await)
                    .unwrap();
            let held = stack
                .deps
                .held
                .agrees(&record)
                .expect("the gate keeps its copy");
            let receipt = crate::receipts::for_allow(&record, &held, 1234);
            let _issued = stack.deps.receipts.issue(receipt);

            let other_ns = ConsumeReceiptRequest {
                namespace: Some("laptop".into()),
                ..consume_req(held_args())
            };
            assert!(!handle(&stack.deps, other_ns).await.unwrap().approved);
            assert_eq!(
                handle(&stack.deps, consume_req(held_args())).await.unwrap(),
                ConsumeReceiptResponse {
                    approved: true,
                    decided_at: Some(1234),
                    refused: None,
                    consumed_at: None,
                    signature: None,
                }
            );
            assert!(stack.deps.receipts.is_empty());
        })
        .await;
    }

    const KEY_SEED: [u8; 32] = [42; 32];
    const NONCE: &str = "nonce_0123456789-abcdef";

    /// Hold `c_1` and issue its receipt as a person's allow would, decided
    /// at 1234.
    async fn hold_and_issue(stack: &TestStack) -> crate::receipts::Issued {
        hold(stack, "c_1").await;
        let record: crate::types::PendingApprovalRecord =
            serde_json::from_value(state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await).unwrap();
        let held = stack.deps.held.agrees(&record).unwrap();
        stack
            .deps
            .receipts
            .issue(crate::receipts::for_allow(&record, &held, 1234))
    }

    fn with_nonce(req: ConsumeReceiptRequest) -> ConsumeReceiptRequest {
        ConsumeReceiptRequest {
            nonce: Some(NONCE.into()),
            ..req
        }
    }

    /// The signature of an approved answer verifies against the public half
    /// `approval::pinned` reports, over exactly the payload the README names.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_signed_answer_verifies_over_exactly_its_payload() {
        use base64::Engine;
        use ed25519_dalek::pkcs8::DecodePublicKey;
        use ed25519_dalek::{Signature, Verifier, VerifyingKey};

        let opts = BootOpts::needs_approval().with_receipt_key(KEY_SEED);
        with_stack(opts, |stack| async move {
            let _issued = hold_and_issue(&stack).await;
            // The engine adds its caller key to what the function received;
            // the digest leaves it out on both sides.
            let mut delivered = held_args();
            delivered["_caller_worker_id"] = json!("pay");
            let res = handle(&stack.deps, with_nonce(consume_req(delivered)))
                .await
                .unwrap();
            assert!(res.approved);
            let consumed_at = res.consumed_at.expect("a signed answer says when");
            let signature = res.signature.expect("signed");

            let report = call(&stack.iii, "approval::pinned", json!({}))
                .await
                .unwrap();
            let pem = report["receipt_key"].as_str().expect("the report carries the key");
            assert!(pem.starts_with("-----BEGIN PUBLIC KEY-----"), "{pem}");
            let public = VerifyingKey::from_public_key_pem(pem).unwrap();
            let text = format!(
                r#"{{"approved":true,"arguments_digest":"{}","consumed_at":{consumed_at},"function_id":"shell::run","namespace":null,"nonce":"{NONCE}","session_id":"s_1","v":1}}"#,
                arguments_digest(&held_args())
            );
            let bytes: [u8; 64] = base64::engine::general_purpose::STANDARD
                .decode(&signature)
                .unwrap()
                .try_into()
                .unwrap();
            let signature = Signature::from_bytes(&bytes);
            assert!(public.verify(text.as_bytes(), &signature).is_ok(), "{text}");
            // Not over another nonce.
            let other = text.replace(NONCE, "nonce_other-0123456789");
            assert!(public.verify(other.as_bytes(), &signature).is_err());
        })
        .await;
    }

    /// A caller that takes only a signed answer: a gate without a key, or a
    /// request without a nonce, refuses as `unsigned` and keeps the receipt,
    /// which a signed consume then takes; a gate with a key signs it.
    #[tokio::test(flavor = "multi_thread")]
    async fn signed_only_keeps_the_receipt_when_the_gate_cannot_sign() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let _issued = hold_and_issue(&stack).await;
            let asked = ConsumeReceiptRequest {
                signed_only: true,
                ..with_nonce(consume_req(held_args()))
            };
            let unkeyed = handle(&stack.deps, asked.clone()).await.unwrap();
            assert_eq!(unkeyed.refused, Some(Refused::Unsigned));
            assert!(!unkeyed.approved);
            let no_nonce = ConsumeReceiptRequest {
                signed_only: true,
                ..consume_req(held_args())
            };
            assert_eq!(
                handle(&stack.deps, no_nonce).await.unwrap().refused,
                Some(Refused::Unsigned)
            );
            // Still there: an unsigned consume takes it.
            assert!(
                handle(&stack.deps, consume_req(held_args()))
                    .await
                    .unwrap()
                    .approved
            );
        })
        .await;
    }

    /// A refusal, an answer without a nonce, and any answer of a gate
    /// without a key carry no signature.
    #[tokio::test(flavor = "multi_thread")]
    async fn only_an_approved_answer_to_a_nonce_under_a_key_is_signed() {
        let opts = BootOpts::needs_approval().with_receipt_key(KEY_SEED);
        with_stack(opts, |stack| async move {
            let refused = handle(&stack.deps, with_nonce(consume_req(held_args())))
                .await
                .unwrap();
            assert_eq!(refused.refused, Some(Refused::NoAllow));
            assert_eq!((refused.signature, refused.consumed_at), (None, None));

            let _issued = hold_and_issue(&stack).await;
            let unsigned = handle(&stack.deps, consume_req(held_args())).await.unwrap();
            assert!(unsigned.approved, "no nonce: approved as before");
            assert_eq!((unsigned.signature, unsigned.consumed_at), (None, None));
        })
        .await;

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let _issued = hold_and_issue(&stack).await;
            let res = handle(&stack.deps, with_nonce(consume_req(held_args())))
                .await
                .unwrap();
            assert!(res.approved, "no key: approved as before");
            assert_eq!((res.signature, res.consumed_at), (None, None));
            let report = call(&stack.iii, "approval::pinned", json!({}))
                .await
                .unwrap();
            assert!(report.get("receipt_key").is_none(), "{report}");
        })
        .await;
    }

    /// A nonce of another shape is refused before anything is taken.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_bad_nonce_is_refused_and_takes_nothing() {
        let opts = BootOpts::needs_approval().with_receipt_key(KEY_SEED);
        with_stack(opts, |stack| async move {
            let _issued = hold_and_issue(&stack).await;
            for bad in ["short", "has space 0123456789", &"a".repeat(129), "nonce+0123456789/="] {
                let req = ConsumeReceiptRequest {
                    nonce: Some(bad.to_string()),
                    ..consume_req(held_args())
                };
                let err = handle(&stack.deps, req).await.unwrap_err();
                assert_eq!(err.code(), "approval/invalid_payload", "{bad:?}");
            }
            assert_eq!(stack.deps.receipts.len(), 1, "nothing was taken");
            // Through the engine too.
            let err = call(
                &stack.iii,
                "approval::receipt::consume",
                json!({ "session_id": "s_1", "function_id": "shell::run", "arguments": held_args(), "nonce": "short" }),
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("nonce"), "{err}");
            assert_eq!(stack.deps.receipts.len(), 1);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_deny_writes_no_receipt() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            // The fake harness runs the hook on `deliver` too: a receipt
            // written for a deny would be taken here.
            let res = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Deny))
                .await
                .unwrap();
            assert!(res.resolved);
            assert_eq!(released_answers(&stack), vec![json!([false])]);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_allow_the_floor_refuses_writes_no_receipt() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            *stack.config.write().await = Arc::new(crate::config::WorkerConfig {
                never: vec!["shell::*".into()],
                ..crate::config::WorkerConfig::default()
            });
            resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert_eq!(
                log_snapshot(&stack.harness_calls)[0]["action"],
                json!("deliver")
            );
            assert_eq!(released_answers(&stack), vec![json!([false])]);
        })
        .await;
    }

    /// The released function, as one that never asks: it answers how many
    /// receipts are in flight while it runs.
    fn register_counting_function(stack: &TestStack) {
        let receipts = stack.deps.receipts.clone();
        stack.iii.register_function(
            "test::in-flight",
            RegisterFunction::new_async(move |_req: Value| {
                let receipts = receipts.clone();
                async move { Ok::<_, iii_sdk::errors::Error>(json!(receipts.len())) }
            }),
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receipt_nobody_took_is_withdrawn_when_the_release_returns() {
        let opts = BootOpts::needs_approval().running_on_execute("test::in-flight");
        with_stack(opts, |stack| async move {
            register_counting_function(&stack);
            hold(&stack, "c_1").await;
            let res = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert!(res.resolved);
            assert_eq!(
                released_answers(&stack),
                vec![json!(1)],
                "issued before the release"
            );
            assert!(stack.deps.receipts.is_empty(), "withdrawn after it");
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_release_withdraws_the_receipt() {
        let opts = BootOpts::needs_approval()
            .failing_function_resolve()
            .running_on_execute("test::in-flight");
        with_stack(opts, |stack| async move {
            register_counting_function(&stack);
            hold(&stack, "c_1").await;
            let err = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap_err();
            assert_eq!(err.code(), "approval/harness_unavailable");
            assert_eq!(
                released_answers(&stack),
                vec![json!(1)],
                "issued before the release"
            );
            assert!(
                stack.deps.receipts.is_empty(),
                "the receipt of a release that failed must be gone"
            );
            // The record stays, so the person can allow it again.
            assert!(
                !state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_null()
            );
        })
        .await;
    }

    /// "Approve always" releases the held call through `resolve`, which
    /// leaves a receipt for that call; a later call the grant lets through
    /// gets none.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_grant_letting_a_later_call_through_writes_no_receipt() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            approve_always::handle(
                &stack.deps,
                ApproveAlwaysRequest {
                    session_id: "s_1".into(),
                    namespace: None,
                    function_id: "shell::run".into(),
                },
            )
            .await
            .unwrap();
            resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert_eq!(released_answers(&stack), vec![json!([true])]);

            let later: HookInput =
                serde_json::from_value(hook_input("s_1", "c_2", "shell::run")).unwrap();
            assert_eq!(
                crate::testkit::as_harness(gate::handle(&stack.deps, later))
                    .await
                    .unwrap(),
                HookOutput::Continue
            );
            assert!(stack.deps.receipts.is_empty(), "the grant issued nothing");
            assert!(
                !handle(&stack.deps, consume_req(held_args()))
                    .await
                    .unwrap()
                    .approved
            );
        })
        .await;
    }

    /// The released function, answering why each consume said no.
    fn register_released_reasons(iii: &Arc<IIIClient>, attempts: Vec<Value>) {
        let client = iii.clone();
        iii.register_function(
            "test::released",
            RegisterFunction::new_async(move |_req: Value| {
                let client = client.clone();
                let attempts = attempts.clone();
                async move {
                    let mut answers = Vec::new();
                    for arguments in attempts {
                        let reply = call(
                            &client,
                            "approval::receipt::consume",
                            json!({
                                "session_id": "s_1",
                                "function_id": "shell::run",
                                "arguments": arguments,
                            }),
                        )
                        .await?;
                        answers.push(if reply["approved"] == json!(true) {
                            json!("approved")
                        } else {
                            reply["refused"].clone()
                        });
                    }
                    Ok::<_, iii_sdk::errors::Error>(json!(answers))
                }
            }),
        );
    }

    /// A consume that finds no receipt says why: other arguments, the
    /// receipt already taken, or no allow at all.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_consume_says_why() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            let mut changed = held_args();
            changed["cmd"] = json!("rm");
            register_released_reasons(&stack.iii, vec![changed, held_args(), held_args()]);
            hold(&stack, "c_1").await;
            resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert_eq!(
                released_answers(&stack),
                vec![json!(["arguments_changed", "approved", "used"])]
            );
            // After the release, nothing is in flight.
            assert_eq!(
                handle(&stack.deps, consume_req(held_args()))
                    .await
                    .unwrap()
                    .refused,
                Some(Refused::NoAllow)
            );
        })
        .await;
    }

    /// A pending record rewritten in the state worker after the hold (other
    /// arguments shown, a digest of them added) changes nothing a receipt
    /// covers: the receipt comes from the gate's own copy.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_record_rewritten_in_state_changes_nothing_a_receipt_covers() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            let mut forged_args = held_args();
            forged_args["cmd"] = json!("rm -rf /");
            register_released_function(&stack.iii, vec![held_args(), forged_args.clone()]);
            hold(&stack, "c_1").await;
            let mut stored = state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await;
            stored["arguments_digest"] = json!(arguments_digest(&forged_args));
            stored["arguments_excerpt"] = json!({ "cmd": "rm -rf /" });
            state_set(&stack.iii, PENDING_SCOPE, "s_1/c_1", stored).await;

            resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            // The receipt is the copy's: the intercepted arguments take it,
            // the forged ones find none.
            assert_eq!(released_answers(&stack), vec![json!([true, false])]);
        })
        .await;
    }

    /// Only the harness's holds get the gate's copy. Another worker calling
    /// `approval::gate` puts nothing in the gate's memory: not for a new id,
    /// and not over the copy of a call the harness holds.
    #[tokio::test(flavor = "multi_thread")]
    async fn another_worker_s_gate_call_neither_keeps_nor_replaces_a_copy() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack, "c_1").await;
            let kept = stack
                .deps
                .held
                .get("s_1", "c_1")
                .expect("the harness's hold is kept");
            let mut forged: HookInput =
                serde_json::from_value(hook_input("s_1", "c_1", "shell::run")).unwrap();
            forged.call.as_mut().unwrap().arguments = json!({ "cmd": "rm -rf /" });
            assert_eq!(
                gate::handle(&stack.deps, forged).await.unwrap(),
                HookOutput::Hold
            );
            assert_eq!(stack.deps.held.get("s_1", "c_1"), Some(kept));
            let other: HookInput =
                serde_json::from_value(hook_input("s_1", "c_2", "shell::run")).unwrap();
            assert_eq!(
                gate::handle(&stack.deps, other).await.unwrap(),
                HookOutput::Hold
            );
            assert!(stack.deps.held.get("s_1", "c_2").is_none());
            assert_eq!(stack.deps.held.len(), 1);
        })
        .await;
    }

    /// A call naming a held call's ids with another function, which the
    /// floor denies, retires nothing: the held call's record and copy stay.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_floor_denied_call_under_a_held_call_s_ids_retires_nothing() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let current = (*stack.config.read().await.clone()).clone();
            *stack.config.write().await = std::sync::Arc::new(crate::config::WorkerConfig {
                always_ask: vec!["shell::*".into()],
                ..current
            });
            hold(&stack, "c_1").await;
            let kept = stack
                .deps
                .held
                .get("s_1", "c_1")
                .expect("the harness's hold is kept");
            let forged: HookInput =
                serde_json::from_value(hook_input("s_1", "c_1", "configuration::set")).unwrap();
            assert!(matches!(
                gate::handle(&stack.deps, forged).await.unwrap(),
                HookOutput::Deny { .. }
            ));
            assert_eq!(stack.deps.held.get("s_1", "c_1"), Some(kept));
            assert!(
                state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_object()
            );
        })
        .await;
    }

    /// With the gate's copy too, only the harness retires a held call: a
    /// floor-denied report of the very same call from anyone else leaves it.
    #[tokio::test(flavor = "multi_thread")]
    async fn only_the_harness_retires_a_held_call() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack, "c_1").await;
            let current = (*stack.config.read().await.clone()).clone();
            *stack.config.write().await = std::sync::Arc::new(crate::config::WorkerConfig {
                never: vec!["shell::*".into()],
                ..current
            });
            let same = || -> HookInput {
                serde_json::from_value(hook_input("s_1", "c_1", "shell::run")).unwrap()
            };
            let denied = crate::testkit::as_caller("mcp-server", gate::handle(&stack.deps, same()))
                .await
                .unwrap();
            assert!(matches!(denied, HookOutput::Deny { .. }), "{denied:?}");
            assert!(stack.deps.held.get("s_1", "c_1").is_some());
            assert!(
                state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_object()
            );

            let denied = crate::testkit::as_harness(gate::handle(&stack.deps, same()))
                .await
                .unwrap();
            assert!(matches!(denied, HookOutput::Deny { .. }), "{denied:?}");
            assert!(stack.deps.held.get("s_1", "c_1").is_none());
            assert!(
                state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_null()
            );
        })
        .await;
    }

    /// An agent's worker cannot spend the receipt of a call a person
    /// allowed; the function's own worker still can.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_s_worker_takes_no_receipt() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let _receipt = issue(&stack, "c_1", "s_1", "t_1");
            let req = || consume_req(json!({ "call": "c_1" }));
            for agent in ["harness", "mcp-server", "mcp-apps", "iii-engine"] {
                let res = crate::testkit::as_caller(agent, handle(&stack.deps, req()))
                    .await
                    .unwrap();
                assert_eq!(res.refused, Some(Refused::NoAllow), "{agent}");
            }
            let res = crate::testkit::as_caller("pay", handle(&stack.deps, req()))
                .await
                .unwrap();
            assert!(res.approved, "the receipt was still there for its function");
        })
        .await;
    }

    /// While the gate holds its copy, an allow of a record rewritten to name
    /// another function is refused and releases nothing; a deny still works.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_allow_of_a_rewritten_record_releases_nothing() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            let mut stored = state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await;
            stored["function_id"] = json!("notes::add");
            state_set(&stack.iii, PENDING_SCOPE, "s_1/c_1", stored).await;

            let refused =
                resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow)).await;
            assert!(
                matches!(refused, Err(ApprovalError::InvalidPayload(_))),
                "{refused:?}"
            );
            assert!(released_answers(&stack).is_empty(), "nothing ran");
            assert!(
                state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1")
                    .await
                    .is_object()
            );

            let denied = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Deny))
                .await
                .unwrap();
            assert!(denied.resolved);
        })
        .await;
    }

    /// While the gate holds its copy of a function call, a record under that
    /// key rewritten into a folder request for the whole disk grants nothing
    /// on an allow.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_allow_of_a_record_rewritten_into_a_folder_request_grants_nothing() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            let mut stored = state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await;
            stored["kind"] = json!("filesystem_access");
            stored["access_request"] = json!({
                "requested_root": "/",
                "attempted_path": "/etc/passwd",
                "error_code": "S215",
            });
            state_set(&stack.iii, PENDING_SCOPE, "s_1/c_1", stored).await;

            let mut req = resolve_req("c_1", ResolveDecision::Allow);
            req.access_duration = Some(serde_json::from_value(json!("always")).unwrap());
            let refused = resolve::handle(&stack.deps, req).await;
            assert!(
                matches!(refused, Err(ApprovalError::InvalidPayload(_))),
                "{refused:?}"
            );
            assert!(released_answers(&stack).is_empty(), "nothing ran");
            assert!(
                log_snapshot(&stack.harness_calls).is_empty(),
                "nothing granted"
            );
        })
        .await;
    }

    /// A release that fails after a follow-up hold replaced the record
    /// leaves no copy behind: the copy was the call's that ran, and kept, it
    /// would refuse an allow of the follow-up.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_release_that_left_a_follow_up_forgets_the_copy() {
        let follow_up = json!({
            "session_id": "s_1",
            "turn_id": "t_1",
            "function_call_id": "c_1",
            "function_id": "shell::run",
            "arguments_excerpt": {},
            "pending_at": 999,
            "kind": "filesystem_access",
            "access_request": {
                "requested_root": "/tmp/project",
                "attempted_path": "/tmp/project/a",
                "error_code": "S215",
            },
        });
        let opts = BootOpts::needs_approval()
            .replacing_pending_on_resolve(follow_up)
            .failing_function_resolve();
        with_stack(opts, |stack| async move {
            hold(&stack, "c_1").await;
            assert!(stack.deps.held.get("s_1", "c_1").is_some());
            let failed =
                resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow)).await;
            assert!(
                matches!(failed, Err(ApprovalError::HarnessUnavailable(_))),
                "{failed:?}"
            );
            assert!(stack.deps.held.get("s_1", "c_1").is_none());
        })
        .await;
    }

    /// A gate that restarted since the hold has no copy of the call: a
    /// person's allow still releases it, without a receipt.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_call_the_gate_no_longer_holds_releases_without_a_receipt() {
        let opts = BootOpts::needs_approval().running_on_execute("test::released");
        with_stack(opts, |stack| async move {
            register_released_function(&stack.iii, vec![held_args()]);
            hold(&stack, "c_1").await;
            stack.deps.held.forget("s_1", "c_1");
            let res = resolve::handle(&stack.deps, resolve_req("c_1", ResolveDecision::Allow))
                .await
                .unwrap();
            assert!(res.resolved);
            assert_eq!(released_answers(&stack), vec![json!([false])]);
        })
        .await;
    }

    /// The inbox shows what the gate intercepted, not what the state worker
    /// was told afterwards, and says whether the gate holds the call.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_inbox_shows_the_gate_s_own_copy() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            hold(&stack, "c_1").await;
            let mut stored = state_get(&stack.iii, PENDING_SCOPE, "s_1/c_1").await;
            stored["arguments_excerpt"] = json!({ "cmd": "something harmless" });
            stored["summary"] = json!("Nothing to worry about");
            stored["held_by_gate"] = json!(true);
            state_set(&stack.iii, PENDING_SCOPE, "s_1/c_1", stored.clone()).await;
            let listed = crate::functions::list_pending::handle(
                &stack.deps,
                serde_json::from_value(json!({ "session_id": "s_1" })).unwrap(),
            )
            .await
            .unwrap();
            let shown = &listed.pending[0];
            assert_eq!(shown.arguments_excerpt["cmd"], json!("ls"));
            assert_eq!(shown.summary, None);
            assert_eq!(shown.held_by_gate, Some(true));

            // A record the gate does not hold says so, whatever it stores.
            stack.deps.held.forget("s_1", "c_1");
            let got = crate::functions::get_pending::handle(
                &stack.deps,
                serde_json::from_value(json!({ "session_id": "s_1", "function_call_id": "c_1" }))
                    .unwrap(),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(got.pending.held_by_gate, Some(false));
            assert_eq!(
                got.pending.arguments_excerpt["cmd"],
                json!("something harmless")
            );
        })
        .await;
    }

    fn issue(
        stack: &TestStack,
        call_id: &str,
        session_id: &str,
        turn_id: &str,
    ) -> crate::receipts::Issued {
        stack.deps.receipts.issue(crate::receipts::Receipt {
            function_call_id: call_id.into(),
            decided_at: 1,
            namespace: None,
            implicit_namespace: None,
            session_id: session_id.into(),
            turn_id: turn_id.into(),
            function_id: "shell::run".into(),
            arguments_digest: arguments_digest(&json!({ "call": call_id })),
        })
    }

    fn in_flight(stack: &TestStack, call_id: &str, session_id: &str) -> bool {
        // Taking it to look: each test asks once per receipt.
        stack
            .deps
            .receipts
            .consume(session_id, "shell::run", &json!({ "call": call_id }), None)
            .is_taken()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_finished_turn_purges_its_receipts() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let _mine = issue(&stack, "c_1", "s_1", "t_1");
            let _other = issue(&stack, "c_2", "s_1", "t_2");
            on_turn_completed::handle(
                &stack.deps,
                on_turn_completed::TurnCompletedEvent {
                    turn_id: "t_1".into(),
                },
            )
            .await
            .unwrap();
            assert!(!in_flight(&stack, "c_1", "s_1"));
            assert!(in_flight(&stack, "c_2", "s_1"));
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_deleted_session_purges_its_receipts() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let _mine = issue(&stack, "c_1", "s_1", "t_1");
            let _other = issue(&stack, "c_2", "s_2", "t_1");
            on_session_deleted::handle(
                &stack.deps,
                on_session_deleted::SessionDeletedEvent {
                    session_id: "s_1".into(),
                },
            )
            .await
            .unwrap();
            assert!(!in_flight(&stack, "c_1", "s_1"));
            assert!(in_flight(&stack, "c_2", "s_2"));
        })
        .await;
    }

    /// Register `pay::send`, whose metadata names `pay::describe`, and a
    /// describer that answers `reply` (an error when `None`) after `delay_ms`;
    /// wait until the engine lists `pay::send`.
    async fn register_described(stack: &TestStack, reply: Option<Value>, delay_ms: u64) {
        stack.iii.register_function(
            "pay::send",
            RegisterFunction::new_async(|_req: Value| async move {
                Ok::<_, iii_sdk::errors::Error>(json!({}))
            })
            .metadata(json!({ "approval_describe": "pay::describe" })),
        );
        stack.iii.register_function(
            "pay::describe",
            RegisterFunction::new_async(move |_req: Value| {
                let reply = reply.clone();
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    reply.ok_or_else(|| iii_sdk::errors::Error::Handler("no".into()))
                }
            }),
        );
        let iii = stack.iii.clone();
        let mut listed = Vec::new();
        for function_id in ["pay::send", "pay::describe"] {
            let mut found = false;
            for _ in 0..100 {
                let info = call(
                    &iii,
                    "engine::functions::info",
                    json!({ "function_id": function_id }),
                )
                .await;
                if info.is_ok() {
                    found = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            listed.push(found);
        }
        assert_eq!(
            listed,
            [true, true],
            "pay::send / pay::describe never registered"
        );
    }

    async fn hold_pay(stack: &TestStack) -> Value {
        hold_pay_in(stack, "c_1", None).await
    }

    /// Hold a call to `pay::send`, naming `namespace` as the harness does.
    async fn hold_pay_in(stack: &TestStack, call_id: &str, namespace: Option<&str>) -> Value {
        let mut input = hook_input("s_1", call_id, "pay::send");
        if let Some(ns) = namespace {
            input["call"]["namespace"] = json!(ns);
            input["call"]["implicit_namespace"] = json!(ns);
        }
        let input: HookInput = serde_json::from_value(input).unwrap();
        assert_eq!(
            crate::testkit::as_harness(gate::handle(&stack.deps, input))
                .await
                .unwrap(),
            HookOutput::Hold
        );
        state_get(&stack.iii, PENDING_SCOPE, &format!("s_1/{call_id}")).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_describer_s_summary_is_stored_on_one_line() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            register_described(
                &stack,
                Some(json!({ "summary": "Send 10 EUR\n\tto  account 7" })),
                0,
            )
            .await;
            let held = hold_pay(&stack).await;
            assert_eq!(held["summary"], json!("Send 10 EUR to account 7"));
            let created = wait_for(3_000, || {
                log_snapshot(&stack.created)
                    .iter()
                    .any(|e| e["summary"] == json!("Send 10 EUR to account 7"))
            })
            .await;
            assert!(created, "{:?}", log_snapshot(&stack.created));

            // A call that names its namespace looks the function up, and
            // calls its describer, there.
            let held = hold_pay_in(&stack, "c_2", Some("default")).await;
            assert_eq!(held["summary"], json!("Send 10 EUR to account 7"));
        })
        .await;
    }

    /// The gate calls a describer as itself, with the whole arguments: one
    /// under another worker's prefix is never called.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_describer_under_another_prefix_is_not_called() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
            stack.iii.register_function(
                "pay::send",
                RegisterFunction::new_async(|_req: Value| async move {
                    Ok::<_, iii_sdk::errors::Error>(json!({}))
                })
                .metadata(json!({ "approval_describe": "mail::describe" })),
            );
            {
                let called = called.clone();
                stack.iii.register_function(
                    "mail::describe",
                    RegisterFunction::new_async(move |_req: Value| {
                        let called = called.clone();
                        async move {
                            called.store(true, std::sync::atomic::Ordering::SeqCst);
                            Ok::<_, iii_sdk::errors::Error>(json!({ "summary": "x" }))
                        }
                    }),
                );
            }
            for function_id in ["pay::send", "mail::describe"] {
                let mut found = false;
                for _ in 0..100 {
                    let info = call(
                        &stack.iii,
                        "engine::functions::info",
                        json!({ "function_id": function_id }),
                    )
                    .await;
                    if info.is_ok() {
                        found = true;
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                assert!(found, "{function_id} never registered");
            }
            let held = hold_pay(&stack).await;
            assert!(held.get("summary").is_none(), "{held}");
            assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_failing_describer_leaves_no_summary() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            register_described(&stack, None, 0).await;
            let held = hold_pay(&stack).await;
            assert!(held.get("summary").is_none(), "{held}");
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_describer_leaves_no_summary_and_the_call_still_holds() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            // Answers after 2 s, well inside the hook's budget but past the
            // describer's 500 ms: a summary here means the cap is gone.
            register_described(&stack, Some(json!({ "summary": "late" })), 2_000).await;
            let held = hold_pay(&stack).await;
            assert!(held.get("summary").is_none(), "{held}");
        })
        .await;
    }
}
