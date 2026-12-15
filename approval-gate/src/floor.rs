//! The floor (`never`, `always_ask`, `ask_each_time`) compiled once per
//! configuration snapshot, not once per call.
//!
//! Every agent call walks the floor inside the pre-call hook's 5 s budget.
//! Compiling a few thousand globs on each call would eat that budget, and a
//! hook that runs out denies the call. A snapshot is an `Arc<WorkerConfig>`
//! that nothing mutates once it is in the cell, so the compiled lists are
//! kept beside a weak pointer to it and reused while the handler holds that
//! same snapshot. The weak pointer keeps the allocation (not the value)
//! alive, so its address cannot be reused by a later snapshot while the
//! cache still points at it.
//!
//! How long the lists and their entries may be is capped at validation
//! ([`MAX_FLOOR_ENTRIES`], [`MAX_FLOOR_ENTRY_CHARS`]), so even a compile after
//! a reload stays bounded. The compile runs on tokio's blocking pool, never on
//! an async worker thread, and the cache's lock is tokio's: a handler waiting
//! for a compile another started yields its thread instead of blocking it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

use crate::config::WorkerConfig;
use crate::permissions::PatternList;

/// The most entries a floor list may hold. A configuration with
/// more fails validation: a stored entry with more is refused (a reload
/// keeps the last good snapshot, a start under `--pinned` runs on the pin).
/// The deployment's own seed holds a few hundred in each. Under `--pinned` a
/// list is the pinned one joined with the stored additions, so at most twice
/// this per list. The three lists together can hold 24576 patterns,
/// compiled once per snapshot.
pub const MAX_FLOOR_ENTRIES: usize = 4096;

/// The most characters one floor entry may hold. A longer
/// one fails validation: a glob compiles to a regular expression, and an
/// unbounded one would make a compile unbounded.
pub const MAX_FLOOR_ENTRY_CHARS: usize = 512;

/// Whether `list`, the floor list `name`, is within the caps: at most
/// [`MAX_FLOOR_ENTRIES`] entries of at most [`MAX_FLOOR_ENTRY_CHARS`]
/// characters each. Checked before anything compiles or compares the
/// entries; a refusal names the place, never the content.
pub fn check_list(name: &str, list: &[String]) -> Result<(), String> {
    if list.len() > MAX_FLOOR_ENTRIES {
        return Err(format!(
            "{name}: {} entries, more than the {MAX_FLOOR_ENTRIES} a floor list may hold",
            list.len()
        ));
    }
    if let Some(index) = list
        .iter()
        .position(|entry| entry.chars().count() > MAX_FLOOR_ENTRY_CHARS)
    {
        return Err(format!(
            "{name}: pattern {index} is longer than the {MAX_FLOOR_ENTRY_CHARS} characters a floor entry may hold"
        ));
    }
    Ok(())
}

/// A snapshot's floor lists, compiled; a list that does not
/// compile carries why (by place, never content), and the floor then denies.
#[derive(Debug)]
pub struct CompiledFloor {
    pub never: Result<PatternList, String>,
    pub always_ask: Result<PatternList, String>,
    pub ask_each_time: Result<PatternList, String>,
}

