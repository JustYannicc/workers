//! The `approval::*` functions. Each `<verb>.rs` holds a
//! `pub async fn handle(deps, req)` that the registration closure wraps;
//! tests call the same `handle` functions directly, so engine-free tests
//! exercise the exact production code path.

pub mod approve_always;
pub mod challenge;
pub mod clear_settings;
pub mod consume_receipt;
pub mod evaluate;
pub mod filesystem_access_watch;
pub mod gate;
pub mod get_pending;
pub mod get_settings;
pub mod list_pending;
pub mod on_session_deleted;
pub mod on_turn_completed;
pub mod purge;
pub mod resolve;
pub mod set_mode;

pub mod add_always_allow;
pub mod remove_always_allow;

use std::future::Future;
use std::sync::Arc;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::config::WorkerConfig;
use crate::configuration::ConfigCell;
use crate::error::ApprovalError;
use crate::events::EventSink;

// ---------------------------------------------------------------------------
// Function ID + description constants — single source of truth consumed by
// both register_all and catalog().
// ---------------------------------------------------------------------------

pub const GATE_ID: &str = "approval::gate";
pub const GATE_DESC: &str = "pre_call hook (observer of harness::hook::on-pre-call): evaluate the permission model and answer continue / deny / hold; writes the pending inbox record on hold. Called by the harness only.";

pub const FILESYSTEM_ACCESS_WATCH_ID: &str = "approval::filesystem-access-watch";
pub const FILESYSTEM_ACCESS_WATCH_DESC: &str = "post_call hook (observer of harness::hook::on-post-call): watch shell::*/coder::* dispatch failures for a jail-scope filesystem_access_request and hold a filesystem_access pending approval for it. Called by the harness only.";

pub const RESOLVE_ID: &str = "approval::resolve";
pub const RESOLVE_DESC: &str = "Apply a human decision to a held call: release it for execution (allow) or deliver a denial (deny). With `expected`, an allow is refused unless the call is still the one shown (its pending_at and the digest of its shown arguments). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const LIST_PENDING_ID: &str = "approval::list-pending";
pub const LIST_PENDING_DESC: &str = "The pending inbox across sessions, with tenancy filters; the catch-up path for notification workers after a restart.";

pub const GET_PENDING_ID: &str = "approval::get-pending";
pub const GET_PENDING_DESC: &str = "Read one pending record; null when resolved or unknown.";

pub const SET_MODE_ID: &str = "approval::set-mode";
pub const SET_MODE_DESC: &str = "Set the session's permission mode (manual / auto / full). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const ADD_ALWAYS_ALLOW_ID: &str = "approval::add-always-allow";
pub const ADD_ALWAYS_ALLOW_DESC: &str = "Add a function to the session's auto-mode trust list (idempotent). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const REMOVE_ALWAYS_ALLOW_ID: &str = "approval::remove-always-allow";
pub const REMOVE_ALWAYS_ALLOW_DESC: &str = "Remove a function from the session's auto-mode trust list (no-op when absent). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const APPROVE_ALWAYS_ID: &str = "approval::approve-always";
pub const APPROVE_ALWAYS_DESC: &str = "Record a per-session 'approve always' grant (honoured in every mode). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const EVALUATE_ID: &str = "approval::evaluate";
pub const EVALUATE_DESC: &str = "Report what approval::gate WOULD decide for a function id (allow / deny / needs_approval) without deciding it: no pending record, no writes. Called by the harness before an agent observes a function with an ordinary function as the target, since an observer's target runs outside any turn and cannot ask a human.";

pub const CONSUME_RECEIPT_ID: &str = "approval::receipt::consume";
pub const CONSUME_RECEIPT_DESC: &str = "Ask, from inside a function, whether a person allowed exactly this call through approval::resolve: takes the single-use receipt for these session, function, namespace and arguments (compared by sha256 of canonical JSON) and answers approved: true once. Grants, mode full, allow rules and policy allows leave no receipt. With a nonce and a receipt key loaded (--receipt-key), an approved answer carries the gate's Ed25519 signature. Human-only for agents.";

