//! Which archivings had their script: started, waited for, or given up.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::deps::Deps;
use crate::error::HarnessError;

/// `harness_done_script/<session id>`: a [`Row`]. Private, so that no agent's
/// state call makes a script run twice or never.
pub(crate) const SCOPE: &str = "harness_done_script";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Row {
    pub session_id: String,
    pub archived_at: i64,
    /// The script was started, or never will be for this archiving. Until
    /// then a harness waits for the chat to stop working.
    pub settled: bool,
}

/// Take the archiving at `at` for good, right before its script starts, or
/// when it never will. Whether this harness took it: of several, or of one
/// event delivered twice, one does.
pub(super) async fn settle(deps: &Deps, session_id: &str, at: i64) -> Result<bool, HarnessError> {
    write(deps, session_id, at, true).await
}

/// Note that the archiving at `at` is waited for, so that a harness that starts
/// again goes on waiting.
pub(super) async fn wait(deps: &Deps, session_id: &str, at: i64) -> Result<(), HarnessError> {
    write(deps, session_id, at, false).await.map(|_| ())
}

async fn write(
    deps: &Deps,
    session_id: &str,
    at: i64,
    settled: bool,
) -> Result<bool, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    for _ in 0..8 {
        let current = crate::state::state_get(&deps.iii, SCOPE, session_id, timeout_ms).await?;
        let stored = serde_json::from_value::<Row>(current.clone()).ok();
        // A later archiving, or this one as far as it is to be taken.
        if stored.is_some_and(|row| (row.archived_at, row.settled) >= (at, settled)) {
            return Ok(false);
        }
        let expected = (!current.is_null()).then_some(current);
        let row = json!(Row {
            session_id: session_id.to_string(),
            archived_at: at,
            settled,
        });
        let lost = crate::state::cas_value(&deps.iii, SCOPE, session_id, expected, row, timeout_ms)
            .await?;
        if lost.is_none() {
            return Ok(true);
        }
    }
    Err(HarnessError::State(format!(
        "the done script's row of {session_id} kept changing"
    )))
}

/// The archivings that are waited for.
pub(super) async fn waiting(deps: &Deps) -> Result<Vec<Row>, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    let mut rows: Vec<Row> = crate::state::list_values(&deps.iii, SCOPE, timeout_ms).await?;
    rows.retain(|row| !row.settled);
    Ok(rows)
}

/// Drop a deleted session's row.
pub(crate) async fn forget(
    deps: &Deps,
    session_id: &str,
    timeout_ms: u64,
) -> Result<(), HarnessError> {
    let current = crate::state::state_get(&deps.iii, SCOPE, session_id, timeout_ms).await?;
    if !current.is_null() {
        let gone = Value::Null;
        crate::state::cas_value(
            &deps.iii,
            SCOPE,
            session_id,
            Some(current),
            gone,
            timeout_ms,
        )
        .await?;
    }
    Ok(())
}
