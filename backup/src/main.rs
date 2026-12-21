use anyhow::{Result, anyhow, ensure};
use backup::{
    Host, Settings, Status, keys, now,
    restic::{Mode, Repository},
    save, snapshot,
};
use iii_sdk::{
    CallRequest, IIIClient, InitOptions, RegisterFunction, errors::Error, runtime::WorkerMetadata,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    env, fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::Mutex;

// Not `deny_unknown_fields`: the engine adds `_caller_worker_id` to every call.
#[derive(Serialize, Deserialize, JsonSchema)]
struct Empty {}

#[derive(Clone, Copy)]
enum Job {
    Backup(Mode),
    Rehearse,
}

struct Service {
    iii: Arc<IIIClient>,
    host: Host,
    id: String,
    gate: Mutex<()>,
    /// For `backup::status`, which must not touch the gate: a run that starts at
    /// that moment would find it taken.
    running: AtomicBool,
}

impl Service {
    async fn register(&self) -> Result<()> {
        // Written to a file that projects commit, so nothing here may change from
        // run to run. `backup::status` has the times.
        let value = json!({"id":self.id,"name":"Backups","description":"Encrypted backups of this project, each checked by restoring it.",
            "schema":schemars::schema_for!(Settings),"initial_value":Settings::default(),
            "metadata":{"ui_form":"backup"}});
        iii_config_client::initialization::ensure_with(value, |id, payload| async move {
            self.iii
                .call(
                    CallRequest {
                        function_id: id.into(),
                        payload,
                        action: None,
                        timeout_ms: Some(10000),
                    }
                    .namespace("default"),
                )
                .await
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|_| anyhow!("cannot register settings"))
    }

    async fn settings(&self) -> Result<Settings> {
        let value = iii_config_client::fetch(&self.iii, &self.id)
            .await
            .map_err(|_| anyhow!("cannot read settings"))?
            .ok_or_else(|| anyhow!("missing settings"))?;
        Ok(serde_json::from_value(value)?)
    }

    async fn execute(&self, job: Job) -> Result<Status> {
        let _guard = self.gate.try_lock().map_err(|_| anyhow!("backup busy"))?;
        self.running.store(true, Ordering::Relaxed);
        let result = self.attempt(job).await;
        self.running.store(false, Ordering::Relaxed);
        result
    }

    async fn attempt(&self, job: Job) -> Result<Status> {
        let mut status = self.host.status()?;
        status.running = true;
        status.last_attempt = now();
        status.rehearsal = matches!(job, Job::Rehearse);
        let path = self.host.home.join("status.json");
        save(&path, &status)?;
        let result = self.run(job, status.clone()).await;
        let mut next = match &result {
            Ok(done) => done.clone(),
            Err(_) => {
                let mut failed = self.host.status().unwrap_or(status);
                failed.fail();
                failed
            }
        };
        next.running = false;
        save(&path, &next)?;
        result
    }

    async fn run(&self, job: Job, status: Status) -> Result<Status> {
        let settings = self.settings().await?;
        let location = self.host.repository(&settings)?;
        let auth = keys::load(&self.iii, &self.host, &location).await?;
        let host = self.host.clone();
        tokio::task::spawn_blocking(move || {
            let repo = Repository {
                host: &host,
                location,
                auth: &auth,
            };
            match job {
                Job::Backup(mode) => repo.run(&settings, mode, status),
                Job::Rehearse => repo.recheck(status),
            }
        })
        .await?
    }

    async fn schedule(&self) -> Result<()> {
        let settings = self.settings().await?;
        settings.validate()?;
        let local = chrono::Local::now();
        if settings.daily_at == local.format("%H:%M").to_string() {
            let mark = self.host.home.join("scheduled");
            let key = local.format("%Y-%m-%d").to_string();
            if fs::read_to_string(&mark).ok().as_deref() != Some(&key) {
                self.execute(Job::Backup(Mode::Online)).await?;
                fs::write(mark, key)?;
            }
        }
        Ok(())
    }
}

/// A killed run may have left copies that are not encrypted, and it could not
/// record that it failed.
fn recover(host: &Host) -> Result<()> {
    let mut status = host.status()?;
    if status.running {
        status.fail();
        save(&host.home.join("status.json"), &status)?;
    }
    snapshot::sweep(host)?;
    snapshot::discard(host)
}

fn functions(service: Arc<Service>) {
    let client = service.iii.clone();
    for (name, title, description, job) in [
        (
            "backup::run",
            "Back up and verify this instance",
            "Back up this instance and verify an isolated restore.",
            Job::Backup(Mode::Online),
        ),
        (
            "backup::prepare",
            "Prepare for a shutdown backup",
            "Verify an online backup and keep it ready for the host to run backup --checkpoint once the project has stopped.",
            Job::Backup(Mode::Prepare),
        ),
        (
            "backup::finish",
            "Finish the shutdown backup",
            "Archive the prepared backup with the state and queue that backup --checkpoint captured.",
            Job::Backup(Mode::Finish),
        ),
        (
            "backup::rehearse",
            "Check the last backup by restoring it",
            "Restore the last snapshot to a new temporary directory and verify its contents.",
            Job::Rehearse,
        ),
    ] {
        let svc = service.clone();
        client.register_function(
            name,
            RegisterFunction::new_async(move |_: Empty| {
                let svc = svc.clone();
                async move {
                    // Let the work finish if the caller disconnects.
                    tokio::spawn(async move { svc.execute(job).await })
                        .await
                        .map_err(|_| Error::from("backup interrupted".to_string()))?
                        .map_err(|_| Error::from("backup failed or busy".to_string()))
                }
            })
            .metadata(json!({"title":title}))
            .description(description),
        );
    }
    client.register_function(
        "backup::status",
        RegisterFunction::new_async(move |_: Empty| {
            let svc = service.clone();
            async move {
                let mut status = svc
                    .host
                    .status()
                    .map_err(|_| Error::from("cannot read backup status".to_string()))?;
                status.running = svc.running.load(Ordering::Relaxed);
                Ok(status)
            }
        })
        .metadata(json!({"title":"Check backup status"}))
        .description(
            "When the last backup and verified restore were (Unix seconds), its size in bytes, and whether the last backup, or a restore check after it, failed.",
        ),
    );
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "--recover-key") {
        ensure!(
            args.len() == 4,
            "usage: backup --recover-key VAULT_JSON EMPTY_KEY_DIR"
        );
        return keys::recover(Path::new(&args[2]), Path::new(&args[3]))
            .map_err(|_| anyhow!("vault recovery failed"));
    }
    let host = Host::load()?;
    if args.get(1).is_some_and(|arg| arg == "--disarm") {
        host.initialize()?;
        let _lock = host.lock()?;
        return snapshot::clear(&host);
    }
    if args.get(1).is_some_and(|arg| arg == "--checkpoint") {
        if host.home.join("armed").try_exists()? {
            host.initialize()?;
            snapshot::checkpoint(&host)?;
        } else {
            eprintln!("no backup is prepared here, so nothing was captured");
        }
        return Ok(());
    }
    ensure!(args.len() == 1, "unknown backup command");
    let url = env::var("III_URL").unwrap_or_else(|_| "ws://127.0.0.1:49134".into());
    let iii = Arc::new(iii_sdk::register_worker(
        &url,
        InitOptions {
            metadata: Some(WorkerMetadata {
                runtime: "rust".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                name: "backup".into(),
                os: env::consts::OS.into(),
                pid: Some(std::process::id()),
                ..Default::default()
            }),
            ..Default::default()
        },
    ));
    host.initialize()?;
    if let Ok(_lock) = host.lock()
        && recover(&host).is_err()
    {
        eprintln!("cannot clean up after an earlier run");
    }
    let service = Arc::new(Service {
        iii: iii.clone(),
        host,
        id: env::var("III_CONFIG_NAME")
            .ok()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "backup".into()),
        gate: Mutex::new(()),
        running: AtomicBool::new(false),
    });
    service.register().await?;
    functions(service.clone());
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let timer = service.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if timer.schedule().await.is_err() {
                eprintln!("scheduled backup or settings check failed");
            }
        }
    });
    tokio::select! {
        _ = terminate.recv() => (),
        _ = tokio::signal::ctrl_c() => (),
    }
    backup::stop();
    // Let an interrupted job record its failure and remove its scratch copy.
    let _ = tokio::time::timeout(Duration::from_secs(5), service.gate.lock()).await;
    iii.shutdown_async().await;
    // Returning would wait for a job that is still reading a large database.
    // The next start removes its copies.
    std::process::exit(0)
}