pub const PINNED_ID: &str = "approval::pinned";
pub const PINNED_DESC: &str = "Read what the gate pinned at start (--pinned): the decider keys every decision must be signed with (public keys) and the base of never, ask_each_time and always_ask, which no configuration::set removes from, and the receipt key's public half (--receipt-key); never writes.";
pub const GET_SETTINGS_ID: &str = "approval::get-settings";
pub const GET_SETTINGS_DESC: &str = "Read the session's effective settings (stored record or configuration defaults); never writes.";

pub const CLEAR_SETTINGS_ID: &str = "approval::clear-settings";
pub const CLEAR_SETTINGS_DESC: &str = "Drop the session's stored settings record (revert to configuration defaults). Only a caller the gate's `deciders` names (by default `iii call`), and once `decider_keys` is set, with a signature over its `approval::challenge`.";

pub const ON_SESSION_DELETED_ID: &str = "approval::on-session-deleted";
pub const ON_SESSION_DELETED_DESC: &str =
    "Internal: observer of session::on-deleted (purge the session's settings and pending records).";

pub const ON_TURN_COMPLETED_ID: &str = "approval::on-turn-completed";
pub const ON_TURN_COMPLETED_DESC: &str =
    "Internal: observer of harness::on-turn-completed (purge the turn's pending records).";

/// Everything a function handler needs.
pub struct Deps {
    pub iii: Arc<IIIClient>,
    pub sink: Arc<dyn EventSink>,
    /// Hot-swappable config snapshot, sourced from the `configuration`
    /// worker and reloaded live (see [`crate::configuration`]).
    pub config: ConfigCell,
    /// Approval receipts in flight (see [`crate::receipts`]).
    pub receipts: crate::receipts::ReceiptStore,
    /// The gate's own copy of each call it holds (see [`crate::held`]).
    pub held: crate::held::HeldCalls,
    /// The ids of the observers through which the engine delivers the two
    /// purges' events ([`observe_purges`]); a purge runs for no other.
    pub purge_observers: PurgeObservers,
    /// The challenges issued to deciders and not yet answered (see
    /// [`crate::signed`]).
    pub challenges: std::sync::Arc<crate::signed::Challenges>,
    /// What the gate pinned at start (see [`crate::pinned`]).
    pub pinned: std::sync::Arc<crate::pinned::PinState>,
    /// The floor of the snapshot last read, compiled once (see
    /// [`crate::floor`]).
    pub floor: crate::floor::FloorCache,
}

/// The ids of this worker's own observers of the purge events.
pub type PurgeObservers = std::sync::Arc<std::sync::RwLock<Vec<String>>>;

/// The event sources the purges observe: both are private to their worker,
/// so only that worker's calls are delivered through these observers.
const SESSION_ON_DELETED_FN: &str = "session::on-deleted";
const HARNESS_ON_TURN_COMPLETED_FN: &str = "harness::on-turn-completed";

/// Observe the two purge events and remember the observers' ids, so the
/// purges accept only deliveries through them.
pub fn observe_purges(iii: &IIIClient, deps: &Deps) {
    use iii_sdk::{Capture, Source};
    let handles = [
        iii.observe(
            Source::function(SESSION_ON_DELETED_FN).capture([Capture::Output]),
            ON_SESSION_DELETED_ID,
        ),
        iii.observe(
            Source::function(HARNESS_ON_TURN_COMPLETED_FN).capture([Capture::Output]),
            ON_TURN_COMPLETED_ID,
        ),
    ];
    let mut ids = deps
        .purge_observers
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ids.extend(handles.iter().map(|handle| handle.id().to_string()));
}

