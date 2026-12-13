//! The floor (`never`, `always_ask`) compiled once per configuration
//! snapshot, not once per call.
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
//! How long the lists may be is capped at validation
//! ([`MAX_FLOOR_ENTRIES`]), so even a compile after a reload stays bounded.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::config::WorkerConfig;
use crate::permissions::PatternList;

/// The most entries `never` or `always_ask` may hold. A configuration with
/// more fails validation: a stored entry with more is refused (a reload
/// keeps the last good snapshot, a start under `--pinned` runs on the pin).
/// The deployment's own seed holds a few hundred in each. Under `--pinned` a
/// list is the pinned one joined with the stored additions, so at most twice
/// this; a release build compiles both lists full (16384 globs) in about
/// 1.2 s, once per snapshot.
pub const MAX_FLOOR_ENTRIES: usize = 4096;

/// A snapshot's `never` and `always_ask`, compiled; a list that does not
/// compile carries why (by place, never content), and the floor then denies.
#[derive(Debug)]
pub struct CompiledFloor {
    pub never: Result<PatternList, String>,
    pub always_ask: Result<PatternList, String>,
}

impl CompiledFloor {
    /// Compile both lists of `cfg`. The handlers go through [`FloorCache`].
    pub fn compile(cfg: &WorkerConfig) -> Self {
        Self {
            never: cfg.never_patterns(),
            always_ask: cfg.always_ask_patterns(),
        }
    }
}

/// The compiled floor of the last snapshot a handler asked about.
#[derive(Debug, Default)]
pub struct FloorCache {
    last: Mutex<Option<(Weak<WorkerConfig>, Arc<CompiledFloor>)>>,
    compiles: AtomicUsize,
}

impl FloorCache {
    /// The compiled floor of `cfg`: compiled the first time this snapshot is
    /// seen, reused after.
    pub fn get(&self, cfg: &Arc<WorkerConfig>) -> Arc<CompiledFloor> {
        let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((seen, floor)) = last.as_ref()
            && std::ptr::eq(seen.as_ptr(), Arc::as_ptr(cfg))
        {
            return floor.clone();
        }
        let floor = Arc::new(CompiledFloor::compile(cfg));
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

    #[test]
    fn a_snapshot_is_compiled_once_and_a_new_one_again() {
        let cache = FloorCache::default();
        let first = with_never(&["secrets::*"]);
        for _ in 0..1_000 {
            let floor = cache.get(&first);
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
        let floor = cache.get(&second);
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
        let _ = cache.get(&second);
        assert_eq!(cache.compiles(), 2);
    }

    /// A snapshot dropped and a new one allocated where it was is never
    /// served the old floor: the cache's weak pointer keeps the old
    /// allocation, so the new one cannot land on its address.
    #[test]
    fn a_new_snapshot_never_gets_a_dropped_ones_floor() {
        let cache = FloorCache::default();
        for round in 0..100 {
            let glob = format!("ns{round}::*");
            let cfg = with_never(&[glob.as_str()]);
            let floor = cache.get(&cfg);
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
