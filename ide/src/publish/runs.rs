//! The last run of every checkout, and who hears of it.
//!
//! They live in this worker's memory only: a run that a restart cut off is not
//! remembered, and `shell::scm::next` says what is left of it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use iii_sdk::{Call, CallAction, CallRequest, IIIClient};

use super::ON_CHANGED_FN;
use super::wire::{Doing, PublishChanged, PublishStatus, State, Stop, StopCode};
use crate::jobs::now_ms;

const KEEP_MS: u64 = 24 * 60 * 60 * 1000;
const TELL_TIMEOUT: Duration = Duration::from_secs(5);

/// Who is told about each change of a run, in order.
#[async_trait]
pub trait Listener: Send + Sync {
    async fn changed(&self, status: &PublishStatus);
}

#[async_trait]
impl Listener for IIIClient {
    async fn changed(&self, status: &PublishStatus) {
        let Ok(payload) = serde_json::to_value(PublishChanged::from(status)) else {
            return;
        };
        let probe = Call {
            input: payload,
            ..Call::default()
        };
        if !self.is_observed_for(ON_CHANGED_FN, &probe) {
            return;
        }
        let told = self.call(CallRequest {
            function_id: ON_CHANGED_FN.to_string(),
            payload: probe.input,
            action: Some(CallAction::Void),
            timeout_ms: None,
        });
        // A run doesn't wait for an engine that is away.
        match tokio::time::timeout(TELL_TIMEOUT, told).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::warn!(%error, "{ON_CHANGED_FN} call failed"),
            Err(_) => tracing::warn!("{ON_CHANGED_FN} call took too long"),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Runs(Arc<Mutex<HashMap<PathBuf, PublishStatus>>>);

impl Runs {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, PublishStatus>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The new run of a checkout, or the id of the one it already has.
    pub fn start(&self, top: &Path, status: PublishStatus) -> Result<(), String> {
        let mut runs = self.lock();
        if let Some(running) = runs.get(top)
            && running.state == State::Running
        {
            return Err(running.id.clone());
        }
        let now = now_ms();
        runs.retain(|_, run| run.ended_at_ms.is_none_or(|ended| now < ended + KEEP_MS));
        runs.insert(top.to_path_buf(), status);
        Ok(())
    }

    pub fn of(&self, top: &Path) -> Option<PublishStatus> {
        self.lock().get(top).cloned()
    }

    pub fn by_id(&self, id: &str) -> Option<PublishStatus> {
        self.lock().values().find(|run| run.id == id).cloned()
    }

    fn change(&self, top: &Path, change: impl FnOnce(&mut PublishStatus)) -> Option<PublishStatus> {
        let mut runs = self.lock();
        let run = runs.get_mut(top)?;
        change(run);
        Some(run.clone())
    }
}

/// Where one run writes down how far it is.
#[derive(Clone)]
pub(super) struct Report {
    pub runs: Runs,
    pub top: PathBuf,
    pub listener: Arc<dyn Listener>,
}

impl Report {
    async fn change(&self, change: impl FnOnce(&mut PublishStatus)) {
        if let Some(status) = self.runs.change(&self.top, change) {
            self.listener.changed(&status).await;
        }
    }

    pub async fn starts(&self, step: Doing) {
        self.change(|run| run.step = step).await;
    }

    /// `step` is done; `with` writes down what came of it.
    pub async fn did(&self, step: Doing, with: impl FnOnce(&mut PublishStatus)) {
        self.change(|run| {
            run.done.push(step);
            with(run);
        })
        .await;
    }

    /// The run itself ended before it could say so.
    pub async fn broke_off(&self) {
        let said = "It broke off by a fault in the worker. Look again at what is left to do.";
        self.ends(Err(Box::new(Stop::new(StopCode::CommitFailed, said))))
            .await;
    }

    pub async fn ends(&self, end: Result<(), Box<Stop>>) {
        self.change(|run| {
            run.ended_at_ms = Some(now_ms());
            run.state = match &end {
                Ok(()) => State::Done,
                Err(stop) if went_wrong(stop.code) => State::Failed,
                Err(_) => State::Stopped,
            };
            run.stop = end.err().map(|stop| *stop);
        })
        .await;
    }
}

/// Whether something was tried and went wrong, rather than a person having to
/// decide.
fn went_wrong(code: StopCode) -> bool {
    matches!(
        code,
        StopCode::HookFailed | StopCode::CommitFailed | StopCode::PushFailed | StopCode::OpenFailed
    )
}
