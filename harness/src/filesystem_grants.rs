use std::collections::BTreeSet;

use iii_sdk::IIIClient;
use serde::{Deserialize, Serialize};

use crate::error::HarnessError;

pub const FILESYSTEM_GRANTS_SCOPE: &str = "harness_filesystem_grants";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantSet {
    #[serde(default)]
    roots: BTreeSet<String>,
}

impl GrantSet {
    pub fn grant(&mut self, root: String) -> bool {
        self.roots.insert(root)
    }

    pub fn revoke(&mut self, root: &str) -> bool {
        self.roots.remove(root)
    }

    pub fn roots(&self) -> Vec<String> {
        self.roots.iter().cloned().collect()
    }
}

/// The record of the folders every session may use, beside those of the
/// sessions. The approval gate takes no session id with a `/`.
const EVERY_SESSION: &str = "/every-session";

/// The folders `session_id` may use beside its own: those granted to it and
/// those granted to every session.
pub async fn roots(
    iii: &IIIClient,
    session_id: &str,
    timeout_ms: u64,
) -> Result<Vec<String>, HarnessError> {
    Ok(listed(iii, session_id, timeout_ms).await?.0)
}

/// [`roots`], and which of them every session may use.
pub async fn listed(
    iii: &IIIClient,
    session_id: &str,
    timeout_ms: u64,
) -> Result<(Vec<String>, Vec<String>), HarnessError> {
    let (every, own) = tokio::try_join!(
        read(iii, EVERY_SESSION, timeout_ms),
        read(iii, session_id, timeout_ms)
    )?;
    Ok((merged(&every, own).roots(), every.roots()))
}

/// Whom a grant is for.
#[derive(Debug, Clone, Copy)]
pub enum Grantee<'a> {
    Session(&'a str),
    EverySession,
}

pub async fn grant(
    iii: &IIIClient,
    to: Grantee<'_>,
    root: String,
    timeout_ms: u64,
) -> Result<(), HarnessError> {
    change(iii, to, timeout_ms, |grants| grants.grant(root)).await
}

pub async fn revoke(
    iii: &IIIClient,
    from: Grantee<'_>,
    root: &str,
    timeout_ms: u64,
) -> Result<(), HarnessError> {
    change(iii, from, timeout_ms, |grants| grants.revoke(root)).await
}

async fn change(
    iii: &IIIClient,
    whose: Grantee<'_>,
    timeout_ms: u64,
    edit: impl FnOnce(&mut GrantSet) -> bool,
) -> Result<(), HarnessError> {
    // One record for all sessions: two of them must not write over each other.
    static SHARED: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let (key, _shared) = match whose {
        Grantee::Session(id) => (id, None),
        Grantee::EverySession => (EVERY_SESSION, Some(SHARED.lock().await)),
    };
    let mut grants = read(iii, key, timeout_ms).await?;
    if edit(&mut grants) {
        write(iii, key, &grants, timeout_ms).await?;
    }
    Ok(())
}

/// A spawned child starts with its parent's grants. A snapshot: later grants
/// to the parent do not propagate.
pub async fn copy(
    iii: &IIIClient,
    from_session_id: &str,
    to_session_id: &str,
    timeout_ms: u64,
) -> Result<(), HarnessError> {
    let parent = read(iii, from_session_id, timeout_ms).await?;
    if parent.roots.is_empty() {
        return Ok(());
    }
    let child = merged(&parent, read(iii, to_session_id, timeout_ms).await?);
    write(iii, to_session_id, &child, timeout_ms).await
}

fn merged(parent: &GrantSet, mut child: GrantSet) -> GrantSet {
    child.roots.extend(parent.roots.iter().cloned());
    child
}

pub async fn purge(iii: &IIIClient, session_id: &str, timeout_ms: u64) -> Result<(), HarnessError> {
    crate::state::state_delete(iii, FILESYSTEM_GRANTS_SCOPE, session_id, timeout_ms).await
}

async fn read(
    iii: &IIIClient,
    session_id: &str,
    timeout_ms: u64,
) -> Result<GrantSet, HarnessError> {
    let value =
        crate::state::state_get(iii, FILESYSTEM_GRANTS_SCOPE, session_id, timeout_ms).await?;
    if value.is_null() {
        return Ok(GrantSet::default());
    }
    serde_json::from_value(value)
        .map_err(|e| HarnessError::State(format!("filesystem grants parse: {e}")))
}

async fn write(
    iii: &IIIClient,
    session_id: &str,
    grants: &GrantSet,
    timeout_ms: u64,
) -> Result<(), HarnessError> {
    let value = serde_json::to_value(grants)
        .map_err(|e| HarnessError::State(format!("filesystem grants serialize: {e}")))?;
    crate::state::state_set(iii, FILESYSTEM_GRANTS_SCOPE, session_id, value, timeout_ms).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // Prevents: a folder the person always allows being asked about again in
    // the next chat, or a grant for one chat reaching another.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_folder_granted_to_every_session_holds_in_the_next_one() {
        let (iii, _store, _calls, server) = crate::state::tests::fake_state().await;
        let t = 2_000;
        grant(&iii, Grantee::Session("s_1"), "/one".into(), t)
            .await
            .unwrap();
        grant(&iii, Grantee::EverySession, "/all".into(), t)
            .await
            .unwrap();
        assert_eq!(roots(&iii, "s_1", t).await.unwrap(), ["/all", "/one"]);
        assert_eq!(roots(&iii, "s_2", t).await.unwrap(), ["/all"]);
        assert_eq!(listed(&iii, "s_2", t).await.unwrap().1, ["/all"]);
        // A sub-agent copies its parent's own grants, not the shared ones.
        copy(&iii, "s_1", "child", t).await.unwrap();
        let child = read(&iii, "child", t).await.unwrap();
        assert_eq!(child.roots(), ["/one"]);

        // A chat that is deleted takes only its own along.
        purge(&iii, "s_1", t).await.unwrap();
        assert_eq!(roots(&iii, "s_1", t).await.unwrap(), ["/all"]);
        revoke(&iii, Grantee::EverySession, "/all", t)
            .await
            .unwrap();
        assert!(roots(&iii, "s_2", t).await.unwrap().is_empty());
        server.abort();
    }

    #[test]
    fn grant_set_dedupes_lists_and_revokes_session_roots() {
        let mut grants = GrantSet::default();
        grants.grant("/tmp/z".to_string());
        grants.grant("/tmp/a".to_string());
        grants.grant("/tmp/z".to_string());

        assert_eq!(
            grants.roots(),
            vec!["/tmp/a".to_string(), "/tmp/z".to_string()]
        );
        assert!(grants.revoke("/tmp/z"));
        assert!(!grants.revoke("/tmp/missing"));
        assert_eq!(grants.roots(), vec!["/tmp/a".to_string()]);
    }

    #[test]
    fn a_child_starts_with_its_parents_grants() {
        let mut parent = GrantSet::default();
        parent.grant("/a".into());
        parent.grant("/b".into());
        let mut child = GrantSet::default();
        child.grant("/b".into());
        child.grant("/c".into());
        assert_eq!(
            merged(&parent, child).roots(),
            vec!["/a".to_string(), "/b".to_string(), "/c".to_string()]
        );
    }
}