impl Deps {
    /// Take a cheap snapshot of the current config. Handlers call this
    /// once at the top of a request and read fields off the returned
    /// `Arc`; a concurrent hot-reload swaps the cell without disturbing
    /// snapshots already taken.
    pub async fn config(&self) -> Arc<WorkerConfig> {
        self.config.read().await.clone()
    }

    /// The compiled floor of `cfg`, a snapshot [`Self::config`] returned:
    /// compiled the first time that snapshot is seen.
    pub async fn floor(&self, cfg: &Arc<WorkerConfig>) -> Arc<crate::floor::CompiledFloor> {
        self.floor.get(cfg).await
    }
}

/// Metadata on `approval::gate`: tells the harness this gate judges a call
/// by its namespace. A harness that sees an older gate refuses calls in
/// another namespace.
pub fn gate_metadata() -> serde_json::Value {
    serde_json::json!({ "call_namespace": true })
}

/// Grant writes: an empty namespace is an error, never `None` (that would
/// widen the grant to the implicit namespace).
pub(crate) fn validate_namespace(
    namespace: Option<&str>,
) -> Result<(), crate::error::ApprovalError> {
    match namespace {
        Some(ns) if ns.trim().is_empty() => Err(crate::error::ApprovalError::InvalidPayload(
            "namespace must be a non-empty string".to_string(),
        )),
        _ => Ok(()),
    }
}

/// Wrap one typed handler, mapping `ApprovalError` into the wire error
/// shape (`code: message`).
fn registration<Req, Resp, F, Fut>(
    deps: &Arc<Deps>,
    id: &str,
    description: &str,
    handler: F,
) -> RegisterFunction
where
    Req: DeserializeOwned + JsonSchema + Send + 'static,
    Resp: Serialize + JsonSchema + Send + 'static,
    F: Fn(Arc<Deps>, Req) -> Fut + Send + Sync + Clone + 'static,
    Fut: Future<Output = Result<Resp, ApprovalError>> + Send + 'static,
{
    let deps = deps.clone();
    let decides = DECISION_IDS.contains(&id);
    let event = EVENT_IDS.contains(&id);
    let observable = !UNOBSERVABLE_IDS.contains(&id);
    let id = id.to_string();
    if decides {
        // A decision is read raw, so its signature can be checked against
        // the very request it signs before the request is decoded.
        return RegisterFunction::new_async(move |raw: Value| {
            let deps = deps.clone();
            let handler = handler.clone();
            let id = id.clone();
            async move {
                require_decider(&deps, &id).await?;
                // A resolve is bound to the record it acts on, so its
                // signature is checked where it reads that record
                // (`resolve::handle`, through `resolve::SIGNED`), not here.
                if id != RESOLVE_ID {
                    require_signature(&deps, &id, Some(&raw), None).await?;
                }
                let req: Req = serde_json::from_value(crate::signed::unsigned(&raw))
                    .map_err(|e| ApprovalError::InvalidPayload(e.to_string()))?;
                crate::functions::resolve::SIGNED
                    .scope(Some(raw), handler(deps, req))
                    .await
                    .map_err(Error::from)
            }
        })
        .description(description)
        .observable(observable)
        .request_format(signed_request_format::<Req>());
    }
    RegisterFunction::new_async(move |req: Req| {
        let deps = deps.clone();
        let handler = handler.clone();
        let id = id.clone();
        async move {
            if event {
                require_activation(&deps, &id)?;
            }
            handler(deps, req).await.map_err(Error::from)
        }
    })
    .description(description)
    .observable(observable)
}

/// Register one typed handler under `id`.
fn register<Req, Resp, F, Fut>(
    iii: &Arc<IIIClient>,
    deps: &Arc<Deps>,
    id: &str,
    description: &str,
    handler: F,
) where
    Req: DeserializeOwned + JsonSchema + Send + 'static,
    Resp: Serialize + JsonSchema + Send + 'static,
    F: Fn(Arc<Deps>, Req) -> Fut + Send + Sync + Clone + 'static,
    Fut: Future<Output = Result<Resp, ApprovalError>> + Send + 'static,
{
    iii.register_function(id, registration(deps, id, description, handler));
}

