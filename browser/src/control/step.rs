//! One call at work in a tab, and what its handler asks of it: a call that had
//! to wait for its turn looks again before it acts.

use std::sync::Arc;

use tokio::time::Instant;

use super::{Control, TAKEN_BEFORE, TAKEN_MEANWHILE};

tokio::task_local! {
    /// The step the running handler is; `None` for what a tab does for itself.
    static CURRENT: Option<Arc<Step>>;
}

/// One call at work in a tab. It is over when the last of it is dropped.
pub struct Step {
    control: Arc<Control>,
    id: u64,
    /// Whether somebody had the tab when it began, and how often it had changed
    /// hands by then.
    held: bool,
    turns: u64,
}

impl Step {
    pub(super) fn new(control: Arc<Control>, id: u64, held: bool, turns: u64) -> Self {
        Self {
            control,
            id,
            held,
            turns,
        }
    }

    /// Somebody had the tab at some time since this began. When nobody overtook
    /// it, it is that person's own, also once they gave the tab back.
    fn theirs(&self) -> bool {
        self.held || self.control.turns() != self.turns
    }

    /// Somebody else took the tab since this began, also when they gave it back.
    pub fn overtaken(&self) -> bool {
        let state = self.control.state();
        state.steps.get(&self.id).is_some_and(|step| step.overtaken)
    }

    /// Its call is over, and what it left in the page is not.
    pub fn outlives(&self) {
        let mut state = self.control.state();
        if let Some(step) = state.steps.get_mut(&self.id) {
            step.outlived = true;
        }
        drop(state);
        self.control.changed.notify_waiters();
    }

    /// Refuse to tell what was read when the tab was taken meanwhile.
    pub fn may_tell(&self) -> Result<(), &'static str> {
        if self.overtaken() {
            return Err(TAKEN_MEANWHILE);
        }
        Ok(())
    }

    async fn until_overtaken(&self) {
        loop {
            // Listen before looking, so that no take is missed in between.
            let changed = self.control.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self.overtaken() {
                return;
            }
            changed.await;
        }
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        let mut state = self.control.state();
        if state.steps.remove(&self.id).is_some_and(|step| step.agent) {
            state.agent_left = Some(Instant::now());
        }
        drop(state);
        self.control.changed.notify_waiters();
    }
}

/// Run a handler as `step`.
pub async fn run<F: Future>(step: Arc<Step>, handler: F) -> F::Output {
    CURRENT.scope(Some(step), handler).await
}

/// Run what the tab does for itself, whoever asked: it is nobody's step.
pub async fn for_the_tab<F: Future>(work: F) -> F::Output {
    CURRENT.scope(None, work).await
}

/// The step the caller runs in. Whoever keeps it keeps the step open.
pub fn current() -> Option<Arc<Step>> {
    CURRENT.try_with(Clone::clone).ok().flatten()
}

/// Whether somebody else took the tab since the running step began.
pub fn overtaken() -> bool {
    current().is_some_and(|step| step.overtaken())
}

/// Whether the running step is of somebody who had the tab: what comes of it is
/// theirs, also when they gave the tab back meanwhile.
pub fn theirs() -> bool {
    current().is_some_and(|step| step.theirs())
}

/// To ask after every wait, before anything is done in the tab.
pub fn go_on() -> Result<(), &'static str> {
    if overtaken() {
        return Err(TAKEN_BEFORE);
    }
    Ok(())
}

/// Returns once somebody else takes the tab from the running step.
pub async fn until_overtaken() {
    match current() {
        Some(step) => step.until_overtaken().await,
        None => std::future::pending().await,
    }
}
