//! The worker closes a tab, or puts it to sleep: not under the hands of whoever
//! has it, and nobody takes it on the way.

use std::sync::Arc;

use super::{BUSY, Caller, Control};

/// The worker closes a tab, or puts it to sleep: nobody takes it before this is
/// dropped.
#[must_use]
pub struct Closing(Arc<Control>);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.state().closing -= 1;
        self.0.changed.notify_waiters();
    }
}

impl Control {
    /// Begin to close the tab, unless somebody other than `by` has it. From here
    /// on nobody takes it, so there is no gap between this look and the closing.
    pub fn close(self: &Arc<Self>, by: Option<&Caller>) -> Result<Closing, &'static str> {
        let mut state = self.state();
        if let Some(hold) = state.hold()
            && !by.is_some_and(|by| by.has(hold))
        {
            return Err(BUSY);
        }
        state.closing += 1;
        Ok(Closing(self.clone()))
    }

    /// For expiry and a failed restore. Wait without holding the browser lock.
    pub(crate) async fn close_when_free(self: &Arc<Self>) -> Closing {
        loop {
            self.free().await;
            if let Ok(closing) = self.close(None) {
                return closing;
            }
        }
    }

    /// Returns once nobody is closing the tab.
    pub async fn closed(&self) {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self.state().closing == 0 {
                return;
            }
            changed.await;
        }
    }
}
