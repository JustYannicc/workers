//! Integration with the `configuration` worker — register the schema,
//! fetch the authoritative value at boot, and hot-reload it when it
//! changes. Mirrors [`context-manager`](../../context-manager/src/configuration.rs) /
//! [`session-manager`](../../session-manager/src/configuration.rs).
//!
//! Every configuration field hot-reloads via a snapshot swap — nothing
//! requires a restart. The observer of the harness's
//! `harness::hook::on-pre-call` is fixed at worker startup (consult on all
//! calls, fail closed).
//!
//! `configuration` is a REQUIRED boot dependency: a failed register/fetch
//! aborts startup (the gate must run on a known, authoritative policy
//! surface, never a guessed one).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{
    CallRequest, Capture, IIIClient, ObserverHandle, ObserverState, RegisterFunction, Source,
};
use serde_json::{Value, json};
use tokio::sync::RwLock;

use crate::config::WorkerConfig;
use crate::pinned::PinState;

/// Hot-swappable config snapshot shared with every handler. The
/// `Arc<RwLock<Arc<WorkerConfig>>>` shape lets a handler take a
/// `read().await` and `clone()` the inner `Arc` out (a cheap refcount
/// bump) without holding the lock across its work, while `apply_config`
/// whole-snapshot replaces the inner `Arc` under the write lock.
pub type ConfigCell = Arc<RwLock<Arc<WorkerConfig>>>;

pub const DEFAULT_CONFIG_ID: &str = "approval-gate";

/// The configuration entry this worker owns.
///
/// `III_CONFIG_NAME` when a supervisor set it, else the built-in name. A worker
/// that hardcodes its id turns that id into a global scarce name: two instances
/// share one entry and take turns overwriting it, and each write wakes both.
/// Being told which entry is its own is what lets them differ.
pub fn config_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        std::env::var("III_CONFIG_NAME")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_CONFIG_ID.to_string())
    })
    .as_str()
}
const CONFIG_FN_ID: &str = "approval::on-config-change";
const CONFIG_FN_DESC: &str = "Internal: hot-reload approval-gate from the authoritative \
     configuration when it changes — swaps the per-call snapshot (default_mode, rules, \
     grant_reask_limit, policy, never, always_ask, ask_each_time, deciders); under --pinned, decider_keys, the \
     policy and the floor's base stay as pinned (a stored entry only adds to never, always_ask and ask_each_time).";
/// The configuration worker's change event, observed by
/// [`observe_config_changes`].
const CONFIG_ON_UPDATED_FN: &str = "configuration::on-updated";
/// The harness's hook functions this worker observes.
pub const HOOK_ON_PRE_CALL_FN: &str = "harness::hook::on-pre-call";
pub const HOOK_ON_POST_CALL_FN: &str = "harness::hook::on-post-call";
const CONFIG_RETRIES: u32 = 3;
/// Base backoff between configuration RPC retries; multiplied by the
/// attempt number for a linear backoff (250ms, 500ms, …).
const CONFIG_RETRY_BACKOFF_MS: u64 = 250;

/// Fixed args of the `harness::hook::on-pre-call` observer — approval-gate
/// consults on every function call.
const HOOK_FUNCTIONS: &[&str] = &["*"];
pub(crate) const HOOK_TIMEOUT_MS: u64 = 5_000;
/// Kept back from the hook's budget for writing a pending record.
pub(crate) const HOLD_WRITE_RESERVE_MS: u64 = 750;
const HOOK_ON_ERROR: &str = "fail_closed";

/// Fixed args of the `harness::hook::on-post-call` observer for
/// `approval::filesystem-access-watch` — only `shell::*` / `coder::*`
/// dispatch results carry a `filesystem_access_request` worth watching for.
/// `fail_open`, where the pre-call gate fails closed: a crashed/timed-out
/// filesystem-access-watch must never turn an already-decided
/// function_result into a stuck call.
const FILESYSTEM_ACCESS_WATCH_FUNCTIONS: &[&str] = &["shell::*", "coder::*"];
const FILESYSTEM_ACCESS_WATCH_TIMEOUT_MS: u64 = 5_000;
const FILESYSTEM_ACCESS_WATCH_ON_ERROR: &str = "fail_open";

// Routed calls include engine metadata such as `_caller_worker_id`.
// The payload never controls which configuration entry is returned.
#[derive(serde::Deserialize, schemars::JsonSchema)]
struct ConfigurationIdentityRequest {}

#[derive(serde::Serialize, schemars::JsonSchema)]
struct ConfigurationIdentityResponse {
    id: String,
}

/// Register the schema, seeding only when no stored value exists. Publish
/// the instance's identity in its namespace so UI policy edits cannot target
/// another project's configuration.
pub async fn register_config(iii: &IIIClient, seed: Option<&WorkerConfig>) -> Result<(), String> {
    register_identity(iii);
    ensure_entry(iii, seed).await
}

/// Register `approval-gate::configuration-id`, which the console uses to find
/// this instance's entry. It stores nothing, so it is registered on every
/// start, a start on the pin included.
pub fn register_identity(iii: &IIIClient) {
    iii.register_function(
        "approval-gate::configuration-id",
        RegisterFunction::new(|_request: ConfigurationIdentityRequest| {
            Ok::<_, Error>(ConfigurationIdentityResponse {
                id: config_id().to_string(),
            })
        })
        .description(
            "Returns this approval-gate instance's configuration entry ID, without its value.",
        )
        .metadata(json!({ "internal": true })),
    );
}

