//! The configuration a start runs on: the `--config` seed, what is stored,
//! and the pin decide it ([`start`]). The binary calls this once connected;
//! the tests call it on the test stack.
//!
//! A seed that did not load must not let a start seed the built-in defaults:
//! that is a gate without the floor or policy the file was for. So:
//!
//! - an entry already stored (a restart): the seed is skipped with a warning
//!   and the stored entry is authoritative;
//! - nothing stored (a first boot): without `--pinned` the start fails; under
//!   `--pinned` the gate starts on its pin over the built-in defaults and
//!   registers nothing, which would seed those defaults;
//! - whether anything is stored cannot be read: without `--pinned` the start
//!   fails; under `--pinned` the same as nothing stored.
//!
//! In both pinned cases [`Started::seed_failed`] tells the recovery to wait
//! until an entry is seen stored before it registers anything.

use iii_sdk::IIIClient;

use crate::config::WorkerConfig;
use crate::configuration;
use crate::pinned::PinState;

/// What `--config` gave the start.
#[derive(Debug, Clone)]
pub enum Seed {
    /// No `--config`.
    None,
    Loaded(WorkerConfig),
    /// A seed that could not be read, parsed or validated: whether the start
    /// goes on depends on what is stored and on the pin.
    Failed {
        path: String,
        error: String,
    },
}

impl Seed {
    /// Load the `--config` seed. One that fails to read, parse or validate is
    /// [`Seed::Failed`], decided once connected.
    pub fn load(path: &str) -> Self {
        match WorkerConfig::from_file(path) {
            Ok(seed) => {
                tracing::info!(path = %path, "loaded seed config for initial registration");
                Self::Loaded(seed)
            }
            Err(error) => {
                // The kind only: the error is on the expanded seed and can
                // quote an expanded environment value.
                tracing::warn!(
                    path = %path,
                    kind = %configuration::refusal_kind(&error),
                    "failed to load seed config; booting only if a configuration entry is already stored, or on the pin"
                );
                Self::Failed {
                    path: path.to_string(),
                    error,
                }
            }
        }
    }
}

/// What a start runs on.
#[derive(Debug, Clone)]
pub struct Started {
    /// The configuration, through the pin.
    pub cfg: WorkerConfig,
    /// The seed that loaded, which the recovery registers with.
    pub seed: Option<WorkerConfig>,
    /// The seed did not load: the recovery registers nothing until an entry
    /// is seen stored.
    pub seed_failed: bool,
}

/// Register the identity function, then decide from the seed, what is
/// stored and the pin what the gate starts on (see the module docs). An error
/// names kinds only, never a stored value. Under `--pinned`, a start that
/// noted `approval::pinned`'s `stored_entry_refused` wants a
/// [`configuration::Recovery`] started with `seed_failed`.
pub async fn start(iii: &IIIClient, pinned: &PinState, seed: Seed) -> Result<Started, String> {
    start_probing(iii, pinned, seed, configuration::config_is_stored(iii)).await
}