/// The functions that decide for a person: only a caller the configuration's
/// `deciders` names may call them (see [`crate::deciders`]).
pub const DECISION_IDS: &[&str] = &[
    RESOLVE_ID,
    APPROVE_ALWAYS_ID,
    SET_MODE_ID,
    ADD_ALWAYS_ALLOW_ID,
    REMOVE_ALWAYS_ALLOW_ID,
    CLEAR_SETTINGS_ID,
];

/// Functions whose payloads carry a held call's whole arguments (or a
/// decider's view of them): nobody may observe them.
pub const UNOBSERVABLE_IDS: &[&str] = &[
    GATE_ID,
    GET_PENDING_ID,
    CONSUME_RECEIPT_ID,
    challenge::CHALLENGE_ID,
];

/// The purges the engine delivers as observer activations. A direct call by
/// any worker would let it forge an event and drop live pending calls, their
/// receipts and the gate's copies; only the harness makes one
/// ([`harness_deletes_session`]).
pub const EVENT_IDS: &[&str] = &[ON_TURN_COMPLETED_ID, ON_SESSION_DELETED_ID];

/// The caller name the engine stamps on an observer's delivery.
const ENGINE_CALLER: &str = "iii-engine";

/// Whether this is the harness's own direct call of the session purge:
/// `harness::delete-session-tree` purges a session here, and checks that it
/// did, before it deletes the session.
fn harness_deletes_session(function_id: &str) -> bool {
    function_id == ON_SESSION_DELETED_ID
        && crate::deciders::caller_name().as_deref() == Some(crate::held::HOLDER)
        && iii_sdk::current_invocation().is_some_and(|ctx| ctx.activation.is_none())
}

/// Refuse a call to an event function that is neither the engine delivering
/// an event through one of this worker's own observers of it nor the harness
/// deleting a session ([`harness_deletes_session`]). Any worker can
/// set up an observer aimed at a purge, or call through one with a payload
/// of its choosing: only the gate's own observers, of sources private to
/// their workers, carry real events.
fn require_activation(deps: &Deps, function_id: &str) -> Result<(), ApprovalError> {
    let ours = deps
        .purge_observers
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    // The engine's own delivery carries its name as the caller; a call
    // through the observer that the source's host makes carries the host's.
    let activated = iii_sdk::current_invocation().is_some_and(|ctx| {
        let from_engine = ctx
            .caller
            .as_ref()
            .and_then(|caller| caller.worker_name.as_deref())
            == Some(ENGINE_CALLER);
        from_engine
            && ctx
                .activation
                .as_ref()
                .is_some_and(|activation| ours.contains(&activation.observer_id))
    });
    if activated || harness_deletes_session(function_id) {
        Ok(())
    } else {
        tracing::warn!(
            function_id,
            "approval-gate refused a call to an event function"
        );
        Err(ApprovalError::InvalidPayload(format!(
            "{function_id} does not take this caller's calls: it runs for the event it observes"
        )))
    }
}

/// A decision's request format: the request's own, plus the signature and
/// the challenge's nonce a signed decision carries (see [`crate::signed`]).
fn signed_request_format<Req: JsonSchema>() -> Value {
    with_signature(
        serde_json::to_value(
            schemars::r#gen::SchemaSettings::draft07()
                .into_generator()
                .into_root_schema_for::<Req>(),
        )
        .unwrap_or_default(),
    )
}

fn with_signature(mut schema: Value) -> Value {
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.insert(
            crate::signed::SIGNATURE_FIELD.into(),
            serde_json::json!({
                "type": "string",
                "description": "An OpenSSH signature (SSHSIG, namespace `approval`) by one of the configured `decider_keys` over the message `approval::challenge` returned for this request. Required once `decider_keys` is set."
            }),
        );
        properties.insert(
            crate::signed::NONCE_FIELD.into(),
            serde_json::json!({
                "type": "string",
                "description": "The nonce of the challenge the signature answers. Required once `decider_keys` is set."
            }),
        );
    }
    schema
}

