//! `approval-gate` binary entry.
//!
//! Boot sequence:
//!   1. Parse CLI. An optional `--config` YAML file is only a SEED for the
//!      first registration; the authoritative config lives in the
//!      `configuration` worker. A seed that cannot be read, parsed or
//!      validated is decided once connected (step 3).
//!   2. Connect to the local iii engine over WebSocket.
//!   3. A `--config` seed that did not load: with an entry already stored
//!      (a restart) it is skipped with a warning; with none stored (a first
//!      boot), or none readable, boot aborts, since registering would seed
//!      the built-in defaults, not the operator's floor or policy. Under
//!      `--pinned`, an entry that cannot be read starts the gate on its pin
//!      over the built-in defaults instead, registering nothing.
//!      Register the config schema (+ seed) with the `configuration` worker
//!      and fetch the authoritative, env-expanded value. Without `--pinned`
//!      `configuration` is a required boot dependency: a failed
//!      register/fetch aborts startup. Under `--pinned` any such failure
//!      starts the gate on its pin, which keeps trying for the entry
//!      (`configuration::start_config`, `recover_in_background`).
//!   4. Register the two event functions (`approval::on-pending-created`,
//!      `approval::on-pending-resolved`) — first, because the function
//!      handlers call them through the emitter.
//!   5. Register the 15 `approval::*` functions (each reads the live config
//!      snapshot per call).
//!   6. Observe the harness hook functions (gate + filesystem-access-watch),
//!      `session::on-deleted` and `harness::on-turn-completed`. An observer
//!      of a sibling that is not running (yet) stays pending and becomes
//!      active when the sibling registers its function; the worker boots and
//!      serves its RPCs either way.
//!   7. Observe `configuration::on-updated` LAST so its handler closes over
//!      the fully-built snapshot cell.
//!   8. Sleep on Ctrl+C, then `shutdown_async` cleanly.

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use iii_sdk::runtime::WorkerMetadata;
use iii_sdk::{InitOptions, register_worker};
use tokio::sync::RwLock;

use approval_gate::configuration::{self, ConfigCell};
use approval_gate::events::{self, Emitter};
use approval_gate::functions::{self, Deps};
use approval_gate::{config, manifest};

#[derive(Parser, Debug)]
#[command(
    name = "approval-gate",
    about = "Policy and decision surface for human-held function calls."
)]
struct Cli {
    /// Optional seed config.yaml used to populate `initial_value` on the
    /// first registration. The AUTHORITATIVE config is always fetched from
    /// the `configuration` worker afterward; this file only seeds it.
    #[arg(long)]
    config: Option<String>,

    /// A file whose `decider_keys`, `never` and `always_ask` the gate pins
    /// at start (it may be the seed): the keys come from it alone and no
    /// stored entry removes from its floor. One that does not load stops
    /// the gate. See the README's "Signed decisions".
    #[arg(long)]
    pinned: Option<String>,

    #[arg(long, env = "III_URL", default_value = "ws://127.0.0.1:49134")]
    url: String,

    #[arg(long)]
    manifest: bool,
}

fn worker_metadata() -> WorkerMetadata {
    WorkerMetadata {
        runtime: "rust".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        name: "approval-gate".to_string(),
        os: std::env::consts::OS.to_string(),
        pid: Some(std::process::id()),
        telemetry: None,
        ..WorkerMetadata::default()
    }
}

/// What `--config` gave the first registration.
enum Seed {
    /// No `--config`.
    None,
    Loaded(config::WorkerConfig),
    /// A seed that could not be read, parsed or validated: whether boot goes
    /// on depends on what is stored.
    Failed {
        path: String,
        error: String,
    },
}

/// Load the `--config` seed. A seed that fails to read, parse or validate
/// is `Seed::Failed`, decided once connected.
fn load_seed(path: &str) -> Seed {
    match config::WorkerConfig::from_file(path) {
        Ok(seed) => {
            tracing::info!(path = %path, "loaded seed config for initial registration");
            Seed::Loaded(seed)
        }
        Err(error) => {
            // The kind only: the error is on the expanded seed and can quote
            // an expanded environment value.
            tracing::warn!(
                path = %path,
                kind = %configuration::refusal_kind(&error),
                "failed to load seed config; booting only if a configuration entry is already stored"
            );
            Seed::Failed {
                path: path.to_string(),
                error,
            }
        }
    }
}

fn main() -> Result<()> {
    // The gate's payloads carry the whole arguments of every held call: keep
    // them out of the SDK's traces. Set before the runtime starts, while this
    // is the only thread, unless the operator chose otherwise.
    if std::env::var_os("III_DISABLE_TRACE_PAYLOADS").is_none() {
        // SAFETY: no other thread exists yet; nothing reads the environment
        // concurrently.
        unsafe { std::env::set_var("III_DISABLE_TRACE_PAYLOADS", "1") };
    }
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run())
}

async fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();

    if cli.manifest {
        let m = manifest::build_manifest();
        println!("{}", serde_json::to_string_pretty(&m).unwrap());
        return Ok(());
    }

    // A `--config` file only SEEDS the first registration (the
    // authoritative value comes from the configuration worker). The seed IS
    // env-expanded (`${VAR}`). A seed that fails to load is decided once
    // connected.
    let seed = match cli.config.as_deref() {
        Some(path) => load_seed(path),
        None => Seed::None,
    };
    // What no stored entry can change. Without what it pins, the gate would
    // run without its keys or floor, so a file that does not load stops it.
    let pinned = Arc::new(approval_gate::pinned::PinState::new(match cli.pinned.as_deref() {
        Some(path) => approval_gate::pinned::Pinned::from_file(path)
            .map_err(anyhow::Error::msg)
            .with_context(|| {
                format!("the pinned file {path} could not be loaded; the gate does not start without what it pins")
            })?,
        None => approval_gate::pinned::Pinned::default(),
    }));
    if pinned.pinned.pinned {
        tracing::info!(
            keys = pinned.pinned.decider_keys.len(),
            never = pinned.pinned.never.len(),
            always_ask = pinned.pinned.always_ask.len(),
            policy = pinned
                .pinned
                .policy
                .as_ref()
                .map(|p| p.function_id.as_str())
                .unwrap_or("none"),
            "pinned the decider keys, the floor's base and the policy"
        );
    }

    let iii = Arc::new(register_worker(
        &cli.url,
        InitOptions {
            metadata: Some(worker_metadata()),
            ..InitOptions::default()
        },
    ));

    // An explicit seed that did not load must not let the first boot seed
    // the built-in defaults: that is a gate without the floor or policy the
    // file was for. A stored entry is authoritative on a restart anyway.
    let mut seed_failed = false;
    let mut seed_unreadable: Option<String> = None;
    let seed = match seed {
        Seed::None => None,
        Seed::Loaded(seed) => Some(seed),
        Seed::Failed { path, error } => {
            let error = configuration::refusal_kind(&error);
            let stored = match configuration::config_is_stored(&iii).await {
                Ok(stored) => stored,
                // Under --pinned an entry that cannot even be read raw does
                // not stop the gate, nor is anything registered (that could
                // seed the built-in defaults): it starts on the pin.
                Err(e) if pinned.pinned.pinned => {
                    seed_unreadable = Some(e);
                    true
                }
                Err(e) => {
                    return Err(anyhow::Error::msg(configuration::kind_only(&e))).with_context(|| {
                        format!("the seed config {path} could not be loaded ({error}), and whether a configuration entry is stored could not be read")
                    });
                }
            };
            if !stored {
                anyhow::bail!(
                    "the seed config {path} could not be loaded ({error}), and no approval-gate configuration entry is stored yet: booting would seed the built-in defaults. Fix the file, or start without --config."
                );
            }
            seed_failed = true;
            tracing::warn!(path = %path, "seed config skipped; the stored configuration entry stays");
            None
        }
    };

    // Register the schema (+ optional seed) and fetch the authoritative,
    // env-expanded config. `configuration` is a required boot dependency.
    // Under --pinned an entry that cannot be registered (a reply too deep to
    // read, a worker that is down) does not stop the gate: it runs on the pin.
    configuration::register_identity(&iii);
    let registered = match &seed_unreadable {
        Some(e) => Err(("not read", e.clone())),
        None => configuration::ensure_entry(&iii, seed.as_ref())
            .await
            .map_err(|e| ("not registered", e)),
    };
    let cfg = match registered {
        Err((what, e)) if pinned.pinned.pinned => {
            configuration::start_on_the_pin(&pinned, seed.as_ref(), what, &e)
        }
        Err((_, e)) => {
            return Err(anyhow::Error::msg(configuration::kind_only(&e)))
                .context("registering approval-gate configuration schema");
        }
        Ok(()) => configuration::start_config(&iii, &pinned, seed.as_ref())
            .await
            .map_err(anyhow::Error::msg)
            .context("loading approval-gate configuration")?,
    };
    approval_gate::deciders::warn_on_prefixes(&cfg.deciders);
    // A stored entry wins over a seed; on a restart a seed that asks for a
    // different floor or policy is not applied, and an operator should know.
    // Not under --pinned, where the seed's floor and policy are pinned and the
    // comparison would only see the pin.
    if let Some(seed) = &seed
        && !pinned.pinned.pinned
        && (seed.never != cfg.never
            || seed.always_ask != cfg.always_ask
            || seed.policy != cfg.policy)
    {
        tracing::warn!(
            "the stored configuration entry is authoritative: the seed's never, always_ask or policy differ from it and were not applied; change them with configuration::set, or, under --pinned, with a new file and a restart (a stored entry only adds to the pinned floor)"
        );
    }

    // Event functions first: the handlers call them through the emitter.
    events::register_functions(&iii);
    let sink = Arc::new(Emitter::new(iii.clone()));

    // The hot-swappable snapshot shared with every handler.
    let cell: ConfigCell = Arc::new(RwLock::new(Arc::new(cfg.clone())));
    let deps = Arc::new(Deps {
        iii: iii.clone(),
        sink,
        config: cell.clone(),
        receipts: Default::default(),
        held: Default::default(),
        purge_observers: Default::default(),
        challenges: Default::default(),
        pinned: pinned.clone(),
        floor: Default::default(),
    });

    functions::register_all(&iii, &deps);

    // Observers live as long as the worker's connection; dropping a handle
    // does not dispose it.
    configuration::observe_hook(&iii);
    configuration::observe_filesystem_access_watch_hook(&iii);
    functions::observe_purges(&iii, &deps);

    // Started on the pin: keep trying to bring the stored entry back.
    if pinned.report().stored_entry_refused.is_some() {
        configuration::recover_in_background(
            (*iii).clone(),
            cell.clone(),
            pinned.clone(),
            seed.clone(),
            seed_failed,
        );
    }

    // LAST: observe configuration changes so the handler closes over the
    // snapshot cell.
    configuration::observe_config_changes(&iii, cell, pinned);

    tracing::info!("approval-gate ready: 17 approval::* functions + 2 event functions");

    tokio::signal::ctrl_c().await?;
    tracing::info!("approval-gate shutting down");
    iii.shutdown_async().await;
    Ok(())
}