/// [`start`], whether an entry is stored read from `stored` (awaited only for
/// a seed that did not load).
pub(crate) async fn start_probing(
    iii: &IIIClient,
    pinned: &PinState,
    seed: Seed,
    stored: impl std::future::Future<Output = Result<bool, String>>,
) -> Result<Started, String> {
    // It stores nothing, so every start registers it, one on the pin too.
    configuration::register_identity(iii);
    let on_pin = pinned.pinned.pinned;
    let mut seed_failed = false;
    let seed = match seed {
        Seed::None => None,
        Seed::Loaded(seed) => Some(seed),
        Seed::Failed { path, error } => {
            let error = configuration::refusal_kind(&error);
            match stored.await {
                Ok(true) => {
                    tracing::warn!(path = %path, "seed config skipped; the stored configuration entry stays");
                    seed_failed = true;
                    None
                }
                // Nothing stored, or not known: registering could seed the
                // built-in defaults. Under --pinned the gate starts on its pin
                // and registers nothing.
                Ok(false) if on_pin => {
                    let cfg = configuration::start_on_the_pin(
                        pinned,
                        None,
                        "the seed did not load and nothing is stored",
                        &error,
                    );
                    return Ok(Started {
                        cfg,
                        seed: None,
                        seed_failed: true,
                    });
                }
                Err(e) if on_pin => {
                    let cfg = configuration::start_on_the_pin(pinned, None, "not read", &e);
                    return Ok(Started {
                        cfg,
                        seed: None,
                        seed_failed: true,
                    });
                }
                Ok(false) => {
                    return Err(format!(
                        "the seed config {path} could not be loaded ({error}), and no approval-gate configuration entry is stored yet: booting would seed the built-in defaults. Fix the file, or start without --config."
                    ));
                }
                Err(e) => {
                    return Err(format!(
                        "the seed config {path} could not be loaded ({error}), and whether a configuration entry is stored could not be read: {}",
                        configuration::kind_only(&e)
                    ));
                }
            }
        }
    };
    // Under --pinned an entry that cannot be registered (a reply too deep to
    // read, a worker that is down) does not stop the gate: it runs on the pin.
    match configuration::ensure_entry(iii, seed.as_ref()).await {
        Err(e) if on_pin => Ok(Started {
            cfg: configuration::start_on_the_pin(pinned, seed.as_ref(), "not registered", &e),
            seed,
            seed_failed,
        }),
        Err(e) => Err(format!(
            "registering approval-gate configuration schema: {}",
            configuration::kind_only(&e)
        )),
        Ok(()) => {
            let cfg = configuration::start_config(iii, pinned, seed.as_ref())
                .await
                .map_err(|e| format!("loading approval-gate configuration: {e}"))?;
            Ok(Started {
                cfg,
                seed,
                seed_failed,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pinned::Pinned;
    use crate::testkit::{BootOpts, call, named, with_stack};
    use serde_json::json;

    /// A start as a restarted gate makes it: on a connection of its own, so
    /// the identity function is registered afresh. Its client is shut down
    /// after.
    async fn restart(
        url: &str,
        name: &str,
        pinned: &PinState,
        stored: Option<Result<bool, String>>,
    ) -> Result<Started, String> {
        let iii = iii_sdk::register_worker(url, named(name));
        let started = match stored {
            None => start(&iii, pinned, failed()).await,
            Some(stored) => start_probing(&iii, pinned, failed(), async { stored }).await,
        };
        iii.shutdown_async().await;
        started
    }

    fn pinned() -> Pinned {
        Pinned::from_yaml("never:\n  - \"secrets::*\"\n").unwrap()
    }

    fn failed() -> Seed {
        Seed::Failed {
            path: "/etc/approval-gate/seed.yaml".into(),
            error: "yaml parse: did not find expected key".into(),
        }
    }

    async fn raw_value(iii: &IIIClient) -> serde_json::Value {
        call(
            iii,
            "configuration::get",
            json!({ "id": configuration::config_id(), "raw": true }),
        )
        .await
        .map_or(serde_json::Value::Null, |r| r["value"].clone())
    }

    /// A broken seed with an entry stored: the seed is skipped and the entry
    /// is used, pinned or not. With nothing stored: without a pin the start
    /// fails; under a pin it starts on the pin over the built-in defaults,
    /// notes why, and stores nothing (no defaults seeded).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_broken_seed_starts_on_what_is_stored_or_on_the_pin() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = configuration::config_id();
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "grant_reask_limit": 9 } }),
            )
            .await
            .unwrap();
            let unpinned = PinState::default();
            let started = restart(&stack.url, "restart-1", &unpinned, None)
                .await
                .unwrap();
            assert_eq!(started.cfg.grant_reask_limit, 9);
            assert!(started.seed_failed && started.seed.is_none());
            assert!(unpinned.report().stored_entry_refused.is_none());

            // Nothing stored under the gate's id.
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": id, "to_id": "approval-gate-moved-away" }),
            )
            .await
            .unwrap();
            let err = restart(&stack.url, "restart-2", &PinState::default(), None)
                .await
                .unwrap_err();
            assert!(
                err.contains("booting would seed the built-in defaults"),
                "{err}"
            );
            assert!(!err.contains("did not find"), "{err}");

            let pin = PinState::new(pinned());
            let started = restart(&stack.url, "restart-3", &pin, None)
                .await
                .expect("a pinned start with a broken seed and nothing stored");
            assert!(started.seed_failed && started.seed.is_none());
            assert_eq!(started.cfg.never, vec!["secrets::*".to_string()]);
            assert_eq!(
                started.cfg.grant_reask_limit,
                WorkerConfig::default().grant_reask_limit
            );
            assert_eq!(
                pin.report().stored_entry_refused.as_deref(),
                Some("at start: the seed did not load and nothing is stored (yaml)")
            );
            assert!(
                raw_value(&stack.iii).await.is_null(),
                "the start stored {}",
                raw_value(&stack.iii).await
            );
        })
        .await;
    }

    /// A broken seed and an entry whose raw read fails: without a pin the
    /// start fails, naming kinds only; under a pin it starts on the pin and
    /// registers nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_broken_seed_and_an_unreadable_entry_start_on_the_pin() {
        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = configuration::config_id();
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": id, "to_id": "approval-gate-moved-away" }),
            )
            .await
            .unwrap();
            let unreadable = || {
                Some(Err(
                    "configuration::get failed after 3 attempts: invocation timed out".to_string(),
                ))
            };
            let err = restart(&stack.url, "restart-4", &PinState::default(), unreadable())
                .await
                .unwrap_err();
            assert!(err.contains("could not be read"), "{err}");
            assert!(err.contains("(timeout)"), "{err}");

            let pin = PinState::new(pinned());
            let started = restart(&stack.url, "restart-5", &pin, unreadable())
                .await
                .expect("a pinned start with a broken seed and an unreadable entry");
            assert!(started.seed_failed);
            assert_eq!(started.cfg.never, vec!["secrets::*".to_string()]);
            assert_eq!(
                pin.report().stored_entry_refused.as_deref(),
                Some("at start: not read (timeout)")
            );
            assert!(
                raw_value(&stack.iii).await.is_null(),
                "the start registered a value"
            );
        })
        .await;
    }
}