/// `approval::pinned` takes nothing.
#[derive(Debug, Default, serde::Deserialize, JsonSchema)]
pub struct PinnedRequest {}

/// What an `approval::resolve` is bound to: the gate's own copy of the call
/// (its turn, function, namespaces, arguments digest and when it was held)
/// and the stored record the resolve acts on (its kind, folder request,
/// turn, function and namespaces). The message shows the function, the
/// namespace, the kind and a folder request's folder; the rest is bound
/// without being shown. `None` when there is neither.
pub fn binding_of(
    copy: Option<crate::held::Held>,
    record: Option<&crate::types::PendingApprovalRecord>,
    stored: Option<&Value>,
) -> Option<crate::signed::HeldBinding> {
    let (function_id, namespace) = match (&copy, record) {
        (Some(held), _) => (held.function_id.clone(), held.namespace.clone()),
        (None, Some(record)) => (record.function_id.clone(), record.namespace.clone()),
        (None, None) => return None,
    };
    // A digest of the arguments as `approval::get-pending` shows them whole
    // (credential values hidden), so a decider's client can check that what
    // it showed is what is signed for, without the digest of the hidden
    // values a short secret could be guessed from.
    let shown_arguments = copy.as_ref().map(|held| {
        crate::receipts::arguments_digest(&crate::redact::redact_secrets(&held.arguments))
    });
    let shown = serde_json::json!({
        "function_id": function_id,
        "namespace": namespace,
        "arguments_digest": shown_arguments,
        "kind": record.map(|r| r.kind),
        "folder": record
            .and_then(|r| r.access_request.as_ref())
            .map(|a| a.requested_root.clone()),
    });
    let bound = serde_json::json!({
        "copy": copy.map(|held| serde_json::json!({
            "turn_id": held.turn_id,
            "function_id": held.function_id,
            "namespace": held.namespace,
            "implicit_namespace": held.implicit_namespace,
            "arguments_digest": held.arguments_digest,
            "pending_at": held.pending_at,
        })),
        "record": record.map(|record| serde_json::json!({
            "kind": record.kind,
            "access_request": record.access_request,
            "turn_id": record.turn_id,
            "function_id": record.function_id,
            "namespace": record.namespace,
            "implicit_namespace": record.implicit_namespace,
            "pending_at": record.pending_at,
        })),
        // The whole record as stored (its excerpt, depth and session fields
        // included), less the approval mark a resolve sets.
        "stored": stored.map(|stored| {
            let mut unmarked = stored.clone();
            if let Some(fields) = unmarked.as_object_mut() {
                fields.remove("approved");
            }
            crate::receipts::arguments_digest(&unmarked)
        }),
    });
    Some(crate::signed::HeldBinding { shown, bound })
}

/// The binding of the `approval::resolve` `request` names, read now, for a
/// challenge. Other decisions name what they change in their request, which
/// the signature binds whole.
pub async fn held_binding(
    deps: &Deps,
    function_id: &str,
    request: &Value,
) -> Result<Option<crate::signed::HeldBinding>, ApprovalError> {
    if function_id != RESOLVE_ID {
        return Ok(None);
    }
    let (Some(session_id), Some(function_call_id)) = (
        request.get("session_id").and_then(Value::as_str),
        request.get("function_call_id").and_then(Value::as_str),
    ) else {
        return Ok(None);
    };
    let record = crate::pending::read(deps.iii.as_ref(), session_id, function_call_id)
        .await
        .map_err(|e| ApprovalError::StateUnavailable(format!("pending record read failed: {e}")))?;
    Ok(binding_of(
        deps.held.get(session_id, function_call_id),
        record.as_ref().map(|(record, _)| record),
        record.as_ref().map(|(_, stored)| stored),
    ))
}