/// Register the entry's schema and, when nothing is stored, the seed (else
/// the built-in default), atomically. Safe to call again: the start does,
/// and so does a gate that started on its pin, until the entry can be read.
pub async fn ensure_entry(iii: &IIIClient, seed: Option<&WorkerConfig>) -> Result<(), String> {
    let mut payload = json!({
        "id": config_id(),
        "name": "Approval Gate",
        "description": "Policy and decision surface settings: the deployment \
                        approval defaults (permission mode for new sessions \
                        and the auto-mode trust seed) and the agent permission \
                        rules, plus the optional policy function the gate \
                        asks about calls no rule matched and the floor no \
                        mode lifts (never, always_ask, ask_each_time).",
        "schema": WorkerConfig::json_schema(),
        "metadata": { "ui_form": DEFAULT_CONFIG_ID },
    });
    // The candidate (seed, else the built-in default) is forwarded
    // unconditionally: `configuration::ensure` installs it atomically ONLY
    // against an absent/null entry, so a stored operator/Compose override is
    // preserved without a client-side read-then-register race.
    payload["initial_value"] = seed.cloned().unwrap_or_default().to_json();
    ensure_configuration(iii, payload).await
}

/// The configuration the gate starts with: the stored entry (the built-in
/// default when it holds `null`) through `pinned`.
///
/// Under `--pinned`, nothing about the stored entry stops the gate: anything
/// that can `configuration::set` (or re-register) the entry could otherwise
/// keep the gate, its floor, its receipts and its keys down at its next
/// start, through a value that does not parse or validate, or one that makes
/// the read itself fail (an unset `${VAR}`, a value written under another
/// schema, one that expands past what a reply may carry, one too deep for
/// the reply to be read, an entry moved away). So any failure to read or use
/// the entry is logged and noted for `approval::pinned` by its kind only (the
/// value can hold expanded environment values; the note says whether the
/// value was refused or the entry could not be read), and the gate runs on
/// `fallback` (its seed, else the built-in defaults) through the pin, until
/// a reload brings an entry it can use. A configuration worker that is down
/// is the same case: the gate then starts on the pin. Without `--pinned` any
/// such failure stops the gate, as before.
pub async fn start_config(
    iii: &IIIClient,
    pinned: &PinState,
    fallback: Option<&WorkerConfig>,
) -> Result<WorkerConfig, String> {
    let cfg = match fetch_stored_config(iii).await {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            tracing::info!("no configuration value found; using built-in default configuration");
            WorkerConfig::default()
        }
        Err(e) if pinned.pinned.pinned => {
            tracing::error!(
                kind = %e.kind(),
                refused = e.is_refused(),
                "the stored configuration entry cannot be used; running on the pinned file over the seed (configuration::get shows the entry)"
            );
            pinned.stored_entry(Some(e.note("at start")));
            fallback.cloned().unwrap_or_default()
        }
        Err(e) => return Err(kind_only(e.message())),
    };
    Ok(pinned.apply(cfg))
}

/// Keeps trying to register and read the entry, and applies it through the
/// pin (a reload) the first time it can be used: a configuration worker that
/// was down, or an entry someone repaired, then comes back without a
/// restart. Started after a start on the pin, and after a reload that could
/// not read the entry (a passing read failure would otherwise leave the last
/// snapshot and its note until the entry next changes). Until then each
/// attempt is logged and noted by kind. Waits 30 s, doubling to 5 min; stops
/// once the entry is applied. One runs at a time: a start while one runs
/// does nothing.
///
/// When the seed did not load (`seed_failed`), or once a stored entry has
/// been applied (at start, by a reload or by a recovery), it registers nothing until it
/// sees an entry stored: registering onto an entry that is gone would seed
/// the seed or the built-in defaults over the running floor. The last
/// snapshot then stays until an entry is stored again.
#[derive(Clone)]
pub struct Recovery {
    iii: IIIClient,
    cell: ConfigCell,
    pinned: Arc<PinState>,
    seed: Option<WorkerConfig>,
    seed_failed: bool,
    /// Whether a stored entry has been applied: from then on a gone entry is
    /// waited for, never seeded.
    stored_once: Arc<AtomicBool>,
    first_wait: Duration,
    running: Arc<AtomicBool>,
    /// Runs in [`Self::attempt`] right after it reads `stored_once`, where a
    /// concurrent reload once could slip in.
    #[cfg(test)]
    after_applied_read: Option<TestHook>,
}

#[cfg(test)]
type TestHook =
    Arc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync>;

impl Recovery {
    pub fn new(
        iii: IIIClient,
        cell: ConfigCell,
        pinned: Arc<PinState>,
        seed: Option<WorkerConfig>,
        seed_failed: bool,
    ) -> Self {
        // Built after the start: no refusal noted means it applied the stored entry.
        let stored_once = Arc::new(AtomicBool::new(
            pinned.report().stored_entry_refused.is_none(),
        ));
        Self {
            iii,
            cell,
            pinned,
            seed,
            seed_failed,
            stored_once,
            first_wait: Duration::from_secs(30),
            running: Arc::default(),
            #[cfg(test)]
            after_applied_read: None,
        }
    }

    /// The same, its first wait `first_wait`.
    #[cfg(test)]
    pub(crate) fn first_wait(mut self, first_wait: Duration) -> Self {
        self.first_wait = first_wait;
        self
    }