impl CompiledFloor {
    /// Compile the three lists of `cfg`. The handlers go through [`FloorCache`].
    pub fn compile(cfg: &WorkerConfig) -> Self {
        Self {
            never: cfg.never_patterns(),
            always_ask: cfg.always_ask_patterns(),
            ask_each_time: cfg.ask_each_time_patterns(),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many floor lists were compiled on this thread (by
    /// [`WorkerConfig::never_patterns`] and its twin): a test on a
    /// current-thread runtime sees none when the compile ran elsewhere.
    pub(crate) static COMPILES_ON_THIS_THREAD: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// The compiled floor of the last snapshot a handler asked about.
#[derive(Debug, Default)]
pub struct FloorCache {
    /// Tokio's lock, held across the compile so a snapshot is compiled once
    /// however many handlers ask at once; the others wait without blocking
    /// their thread.
    last: tokio::sync::Mutex<Option<(Weak<WorkerConfig>, Arc<CompiledFloor>)>>,
    compiles: AtomicUsize,
}

impl FloorCache {
    /// The compiled floor of `cfg`: compiled the first time this snapshot is
    /// seen (on the blocking pool), reused after.
    pub async fn get(&self, cfg: &Arc<WorkerConfig>) -> Arc<CompiledFloor> {
        let mut last = self.last.lock().await;
        if let Some((seen, floor)) = last.as_ref()
            && std::ptr::eq(seen.as_ptr(), Arc::as_ptr(cfg))
        {
            return floor.clone();
        }
        let snapshot = cfg.clone();
        let floor = match tokio::task::spawn_blocking(move || CompiledFloor::compile(&snapshot))
            .await
        {
            Ok(floor) => Arc::new(floor),
            // A compile that panicked: the floor denies, as for a list that
            // does not compile, and the next call tries again.
            Err(e) => {
                tracing::error!(error = %e, "the floor's compile did not finish; the floor denies");
                let failed = || Err("the floor's compile did not finish".to_string());
                return Arc::new(CompiledFloor {
                    never: failed(),
                    always_ask: failed(),
                    ask_each_time: failed(),
                });
            }
        };
        self.compiles.fetch_add(1, Ordering::Relaxed);
        *last = Some((Arc::downgrade(cfg), floor.clone()));
        floor
    }

    /// How many times this cache compiled a floor.
    pub fn compiles(&self) -> usize {
        self.compiles.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_never(never: &[&str]) -> Arc<WorkerConfig> {
        Arc::new(WorkerConfig {
            never: never.iter().map(|g| (*g).to_string()).collect(),
            ..WorkerConfig::default()
        })
    }

    #[tokio::test]
    async fn a_snapshot_is_compiled_once_and_a_new_one_again() {
        let cache = FloorCache::default();
        let first = with_never(&["secrets::*"]);
        for _ in 0..1_000 {
            let floor = cache.get(&first).await;
            assert!(
                floor
                    .never
                    .as_ref()
                    .unwrap()
                    .matching(None, None, "secrets::get")
                    .is_some()
            );
        }
        assert_eq!(cache.compiles(), 1);
        // A reload swaps in another snapshot, equal or not: compiled again.
        let second = with_never(&["shell::*"]);
        let floor = cache.get(&second).await;
        assert!(
            floor
                .never
                .as_ref()
                .unwrap()
                .matching(None, None, "shell::exec")
                .is_some()
        );
        assert!(
            floor
                .never
                .as_ref()
                .unwrap()
                .matching(None, None, "secrets::get")
                .is_none()
        );
        assert_eq!(cache.compiles(), 2);
        let _ = cache.get(&second).await;
        assert_eq!(cache.compiles(), 2);
    }

    /// A snapshot dropped and a new one allocated where it was is never
    /// served the old floor: the cache's weak pointer keeps the old
    /// allocation, so the new one cannot land on its address.
    #[tokio::test]
    async fn a_new_snapshot_never_gets_a_dropped_ones_floor() {
        let cache = FloorCache::default();
        for round in 0..100 {
            let glob = format!("ns{round}::*");
            let cfg = with_never(&[glob.as_str()]);
            let floor = cache.get(&cfg).await;
            let id = format!("ns{round}::x");
            assert!(
                floor
                    .never
                    .as_ref()
                    .unwrap()
                    .matching(None, None, &id)
                    .is_some(),
                "{round}"
            );
            drop(cfg);
        }
        assert_eq!(cache.compiles(), 100);
    }

    /// The compile runs on the blocking pool: on a current-thread runtime the
    /// runtime's own thread compiles nothing. Many handlers asking about one
    /// snapshot at once compile it once.
    #[tokio::test(flavor = "current_thread")]
    async fn the_compile_runs_off_the_async_thread_and_once_per_snapshot() {
        let cache = Arc::new(FloorCache::default());
        let cfg = with_never(&["secrets::*", "shell::*"]);
        let before = COMPILES_ON_THIS_THREAD.with(std::cell::Cell::get);
        let asking: Vec<_> = (0..16)
            .map(|_| {
                let (cache, cfg) = (cache.clone(), cfg.clone());
                tokio::spawn(async move { cache.get(&cfg).await })
            })
            .collect();
        for asked in asking {
            let floor = asked.await.unwrap();
            assert!(
                floor
                    .never
                    .as_ref()
                    .unwrap()
                    .matching(None, None, "shell::exec")
                    .is_some()
            );
        }
        assert_eq!(cache.compiles(), 1);
        assert_eq!(
            COMPILES_ON_THIS_THREAD.with(std::cell::Cell::get),
            before,
            "compiled on the runtime's own thread"
        );
    }

    /// An entry past its length is refused before anything compiles, by
    /// place and never by content; at the length it loads.
    #[test]
    fn a_floor_entry_past_its_length_is_refused() {
        let at = format!("{}::x", "a".repeat(MAX_FLOOR_ENTRY_CHARS - 3));
        let past = format!("{}::x", "a".repeat(MAX_FLOOR_ENTRY_CHARS - 2));
        assert!(check_list("never", std::slice::from_ref(&at)).is_ok());
        let err = check_list("always_ask", &["ok::*".to_string(), past.clone()]).unwrap_err();
        assert_eq!(
            err,
            "always_ask: pattern 1 is longer than the 512 characters a floor entry may hold"
        );
        // Characters, not bytes: 512 two-byte characters are within it.
        assert!(check_list("never", &["é".repeat(MAX_FLOOR_ENTRY_CHARS)]).is_ok());
        assert!(check_list("never", &["é".repeat(MAX_FLOOR_ENTRY_CHARS + 1)]).is_err());
        for field in ["never", "always_ask", "ask_each_time"] {
            assert!(WorkerConfig::from_json(&serde_json::json!({ field: [at.clone()] })).is_ok());
            let err =
                WorkerConfig::from_json(&serde_json::json!({ field: [past.clone()] })).unwrap_err();
            assert!(
                err.starts_with(&format!("{field}: pattern 0 is longer")),
                "{err}"
            );
            assert!(!err.contains("aaaa"), "{err}");
        }
        let pinned = crate::pinned::Pinned::from_yaml(&format!("never:\n  - \"{past}\"\n"));
        assert!(
            pinned
                .unwrap_err()
                .starts_with("never: pattern 0 is longer"),
            "a pinned list is held to it too"
        );
        let schema = WorkerConfig::json_schema();
        for field in ["never", "always_ask", "ask_each_time"] {
            assert_eq!(
                schema["properties"][field]["items"]["maxLength"],
                serde_json::json!(MAX_FLOOR_ENTRY_CHARS),
                "{field}"
            );
        }
    }

    /// Through the handlers on a running gate: probes against one snapshot
    /// compile its floor once, and a reload's new snapshot once more.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_handlers_compile_each_snapshot_once() {
        use crate::testkit::{BootOpts, with_stack};
        use crate::types::{EvaluateRequest, EvaluateVerdict};

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let probe = || EvaluateRequest {
                session_id: "s_1".into(),
                function_id: "secrets::get".into(),
                namespace: None,
                implicit_namespace: None,
                arguments: None,
            };
            let before = stack.deps.floor.compiles();
            for _ in 0..5 {
                crate::functions::evaluate::handle(&stack.deps, probe())
                    .await
                    .unwrap();
            }
            assert_eq!(stack.deps.floor.compiles(), before + 1);
            let mut cfg = (*stack.config.read().await.clone()).clone();
            cfg.never = vec!["secrets::*".into()];
            crate::configuration::apply_config(&stack.config, cfg).await;
            for _ in 0..5 {
                let answer = crate::functions::evaluate::handle(&stack.deps, probe())
                    .await
                    .unwrap();
                assert_eq!(answer.verdict, EvaluateVerdict::Deny);
            }
            assert_eq!(stack.deps.floor.compiles(), before + 2);
        })
        .await;
    }
}