/// Once `decider_keys` is set, refuse a decision that does not carry a
/// signature by one of them over the challenge issued for exactly this
/// request and `held` binding. `signed` is the decision's raw request, with
/// its `signature` and `nonce`; `None` (a call from inside the gate, which
/// carries none) is refused while keys are set. With no keys a decider's
/// name is enough, as before. Answers whether keys were set, from the one
/// configuration snapshot it checked against.
pub async fn require_signature(
    deps: &Deps,
    function_id: &str,
    signed: Option<&Value>,
    held: Option<&crate::signed::HeldBinding>,
) -> Result<bool, ApprovalError> {
    let keys = deps.config().await.decider_keys.clone();
    if keys.is_empty() {
        return Ok(false);
    }
    let needs = || {
        ApprovalError::NotADecider(format!(
            "{function_id} needs a signature by a decider key: ask approval::challenge for this request, sign its message, and send signature and nonce with it"
        ))
    };
    let request = signed.ok_or_else(needs)?;
    let field = |name: &str| {
        request
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let (Some(signature), Some(nonce)) = (
        field(crate::signed::SIGNATURE_FIELD),
        field(crate::signed::NONCE_FIELD),
    ) else {
        return Err(needs());
    };
    match deps.challenges.verify(
        function_id,
        request,
        held,
        &nonce,
        &signature,
        &keys,
        deps.challenges.now(),
    ) {
        Ok(key) => {
            tracing::info!(function_id, key, "approval-gate took a signed decision");
            Ok(true)
        }
        Err(why) => {
            tracing::warn!(function_id, "approval-gate refused a decision: {why}");
            Err(ApprovalError::NotADecider(why))
        }
    }
}

/// Refuse a decision from a caller `deciders` does not name.
pub async fn require_decider(deps: &Deps, function_id: &str) -> Result<(), ApprovalError> {
    let caller = crate::deciders::caller_name();
    let deciders = deps.config().await.deciders.clone();
    crate::deciders::admits(&deciders, caller.as_deref()).map_err(|why| {
        tracing::warn!(
            function_id,
            caller = caller.as_deref().unwrap_or("<none>"),
            "approval-gate refused a decision: {why}"
        );
        ApprovalError::NotADecider(why)
    })
}

pub fn register_all(iii: &Arc<IIIClient>, deps: &Arc<Deps>) {
    iii.register_function(
        GATE_ID,
        registration(deps, GATE_ID, GATE_DESC, |d, r| async move {
            gate::handle(&d, r).await
        })
        .metadata(gate_metadata()),
    );
    register(
        iii,
        deps,
        FILESYSTEM_ACCESS_WATCH_ID,
        FILESYSTEM_ACCESS_WATCH_DESC,
        |d, r| async move { filesystem_access_watch::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        challenge::CHALLENGE_ID,
        challenge::CHALLENGE_DESC,
        |d, r| async move { challenge::handle(&d, r).await },
    );
    register(iii, deps, RESOLVE_ID, RESOLVE_DESC, |d, r| async move {
        resolve::handle(&d, r).await
    });
    register(iii, deps, EVALUATE_ID, EVALUATE_DESC, |d, r| async move {
        evaluate::handle(&d, r).await
    });
    register(
        iii,
        deps,
        LIST_PENDING_ID,
        LIST_PENDING_DESC,
        |d, r| async move { list_pending::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        GET_PENDING_ID,
        GET_PENDING_DESC,
        |d, r| async move { get_pending::handle(&d, r).await },
    );
    register(iii, deps, SET_MODE_ID, SET_MODE_DESC, |d, r| async move {
        set_mode::handle(&d, r).await
    });
    register(
        iii,
        deps,
        ADD_ALWAYS_ALLOW_ID,
        ADD_ALWAYS_ALLOW_DESC,
        |d, r| async move { add_always_allow::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        REMOVE_ALWAYS_ALLOW_ID,
        REMOVE_ALWAYS_ALLOW_DESC,
        |d, r| async move { remove_always_allow::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        APPROVE_ALWAYS_ID,
        APPROVE_ALWAYS_DESC,
        |d, r| async move { approve_always::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        CONSUME_RECEIPT_ID,
        CONSUME_RECEIPT_DESC,
        |d, r| async move { consume_receipt::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        GET_SETTINGS_ID,
        GET_SETTINGS_DESC,
        |d, r| async move { get_settings::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        PINNED_ID,
        PINNED_DESC,
        |d, _r: PinnedRequest| async move { Ok::<_, ApprovalError>(d.pinned.report()) },
    );
    register(
        iii,
        deps,
        CLEAR_SETTINGS_ID,
        CLEAR_SETTINGS_DESC,
        |d, r| async move { clear_settings::handle(&d, r).await },
    );
    register(
        iii,
        deps,
        ON_SESSION_DELETED_ID,
        ON_SESSION_DELETED_DESC,
        |d, r| async move { on_session_deleted::handle_delivered(&d, r).await },
    );
    register(
        iii,
        deps,
        ON_TURN_COMPLETED_ID,
        ON_TURN_COMPLETED_DESC,
        |d, r| async move { on_turn_completed::handle_delivered(&d, r).await },
    );

    tracing::info!("all approval::* functions registered");
}

// ---------------------------------------------------------------------------
// Wire-surface catalog — golden-tested in tests/schemas.rs.
// ---------------------------------------------------------------------------

/// One function's complete agent-facing wire surface: id, registration
/// description, and the schemars-derived request/response schemas.
pub struct FunctionSpec {
    pub function_id: &'static str,
    pub description: &'static str,
    pub request_schema: schemars::schema::RootSchema,
    pub response_schema: schemars::schema::RootSchema,
}

/// Schema generation MUST mirror iii-sdk's internal `json_schema_for`
/// (`SchemaSettings::draft07()` on the handler's request/response types):
/// `RegisterFunction::new_async` auto-extracts schemas from the SAME structs
/// referenced here, with the same schemars 0.8 generator settings, so a
/// catalog snapshot pins exactly what registration emits.
fn schema_of<T: schemars::JsonSchema>() -> schemars::schema::RootSchema {
    schemars::r#gen::SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<T>()
}

fn spec<Req, Resp>(function_id: &'static str, description: &'static str) -> FunctionSpec
where
    Req: schemars::JsonSchema,
    Resp: schemars::JsonSchema,
{
    FunctionSpec {
        function_id,
        description,
        request_schema: schema_of::<Req>(),
        response_schema: schema_of::<Resp>(),
    }
}

/// The full wire-surface catalog, in registration order. Golden-tested in
/// `tests/schemas.rs`; keep in lockstep with `register_all`.
pub fn catalog() -> Vec<FunctionSpec> {
    use crate::types::{
        AlwaysAllowMutationRequest, ApproveAlwaysRequest, ClearSettingsRequest,
        ClearSettingsResponse, ConsumeReceiptRequest, ConsumeReceiptResponse, EvaluateRequest,
        EvaluateResponse, EventAck, GetPendingRequest, GetPendingResponse, GetSettingsRequest,
        GetSettingsResponse, HookInput, HookOutput, ListPendingRequest, ListPendingResponse,
        ResolveRequest, ResolveResponse, SetModeRequest, SettingsResponse,
    };
    use on_session_deleted::SessionDeletedEvent;
    use on_turn_completed::TurnCompletedEvent;

    vec![
        spec::<HookInput, HookOutput>(GATE_ID, GATE_DESC),
        spec::<HookInput, HookOutput>(FILESYSTEM_ACCESS_WATCH_ID, FILESYSTEM_ACCESS_WATCH_DESC),
        spec::<challenge::ChallengeRequest, crate::signed::Issued>(
            challenge::CHALLENGE_ID,
            challenge::CHALLENGE_DESC,
        ),
        spec::<ResolveRequest, ResolveResponse>(RESOLVE_ID, RESOLVE_DESC),
        spec::<EvaluateRequest, EvaluateResponse>(EVALUATE_ID, EVALUATE_DESC),
        spec::<ListPendingRequest, ListPendingResponse>(LIST_PENDING_ID, LIST_PENDING_DESC),
        spec::<GetPendingRequest, Option<GetPendingResponse>>(GET_PENDING_ID, GET_PENDING_DESC),
        spec::<SetModeRequest, SettingsResponse>(SET_MODE_ID, SET_MODE_DESC),
        spec::<AlwaysAllowMutationRequest, SettingsResponse>(
            ADD_ALWAYS_ALLOW_ID,
            ADD_ALWAYS_ALLOW_DESC,
        ),
        spec::<AlwaysAllowMutationRequest, SettingsResponse>(
            REMOVE_ALWAYS_ALLOW_ID,
            REMOVE_ALWAYS_ALLOW_DESC,
        ),
        spec::<ApproveAlwaysRequest, SettingsResponse>(APPROVE_ALWAYS_ID, APPROVE_ALWAYS_DESC),
        spec::<ConsumeReceiptRequest, ConsumeReceiptResponse>(
            CONSUME_RECEIPT_ID,
            CONSUME_RECEIPT_DESC,
        ),
        spec::<GetSettingsRequest, GetSettingsResponse>(GET_SETTINGS_ID, GET_SETTINGS_DESC),
        spec::<PinnedRequest, crate::pinned::PinnedReport>(PINNED_ID, PINNED_DESC),
        spec::<ClearSettingsRequest, ClearSettingsResponse>(CLEAR_SETTINGS_ID, CLEAR_SETTINGS_DESC),
        spec::<crate::observed::Delivered<SessionDeletedEvent>, EventAck>(
            ON_SESSION_DELETED_ID,
            ON_SESSION_DELETED_DESC,
        ),
        spec::<crate::observed::Delivered<TurnCompletedEvent>, EventAck>(
            ON_TURN_COMPLETED_ID,
            ON_TURN_COMPLETED_DESC,
        ),
    ]
    .into_iter()
    .map(|mut spec| {
        // A decision registers its request format with the two fields a
        // signed decision adds (see `registration`).
        if DECISION_IDS.contains(&spec.function_id) {
            let signed =
                with_signature(serde_json::to_value(&spec.request_schema).unwrap_or_default());
            spec.request_schema = serde_json::from_value(signed).expect("a signed request format");
        }
        spec
    })
    .collect()
}

// ---------------------------------------------------------------------------
// Event function catalog.
// ---------------------------------------------------------------------------

/// The two event functions registered by `events::register_functions`, in
/// registration order. Each handler returns the event it is called with, so
/// the request and response schemas are the event's. Golden-tested in
/// `tests/schemas.rs`.
pub fn event_catalog() -> Vec<FunctionSpec> {
    use crate::events::{
        ON_PENDING_CREATED_DESC, ON_PENDING_CREATED_FN, ON_PENDING_RESOLVED_DESC,
        ON_PENDING_RESOLVED_FN,
    };
    use crate::types::{PendingCreatedEvent, PendingResolvedEvent};

    vec![
        spec::<PendingCreatedEvent, PendingCreatedEvent>(
            ON_PENDING_CREATED_FN,
            ON_PENDING_CREATED_DESC,
        ),
        spec::<PendingResolvedEvent, PendingResolvedEvent>(
            ON_PENDING_RESOLVED_FN,
            ON_PENDING_RESOLVED_DESC,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::validate_namespace;

    #[test]
    fn a_blank_namespace_is_rejected() {
        assert!(validate_namespace(Some("")).is_err());
        assert!(validate_namespace(Some("  ")).is_err());
        assert!(validate_namespace(Some("laptop")).is_ok());
        assert!(validate_namespace(None).is_ok());
    }
}