    /// Start trying, unless a recovery already runs. Whether this started one.
    pub fn start(&self) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        tokio::spawn(self.clone().run());
        true
    }

    async fn run(self) {
        let mut wait = self.first_wait;
        loop {
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(300));
            if !self.attempt().await {
                continue;
            }
            self.running.store(false, Ordering::Release);
            // A reload that failed while this one was finishing found it
            // running and started none: take it up.
            if self.pinned.report().stored_entry_refused.is_some()
                && self
                    .running
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                continue;
            }
            tracing::info!("approval-gate's configuration entry is applied again");
            return;
        }
    }

    /// One try: whether the entry is now applied.
    ///
    /// Runs under [`RELOAD`] from the read of `stored_once` to the apply: a
    /// reload that applied an entry between that read and the ensure would
    /// leave this try thinking nothing was ever applied, and once the entry
    /// was gone the ensure would install the seed over it. A reload waits for
    /// the try, as it waits for another reload.
    async fn attempt(&self) -> bool {
        let _one_at_a_time = RELOAD.lock().await;
        let applied_before = self.stored_once.load(Ordering::Acquire);
        #[cfg(test)]
        if let Some(hook) = &self.after_applied_read {
            hook().await;
        }
        if self.seed_failed || applied_before {
            let why = if self.seed_failed {
                "the seed did not load"
            } else {
                "the entry it ran on is gone"
            };
            let note = match config_is_stored(&self.iii).await {
                Ok(true) => None,
                Ok(false) => Some(format!("{why} and no entry is stored")),
                Err(e) => Some(format!(
                    "{why} and the entry cannot be read ({})",
                    refusal_kind(&e)
                )),
            };
            if let Some(note) = note {
                tracing::warn!(note = %note, "approval-gate's configuration entry still not applied; running on the pin");
                self.pinned
                    .stored_entry(Some(format!("still not applied ({note})")));
                return false;
            }
        }
        // An entry that was applied and is stored again needs no ensure: fetch
        // and apply, so no seed is installed over it here. (A configuration
        // worker that restarted keeps the value but not its schema; the gate
        // still validates what it reads, and its next start registers the
        // schema again.) With a failed seed an entry can
        // still be moved away between the read above and the ensure; no
        // client-side read closes that race, and the pin bounds what it costs.
        if !applied_before && let Err(e) = ensure_entry(&self.iii, self.seed.as_ref()).await {
            let kind = refusal_kind(&e);
            tracing::warn!(kind = %kind, "approval-gate's configuration entry still cannot be registered; running on the pin");
            self.pinned
                .stored_entry(Some(format!("still not registered ({kind})")));
            return false;
        }
        // Whether it applied is read under the same lock, so a reload that
        // notes a gone entry right after cannot hide that this one applied.
        apply_reload(
            &self.cell,
            fetch_stored_config(&self.iii).await,
            &self.pinned,
        )
        .await;
        let applied = self.pinned.report().stored_entry_refused.is_none();
        if applied {
            self.stored_once.store(true, Ordering::Release);
        }
        applied
    }
}

/// The run on the pin when the entry could not even be registered (its
/// reply unreadable, the worker unreachable): noted by kind, as above.
pub fn start_on_the_pin(
    pinned: &PinState,
    fallback: Option<&WorkerConfig>,
    what: &str,
    error: &str,
) -> WorkerConfig {
    let kind = refusal_kind(error);
    tracing::error!(
        kind = %kind,
        what,
        "approval-gate's configuration entry could not be used; running on the pinned file over the seed"
    );
    pinned.stored_entry(Some(format!("at start: {what} ({kind})")));
    pinned.apply(fallback.cloned().unwrap_or_default())
}

/// An error as the start reports it: its kind, not the stored value it may
/// quote (expanded environment values included).
pub fn kind_only(error: &str) -> String {
    format!(
        "the configuration entry cannot be used ({}); configuration::get shows it",
        refusal_kind(error)
    )
}

/// A read the configuration worker refuses because of what is stored: it
/// fails the same way every time, so it is not retried.
fn refused_by_what_is_stored(code: &str) -> bool {
    matches!(
        code,
        "EXPAND_FAILED" | "SCHEMA_INVALID" | "payload_too_large"
    )
}

/// What kind of refusal an error is, without the value it may quote: the
/// configuration worker's code, else the field the gate's check names.
pub fn refusal_kind(error: &str) -> String {
    if let Some(code) = remote_code(error) {
        return code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
            .take(40)
            .collect();
    }
    if error.contains("timed out") {
        return "timeout".into();
    }
    if error.contains("not found") {
        return "not_found".into();
    }
    let field: String = error
        .split([':', ' '])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        .take(40)
        .collect();
    if field.is_empty() {
        "invalid".into()
    } else {
        field
    }
}

/// Why the stored entry was not applied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EntryError {
    /// The value is there and was refused: it does not parse or validate, or
    /// the configuration worker refuses to read it because of what is stored
    /// (it fails the same way until the entry changes).
    Refused(String),
    /// The entry could not be read: a worker down or slow, an entry moved
    /// away. Trying again can work with nothing changed.
    Unread(String),
}

impl EntryError {
    /// A failed `configuration::get`, by whether what is stored caused it.
    fn of_read(error: String) -> Self {
        match remote_code(&error) {
            Some(code) if refused_by_what_is_stored(code) => Self::Refused(error),
            _ => Self::Unread(error),
        }
    }

    pub(crate) fn message(&self) -> &str {
        match self {
            Self::Refused(e) | Self::Unread(e) => e,
        }
    }

    pub(crate) fn kind(&self) -> String {
        refusal_kind(self.message())
    }

    pub(crate) fn is_refused(&self) -> bool {
        matches!(self, Self::Refused(_))
    }

    /// What `approval::pinned` says, by kind only: `<when>: value refused
    /// (<kind>)` or `<when>: not read (<kind>)`.
    pub(crate) fn note(&self, when: &str) -> String {
        let what = if self.is_refused() {
            "value refused"
        } else {
            "not read"
        };
        format!("{when}: {what} ({})", self.kind())
    }
}

/// The stored value, validated; `None` when the entry holds `null`.
async fn fetch_stored_config(iii: &IIIClient) -> Result<Option<WorkerConfig>, EntryError> {
    let value = get_config_value(iii).await.map_err(EntryError::of_read)?;
    stored_config_off_thread(value)
        .await
        .map_err(EntryError::Refused)
}

