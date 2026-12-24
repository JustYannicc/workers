//! Trusted filesystem grant controls. These are registered harness functions for
//! orchestration code, but intentionally excluded from the model-facing catalog.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::deps::Deps;
use crate::error::HarnessError;
use crate::filesystem_grants::{self, Grantee};

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct FilesystemGrantRequest {
    pub session_id: String,
    pub root: String,
    /// For every session, not only this one: the person's "always allow".
    #[serde(default)]
    pub every_session: bool,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct FilesystemGrantsRequest {
    pub session_id: String,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct FilesystemRevokeRequest {
    pub session_id: String,
    pub root: String,
    /// Take back what every session was granted, not this one's own grant.
    #[serde(default)]
    pub every_session: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FilesystemGrantsResponse {
    pub session_id: String,
    /// Every folder the session may use beside its own.
    pub roots: Vec<String>,
    /// Those of `roots` that every session may use.
    #[serde(default)]
    pub every_session: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
pub struct FilesystemInfoRequest {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FilesystemInfoResponse {
    /// Working-directory root stamped onto the first turn of a session whose
    /// send carries no explicit `fs_scope.root`; `null` when defaulting is
    /// disabled (`default_filesystem_root: "off"`) or neither `III_COMPOSE_DIR`
    /// nor the cwd is available.
    pub default_root: Option<String>,
    /// Effective per-session boundary for shell/coder calls: the configured
    /// `filesystem_boundary`, or under `auto`, `workspace` when the filesystem
    /// approval hook can widen it, otherwise `configured_roots`.
    pub boundary: crate::filesystem_scope::FilesystemBoundary,
    /// A send may ask for `workspace` for its own session with
    /// `options.metadata.fs_scope.boundary`, whatever `boundary` is. Absent
    /// from a harness that reads no such request: a caller that depends on it
    /// asks here first.
    #[serde(default)]
    pub session_boundary: bool,
}

/// The resolved default working directory — the value a console pre-fills the
/// picker with so the folder a new chat will be scoped to is visible up front.
pub async fn info(
    deps: &Deps,
    _req: FilesystemInfoRequest,
) -> Result<FilesystemInfoResponse, HarnessError> {
    let cfg = deps.cfg().await;
    Ok(FilesystemInfoResponse {
        default_root: cfg.resolved_default_filesystem_root(),
        boundary: deps.filesystem_boundary("shell::fs::ls", None).await,
        session_boundary: true,
    })
}

fn grantee(session_id: &str, every_session: bool) -> Grantee<'_> {
    if every_session {
        Grantee::EverySession
    } else {
        Grantee::Session(session_id)
    }
}

pub async fn grant(
    deps: &Deps,
    req: FilesystemGrantRequest,
) -> Result<FilesystemGrantsResponse, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    let to = grantee(&req.session_id, req.every_session);
    filesystem_grants::grant(&deps.iii, to, req.root, timeout_ms).await?;
    listed(deps, req.session_id).await
}

pub async fn grants(
    deps: &Deps,
    req: FilesystemGrantsRequest,
) -> Result<FilesystemGrantsResponse, HarnessError> {
    listed(deps, req.session_id).await
}

pub async fn revoke(
    deps: &Deps,
    req: FilesystemRevokeRequest,
) -> Result<FilesystemGrantsResponse, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    let from = grantee(&req.session_id, req.every_session);
    filesystem_grants::revoke(&deps.iii, from, &req.root, timeout_ms).await?;
    listed(deps, req.session_id).await
}

async fn listed(deps: &Deps, session_id: String) -> Result<FilesystemGrantsResponse, HarnessError> {
    let timeout_ms = deps.cfg().await.session_timeout_ms;
    Ok(FilesystemGrantsResponse {
        roots: filesystem_grants::roots(&deps.iii, &session_id, timeout_ms).await?,
        every_session: filesystem_grants::every_session(&deps.iii, timeout_ms).await?,
        session_id,
    })
}
