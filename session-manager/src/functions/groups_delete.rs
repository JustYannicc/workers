//! `session::groups::delete` — end a chat group. Its conversations stay.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::Deps;
use crate::error::SessionError;
use crate::groups::ChatGroup;

pub const FUNCTION_ID: &str = "session::groups::delete";

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct DeleteGroupRequest {
    pub group_id: String,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DeleteGroupResponse {
    /// The group as it was.
    pub group: ChatGroup,
    /// The conversations that were in it. With both, `session::groups::save`
    /// brings it back.
    pub session_ids: Vec<String>,
}

pub async fn handle(
    deps: &Deps,
    req: DeleteGroupRequest,
) -> Result<DeleteGroupResponse, SessionError> {
    let (response, events) = deps.service.delete_group(req).await?;
    deps.sink.publish_all(&events).await;
    Ok(response)
}