/// [`stored_config`] on the blocking pool: the check compiles both floor
/// lists, as the floor cache does, and neither runs on an async worker thread.
async fn stored_config_off_thread(value: Value) -> Result<Option<WorkerConfig>, String> {
    tokio::task::spawn_blocking(move || stored_config(&value))
        .await
        .unwrap_or_else(|e| Err(format!("the check of the value did not finish: {e}")))
}

/// A stored value read as a configuration: `None` for `null`.
fn stored_config(value: &Value) -> Result<Option<WorkerConfig>, String> {
    if value.is_null() {
        return Ok(None);
    }
    WorkerConfig::from_json(value).map(Some)
}

/// What a reload applies, from what [`fetch_stored_config`] gave: only a
/// stored value that validates. A failed read, a value that does not
/// validate and a `null` all keep the previous snapshot: after startup a
/// `null` is an entry that is unavailable, not a request for the built-in
/// default, which would drop `never`, `always_ask`, `ask_each_time` and `policy`.
fn reloaded(fetched: Result<Option<WorkerConfig>, EntryError>) -> Option<WorkerConfig> {
    match fetched {
        Ok(Some(cfg)) => Some(cfg),
        Ok(None) => {
            tracing::error!(
                "config-change: the stored configuration is null; keeping previous config"
            );
            None
        }
        Err(e) => {
            tracing::error!(
                kind = %e.kind(),
                refused = e.is_refused(),
                "config-change: failed to fetch authoritative configuration; keeping previous config"
            );
            None
        }
    }
}

/// Initialize atomically when supported, otherwise use the warned legacy path.
async fn ensure_configuration(iii: &IIIClient, payload: serde_json::Value) -> Result<(), String> {
    initialization::ensure_with(payload, |function, payload| {
        call_configuration_with_retry(iii, function, payload)
    })
    .await
}

#[path = "../../crates/config-client/src/initialization.rs"]
mod initialization;

async fn get_config_value(iii: &IIIClient) -> Result<Value, String> {
    try_get_config_value(iii).await?.ok_or_else(|| {
        format!(
            "configuration `{config_entry}` not found",
            config_entry = config_id()
        )
    })
}

/// Whether a value is stored for this instance's entry (not a missing
/// entry, nor a null one). A failure to read propagates.
pub async fn config_is_stored(iii: &IIIClient) -> Result<bool, String> {
    // Raw: whether something is stored needs neither expansion nor a
    // schema, so a value that would fail either still counts as stored.
    let stored = match call_configuration_with_retry(
        iii,
        "configuration::get",
        json!({ "id": config_id(), "raw": true }),
    )
    .await
    {
        Ok(resp) => resp.get("value").cloned(),
        Err(e) if is_not_found(&e) => None,
        Err(e) => return Err(e),
    };
    Ok(stored.is_some_and(|value| !value.is_null()))
}

/// Returns `Ok(None)` only for a missing entry. A missing service
/// (`function_not_found`) must propagate rather than authorize seeding.
async fn try_get_config_value(iii: &IIIClient) -> Result<Option<Value>, String> {
    match call_configuration_with_retry(iii, "configuration::get", json!({ "id": config_id() }))
        .await
    {
        Ok(resp) => Ok(resp.get("value").cloned()),
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Swap the config snapshot under the write lock.
pub async fn apply_config(cell: &ConfigCell, cfg: WorkerConfig) {
    *cell.write().await = Arc::new(cfg);
}

/// Observe `harness::hook::on-pre-call` with `approval::gate` at worker
/// startup. The observer stays pending while the harness is not running and
/// becomes active once the harness registers its hook function, so start
/// order does not matter.
pub fn observe_hook(iii: &IIIClient) -> ObserverHandle {
    observe_hook_point(
        iii,
        hook_source(
            HOOK_ON_PRE_CALL_FN,
            HOOK_FUNCTIONS,
            HOOK_TIMEOUT_MS,
            HOOK_ON_ERROR,
        ),
        crate::functions::GATE_ID,
    )
}

/// Observe `harness::hook::on-post-call` with
/// `approval::filesystem-access-watch` at worker startup — beside
/// [`observe_hook`], pending in the same way while the harness is absent.
pub fn observe_filesystem_access_watch_hook(iii: &IIIClient) -> ObserverHandle {
    observe_hook_point(
        iii,
        hook_source(
            HOOK_ON_POST_CALL_FN,
            FILESYSTEM_ACCESS_WATCH_FUNCTIONS,
            FILESYSTEM_ACCESS_WATCH_TIMEOUT_MS,
            FILESYSTEM_ACCESS_WATCH_ON_ERROR,
        ),
        crate::functions::FILESYSTEM_ACCESS_WATCH_ID,
    )
}

/// The harness hook function with this observer's args: the called function
/// globs it consults on, the per-call timeout and the failure policy.
fn hook_source(function_id: &str, functions: &[&str], timeout_ms: u64, on_error: &str) -> Source {
    Source::function(function_id).args(json!({
        "functions": functions,
        "timeout_ms": timeout_ms,
        "on_error": on_error,
    }))
}

fn observe_hook_point(iii: &IIIClient, source: Source, target: &'static str) -> ObserverHandle {
    let hook = source.function_id().to_string();
    let handle = iii.observe(source, target);
    let _ = handle.on_state_change(move |state, reason| match state {
        ObserverState::Active => {
            tracing::info!(hook = %hook, function_id = target, "hook observer active")
        }
        ObserverState::Error => tracing::warn!(
            hook = %hook,
            function_id = target,
            reason = ?reason,
            "the harness refused the hook observer"
        ),
        _ => {}
    });
    handle
}

/// The `configuration::on-updated` event, delivered as output to the
/// internal `approval::on-config-change`. The handler re-fetches the
/// authoritative configuration, so only the (advisory) configuration id is
/// read; a struct (not `Value`) keeps the request schema concrete and unknown
/// fields are ignored.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
pub struct OnConfigChangeEvent {
    /// Configuration id that changed (advisory; the handler re-fetches the value).
    #[serde(default)]
    pub id: Option<String>,
}

/// Ack returned by the internal `approval::on-config-change` handler.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct OnConfigChangeResponse {
    pub ok: bool,
}

/// Register the internal config-change handler and observe
/// `configuration::on-updated` with it: this entry's `configuration:updated`
/// events, delivered as output. The handler re-fetches via
/// `configuration::get` and ignores the event, so a direct call can never
/// inject config.
///
/// A reload that cannot read the entry starts `recovery` (one at a time), so
/// a passing read failure does not leave the last snapshot and its note
/// until the entry next changes.
pub fn observe_config_changes(iii: &IIIClient, recovery: Recovery) -> ObserverHandle {
    let engine = iii.clone();
    iii.register_function(
        CONFIG_FN_ID,
        RegisterFunction::new_async(move |_event: OnConfigChangeEvent| {
            let engine = engine.clone();
            let recovery = recovery.clone();
            async move {
                on_config_change(&engine, &recovery).await;
                Ok::<OnConfigChangeResponse, Error>(OnConfigChangeResponse { ok: true })
            }
        })
        .description(CONFIG_FN_DESC)
        .metadata(json!({ "internal": true })),
    );

    iii.observe(
        Source::function(CONFIG_ON_UPDATED_FN)
            .filters(config_update_filters(config_id()))
            .capture([Capture::Output]),
        CONFIG_FN_ID,
    )
}

/// Selects the `configuration:updated` events of one entry.
fn config_update_filters(config_id: &str) -> Value {
    json!({
        "input.id": { "$eq": config_id },
        "input.event_type": { "$eq": "configuration:updated" },
    })
}

/// Reload from the AUTHORITATIVE configuration.
///
/// The delivered event is intentionally ignored:
/// `approval::on-config-change` is a discoverable bus function, so
/// trusting `payload.new_value` would let any caller inject arbitrary
/// config without updating persisted state. Re-fetch the stored value via
/// `configuration::get` instead.
async fn on_config_change(iii: &IIIClient, recovery: &Recovery) {
    reload_from(recovery, fetch_stored_config(iii)).await;
}

/// A reload from what `fetch` gives, fetched and applied under [`RELOAD`];
/// an entry that could not be read starts `recovery` once the lock is let go.
async fn reload_from(
    recovery: &Recovery,
    fetch: impl std::future::Future<Output = Result<Option<WorkerConfig>, EntryError>>,
) {
    let unread = {
        let _one_at_a_time = RELOAD.lock().await;
        let unread = apply_reload(&recovery.cell, fetch.await, &recovery.pinned).await;
        // A stored entry applied by a plain reload counts as applied too: a
        // recovery after it waits for a gone entry, never seeds over it.
        if recovery.pinned.report().stored_entry_refused.is_none() {
            recovery.stored_once.store(true, Ordering::Release);
        }
        unread
    };
    if unread && recovery.start() {
        tracing::warn!(
            "approval-gate's configuration entry could not be read on reload; trying again"
        );
    }
}

/// One fetch-and-apply at a time (the regular reload and a start on the
/// pin's recovery), so an older read never lands after a newer one.
static RELOAD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Swap in what a reload fetched, when [`reloaded`] says it applies.
/// The stored entry goes through `pinned` first: it cannot change the keys
/// or remove from the floor (see [`crate::pinned`]). Whether the entry could
/// not be read (as against a value refused), which wants another try.
async fn apply_reload(
    cell: &ConfigCell,
    fetched: Result<Option<WorkerConfig>, EntryError>,
    pinned: &PinState,
) -> bool {
    let unread = matches!(fetched, Err(EntryError::Unread(_)));
    match &fetched {
        Err(e) => pinned.stored_entry(Some(e.note("on reload"))),
        Ok(Some(_)) => pinned.stored_entry(None),
        Ok(None) => {}
    }
    let Some(cfg) = reloaded(fetched) else {
        return unread;
    };
    crate::deciders::warn_on_prefixes(&cfg.deciders);
    apply_config(cell, pinned.apply(cfg)).await;
    tracing::info!("approval-gate configuration reloaded");
    false
}

async fn call_configuration_with_retry(
    iii: &IIIClient,
    function_id: &str,
    payload: Value,
) -> Result<Value, String> {
    let mut last_err = String::new();
    for attempt in 1..=CONFIG_RETRIES {
        match iii
            .call(
                CallRequest {
                    function_id: function_id.to_string(),
                    payload: payload.clone(),
                    action: None,
                    timeout_ms: None,
                }
                .namespace("default"),
            )
            .await
        {
            Ok(v) => return Ok(v),
            Err(e) => {
                last_err = e.to_string();
                if matches!(&e, iii_sdk::errors::Error::Remote { code, .. } if code == "function_not_found" || code == "NOT_FOUND" || refused_by_what_is_stored(code))
                {
                    return Err(last_err);
                }
                if attempt < CONFIG_RETRIES {
                    // The kind only: a refusal can quote the stored value,
                    // expanded environment values included.
                    tracing::warn!(
                        function_id,
                        attempt,
                        kind = %refusal_kind(&last_err),
                        "configuration RPC failed; retrying"
                    );
                    tokio::time::sleep(Duration::from_millis(
                        CONFIG_RETRY_BACKOFF_MS * u64::from(attempt),
                    ))
                    .await;
                }
            }
        }
    }
    Err(format!(
        "{function_id} failed after {CONFIG_RETRIES} attempts: {last_err}"
    ))
}

/// `true` only when the error carries the configuration worker's standalone
/// `NOT_FOUND` entry code, identified by the outermost `remote error (<code>)` envelope code rather than a substring or token scan of the message, so
/// a compound code such as `RESOURCE_NOT_FOUND`/`STATEMENT_NOT_FOUND` or the
/// engine's lowercase missing-FUNCTION code `function_not_found` still
/// propagates as a failure instead of being read as "nothing stored yet".
const RETRY_WRAPPER: &str = "configuration::get failed after 3 attempts: ";
const _: () = assert!(CONFIG_RETRIES == 3);

/// The code of a remote error, read as [`is_not_found`] reads it: the SDK's
/// `remote error ({code}): …`, under at most this worker's one retry wrapper.
fn remote_code(error: &str) -> Option<&str> {
    let raw = error.trim();
    // This worker's retry wrapper, for whichever configuration function.
    let raw = raw
        .find(" failed after 3 attempts: ")
        .filter(|at| raw[..*at].starts_with("configuration::"))
        .map_or(raw, |at| &raw[at + " failed after 3 attempts: ".len()..]);
    let rest = raw.strip_prefix("remote error (")?;
    rest.find(')').map(|end| &rest[..end])
}

fn is_not_found(error: &str) -> bool {
    // Anchor on the SDK's own rendering instead of scanning the whole string:
    // a remote failure prints as `remote error ({code}): {message}`, and this
    // worker wraps a retried get as
    // `configuration::get failed after CONFIG_RETRIES attempts: {err}`. Peel
    // exactly that one wrapper (never a foreign one or a different attempt
    // count) and then require the NOT_FOUND envelope at the very start, so a
    // NOT_FOUND code buried in an unrelated message, a nested envelope, or a
    // different wrapper stays a real failure and propagates.
    let raw = error.trim();
    let raw = raw.strip_prefix(RETRY_WRAPPER).unwrap_or(raw);
    raw == "NOT_FOUND"
        || raw == "remote error (NOT_FOUND):"
        || raw.starts_with("remote error (NOT_FOUND): ")
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/config-client/tests/support/is_not_found_cases.rs"
    ));

    /// The missing-entry classifier only seeds on the configuration worker's
    /// standalone `NOT_FOUND` envelope; every unrelated failure or compound
    /// code propagates instead of clobbering a stored value with a default.
    #[test]
    fn is_not_found_matches_only_the_envelope_code() {
        assert_missing_entry_contract(super::is_not_found);
    }

    /// Engine-injected caller metadata must not prevent resolving this worker's entry ID.
    #[test]
    fn configuration_identity_accepts_engine_caller_metadata() {
        for payload in [
            serde_json::json!({}),
            serde_json::json!({
                "_caller_worker_id": "00000000-0000-4000-8000-000000000002"
            }),
        ] {
            serde_json::from_value::<super::ConfigurationIdentityRequest>(payload)
                .expect("routed identity requests accept engine metadata");
        }
    }

    use super::*;
    use crate::types::PermissionMode;

    #[test]
    fn hooks_observe_the_harness_hook_functions_with_fixed_args() {
        assert_eq!(
            hook_source(
                HOOK_ON_PRE_CALL_FN,
                HOOK_FUNCTIONS,
                HOOK_TIMEOUT_MS,
                HOOK_ON_ERROR
            ),
            Source::function("harness::hook::on-pre-call").args(serde_json::json!({
                "functions": ["*"],
                "timeout_ms": 5_000,
                "on_error": "fail_closed",
            }))
        );
        assert_eq!(
            hook_source(
                HOOK_ON_POST_CALL_FN,
                FILESYSTEM_ACCESS_WATCH_FUNCTIONS,
                FILESYSTEM_ACCESS_WATCH_TIMEOUT_MS,
                FILESYSTEM_ACCESS_WATCH_ON_ERROR
            ),
            Source::function("harness::hook::on-post-call").args(serde_json::json!({
                "functions": ["shell::*", "coder::*"],
                "timeout_ms": 5_000,
                "on_error": "fail_open",
            }))
        );
    }

    #[test]
    fn config_changes_select_one_entrys_updates() {
        assert_eq!(
            config_update_filters("approval-gate"),
            serde_json::json!({
                "input.id": { "$eq": "approval-gate" },
                "input.event_type": { "$eq": "configuration:updated" },
            })
        );
    }

    /// The hot-reload description names every field the snapshot swap
    /// replaces: each top-level property of the configuration schema.
    #[test]
    fn config_change_description_names_every_config_field() {
        let schema = WorkerConfig::json_schema();
        let fields = schema["properties"]
            .as_object()
            .expect("schema has a properties object");
        assert!(!fields.is_empty());
        for field in fields.keys() {
            assert!(
                CONFIG_FN_DESC.contains(field.as_str()),
                "approval::on-config-change's description does not name `{field}`"
            );
        }
    }

    /// From the stored value to the snapshot: a `null` entry and an invalid
    /// value leave the floor that was loaded; a valid value replaces it.
    #[tokio::test]
    async fn a_null_or_invalid_stored_value_keeps_the_loaded_floor() {
        let floor = WorkerConfig {
            never: vec!["secrets::*".into()],
            ..WorkerConfig::default()
        };
        let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(floor.clone())));
        for stored in [
            Value::Null,
            json!({ "never": ["!bad"] }),
            json!({ "unknown_field": 1 }),
        ] {
            apply_reload(
                &cell,
                stored_config(&stored).map_err(EntryError::Refused),
                &PinState::default(),
            )
            .await;
            assert_eq!(**cell.read().await, floor, "{stored}");
        }
        apply_reload(
            &cell,
            stored_config(&json!({ "never": ["shell::*"] })).map_err(EntryError::Refused),
            &PinState::default(),
        )
        .await;
        assert_eq!(cell.read().await.never, vec!["shell::*".to_string()]);
    }

    #[test]
    fn a_reload_applies_only_a_stored_value_that_validates() {
        let floor = WorkerConfig {
            never: vec!["secrets::*".into()],
            ..WorkerConfig::default()
        };
        assert_eq!(reloaded(Ok(Some(floor.clone()))), Some(floor));
        // A null after startup keeps the previous snapshot, floor included,
        // as a failed read does: no built-in default with empty lists.
        assert_eq!(reloaded(Ok(None)), None);
        assert_eq!(
            reloaded(Err(EntryError::Unread("configuration::get failed".into()))),
            None
        );
    }

    #[tokio::test]
    async fn apply_config_swaps_snapshot() {
        let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(WorkerConfig::default())));
        assert_eq!(cell.read().await.default_mode, PermissionMode::Manual);

        let tuned = WorkerConfig {
            default_mode: PermissionMode::Full,
            ..WorkerConfig::default()
        };
        apply_config(&cell, tuned).await;
        assert_eq!(cell.read().await.default_mode, PermissionMode::Full);
    }

    /// A note says what it is: a value refused, or an entry not read.
    #[test]
    fn a_note_says_whether_the_value_was_refused_or_not_read() {
        let refused = EntryError::of_read(
            "configuration::get failed after 3 attempts: remote error (EXPAND_FAILED): unset X"
                .into(),
        );
        assert_eq!(
            refused.note("on reload"),
            "on reload: value refused (EXPAND_FAILED)"
        );
        let unread = EntryError::of_read(
            "configuration::get failed after 3 attempts: invocation timed out".into(),
        );
        assert_eq!(unread.note("on reload"), "on reload: not read (timeout)");
        assert_eq!(
            EntryError::Refused("never: pattern 0 is empty".into()).note("at start"),
            "at start: value refused (never)"
        );
    }

    /// A gate that started on its pin and then took a repaired entry by a
    /// plain reload treats that entry as applied: moved away before the
    /// running recovery wakes, it is waited for, never seeded over.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_entry_a_reload_applied_is_waited_for_once_gone() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = config_id();
            let moved = "approval-gate-moved-away-after-reload";
            let pin = Arc::new(PinState::default());
            pin.stored_entry(Some("at start: not read (timeout)".into()));
            let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(WorkerConfig::default())));
            let recovery =
                Recovery::new((*stack.iii).clone(), cell.clone(), pin.clone(), None, false)
                    .first_wait(Duration::from_millis(1_500));
            assert!(recovery.start());
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "never": ["secrets::*"] } }),
            )
            .await
            .unwrap();
            reload_from(&recovery, fetch_stored_config(&stack.iii)).await;
            assert_eq!(cell.read().await.never, vec!["secrets::*".to_string()]);
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": id, "to_id": moved }),
            )
            .await
            .unwrap();
            reload_from(&recovery, fetch_stored_config(&stack.iii)).await;
            let watched = pin.clone();
            assert!(
                wait_for(6_000, || watched
                    .report()
                    .stored_entry_refused
                    .is_some_and(|n| n.contains("the entry it ran on is gone")))
                .await,
                "{:?}",
                pin.report().stored_entry_refused
            );
            assert_eq!(cell.read().await.never, vec!["secrets::*".to_string()]);
            let raw = call(
                &stack.iii,
                "configuration::get",
                json!({ "id": id, "raw": true }),
            )
            .await;
            assert!(
                raw.as_ref().map_or(true, |r| r["value"].is_null()),
                "the recovery seeded {raw:?}"
            );
        })
        .await;
    }

    /// A reloaded value is checked (its floor compiled) off the async
    /// thread: on a current-thread runtime its own thread compiles nothing.
    #[tokio::test(flavor = "current_thread")]
    async fn a_reloaded_value_is_checked_off_the_async_thread() {
        use crate::floor::COMPILES_ON_THIS_THREAD;
        let before = COMPILES_ON_THIS_THREAD.with(std::cell::Cell::get);
        let cfg = stored_config_off_thread(json!({ "never": ["secrets::*"] }))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cfg.never, vec!["secrets::*".to_string()]);
        assert!(
            stored_config_off_thread(json!({ "never": [""] }))
                .await
                .is_err()
        );
        assert_eq!(COMPILES_ON_THIS_THREAD.with(std::cell::Cell::get), before);
    }

    /// A reload that reads the entry clears the note, whatever it said; one
    /// that finds nothing stored read no entry, and the note stays.
    #[tokio::test]
    async fn a_reload_that_reads_the_entry_clears_the_note() {
        let pin = PinState::default();
        let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(WorkerConfig::default())));
        for note in [
            "on reload: not read (timeout)",
            "on reload: value refused (EXPAND_FAILED)",
            "still not applied (the entry it ran on is gone and no entry is stored)",
        ] {
            pin.stored_entry(Some(note.into()));
            apply_reload(&cell, Ok(None), &pin).await;
            assert_eq!(pin.report().stored_entry_refused.as_deref(), Some(note));
            apply_reload(&cell, Ok(Some(WorkerConfig::default())), &pin).await;
            assert_eq!(pin.report().stored_entry_refused, None, "{note}");
        }
    }

    /// A reload that applies the entry while a recovery's try runs, after
    /// the try read whether an entry was ever applied, and the entry then
    /// moved away: the try must not install its seed over the gone entry.
    /// The hook runs the reload and the move at exactly that point; the try
    /// holds the reload lock there, so the reload waits for it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reload_during_a_recovery_try_is_never_seeded_over() {
        use crate::testkit::{BootOpts, call, with_stack};

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = config_id();
            let moved = "approval-gate-moved-away-during-recovery";
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "never": ["secrets::*"] } }),
            )
            .await
            .unwrap();
            let pin = Arc::new(PinState::default());
            pin.stored_entry(Some("at start: not read (timeout)".into()));
            let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(WorkerConfig::default())));
            let seed = WorkerConfig {
                grant_reask_limit: 7,
                ..WorkerConfig::default()
            };
            let mut recovery = Recovery::new(
                (*stack.iii).clone(),
                cell.clone(),
                pin.clone(),
                Some(seed),
                false,
            );
            let reloader = recovery.clone();
            let iii = stack.iii.clone();
            let racing: Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>> = Arc::default();
            let slot = racing.clone();
            recovery.after_applied_read = Some(Arc::new(move || {
                let reloader = reloader.clone();
                let iii = iii.clone();
                let slot = slot.clone();
                Box::pin(async move {
                    // The try must hold the lock here, or a reload could run
                    // inside the window this test opens and pass by luck.
                    assert!(
                        RELOAD.try_lock().is_err(),
                        "the try reads stored_once without holding RELOAD"
                    );
                    let mut task = tokio::spawn(async move {
                        reload_from(&reloader, fetch_stored_config(&iii)).await;
                        call(
                            &iii,
                            "configuration::migrate",
                            json!({ "from_id": config_id(), "to_id": moved }),
                        )
                        .await
                        .unwrap();
                    });
                    // Without the lock the reload and the move finish here,
                    // before the try goes on; with it they wait for the try.
                    if tokio::time::timeout(Duration::from_secs(1), &mut task)
                        .await
                        .is_err()
                    {
                        *slot.lock().unwrap() = Some(task);
                    }
                })
            }));
            recovery.attempt().await;
            let pending = racing.lock().unwrap().take();
            if let Some(task) = pending {
                task.await.unwrap();
            }
            let raw = call(
                &stack.iii,
                "configuration::get",
                json!({ "id": id, "raw": true }),
            )
            .await;
            assert!(
                raw.as_ref().map_or(true, |r| r["value"].is_null()),
                "the recovery seeded over the gone entry: {raw:?}"
            );
            assert_eq!(cell.read().await.never, vec!["secrets::*".to_string()]);
        })
        .await;
    }

    /// An entry moved away after the gate applied one is waited for, never
    /// seeded: the running floor stays until an entry is stored again, and
    /// that one is then applied.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reload_that_finds_the_entry_gone_keeps_the_floor_and_seeds_nothing() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = config_id();
            let moved = "approval-gate-moved-away";
            let pin = Arc::new(PinState::default());
            let running = WorkerConfig {
                never: vec!["secrets::*".into()],
                ..WorkerConfig::default()
            };
            let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(running)));
            let recovery =
                Recovery::new((*stack.iii).clone(), cell.clone(), pin.clone(), None, false)
                    .first_wait(Duration::from_millis(50));
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": id, "to_id": moved }),
            )
            .await
            .unwrap();
            reload_from(&recovery, fetch_stored_config(&stack.iii)).await;
            let watched = pin.clone();
            assert!(
                wait_for(3_000, || watched
                    .report()
                    .stored_entry_refused
                    .is_some_and(|n| n.contains("the entry it ran on is gone")))
                .await,
                "{:?}",
                pin.report().stored_entry_refused
            );
            assert_eq!(cell.read().await.never, vec!["secrets::*".to_string()]);
            let raw = call(
                &stack.iii,
                "configuration::get",
                json!({ "id": id, "raw": true }),
            )
            .await;
            assert!(
                raw.as_ref().map_or(true, |r| r["value"].is_null()),
                "the recovery seeded {raw:?}"
            );
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": moved, "to_id": id }),
            )
            .await
            .unwrap();
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "grant_reask_limit": 9 } }),
            )
            .await
            .unwrap();
            let applied = cell.clone();
            assert!(
                wait_for(10_000, || applied
                    .try_read()
                    .is_ok_and(|c| c.grant_reask_limit == 9))
                .await,
                "the entry stored again was not applied"
            );
        })
        .await;
    }

    /// A reload whose read fails once does not leave its note standing: it
    /// starts the recovery, which reads the entry again, applies it and
    /// clears the note. A second failed read while that runs starts no
    /// second recovery.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reload_that_cannot_read_the_entry_tries_again() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};

        with_stack(BootOpts::needs_approval(), |stack| async move {
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": config_id(), "value": { "grant_reask_limit": 9 } }),
            )
            .await
            .unwrap();
            let pin = Arc::new(PinState::default());
            let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(WorkerConfig::default())));
            let recovery =
                Recovery::new((*stack.iii).clone(), cell.clone(), pin.clone(), None, false)
                    .first_wait(Duration::from_millis(300));
            let timed_out = || async {
                Err(EntryError::of_read(
                    "configuration::get failed after 3 attempts: invocation timed out".into(),
                ))
            };
            reload_from(&recovery, timed_out()).await;
            assert_eq!(
                pin.report().stored_entry_refused.as_deref(),
                Some("on reload: not read (timeout)")
            );
            assert!(
                recovery.running.load(Ordering::Acquire),
                "no recovery started"
            );
            reload_from(&recovery, timed_out()).await;
            assert!(!recovery.start(), "a second recovery started");
            let applied = cell.clone();
            assert!(
                wait_for(10_000, || applied
                    .try_read()
                    .is_ok_and(|c| c.grant_reask_limit == 9))
                .await,
                "the entry was not read again"
            );
            assert!(pin.report().stored_entry_refused.is_none());
            let done = recovery.clone();
            assert!(
                wait_for(5_000, || !done.running.load(Ordering::Acquire)).await,
                "the recovery did not stop once applied"
            );
        })
        .await;
    }
}
