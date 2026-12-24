//! What a foreign chat's agent may call: found by words, and with contracts.
//! Both show only what `harness::tools::call` would not refuse by itself.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::chat::Chat;
use super::{DescribeRequest, SearchRequest, invalid};
use crate::call;
use crate::chat_key::{Caller, prove};
use crate::clients::engine::{FunctionDescriptor, resolve_namespace};
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::functions::observe::control_contract;

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 50;
const MAX_IDS: usize = 20;
const MAX_DESCRIPTION: usize = 600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FoundFunction {
    pub function_id: String,
    /// Pass it to `call` too. Absent: a call without one reaches it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SearchResponse {
    pub functions: Vec<FoundFunction>,
    /// Only for an empty query: the MCP servers this chat may use, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servers: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct DescribeResponse {
    /// Each contract as `engine::functions::info` gives it. One the chat may
    /// not call reads like one that does not exist: `error: "not available"`.
    pub functions: Vec<Value>,
}

pub(super) async fn search(
    deps: &Deps,
    req: SearchRequest,
    caller: &Caller,
) -> Result<SearchResponse, HarnessError> {
    let turn = prove(deps, caller, req.key_digest.as_deref()).await?.turn;
    let chat = Chat::of(deps, &turn).await?;
    let query = req.query.to_lowercase();
    let words: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let snapshot = deps.functions().await;
    let open = snapshot.functions.iter();
    let open = open.filter(|f| chat.permits(&f.namespace, &f.function_id));
    if req.query.trim().is_empty() {
        let servers: BTreeSet<&str> = open.filter_map(|f| server_of(&f.function_id)).collect();
        return Ok(SearchResponse {
            functions: Vec::new(),
            servers: Some(servers.into_iter().map(str::to_string).collect()),
        });
    }
    let mut found: Vec<(usize, FoundFunction)> = open
        .map(shown)
        .filter_map(|shown| Some((score(&shown, &words)?, shown)))
        .collect();
    found.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.function_id.cmp(&y.function_id)));
    let limit = req.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    Ok(SearchResponse {
        functions: found.into_iter().take(limit).map(|(_, f)| f).collect(),
        servers: None,
    })
}

/// The MCP server behind `mcp::<server>::<tool>`, as `mcp-client` names them.
fn server_of(function_id: &str) -> Option<&str> {
    let (server, _tool) = function_id.strip_prefix("mcp::")?.split_once("::")?;
    Some(server)
}

fn shown(f: &FunctionDescriptor) -> FoundFunction {
    // The harness answers some of its own functions itself, under another
    // contract than the registered one.
    let own = control_contract(&f.function_id).map(|(description, _)| description);
    let description = own.or(f.description.as_deref()).unwrap_or_default();
    let implicit = resolve_namespace(&f.function_id, None);
    FoundFunction {
        function_id: f.function_id.clone(),
        namespace: (f.namespace != implicit).then(|| f.namespace.clone()),
        description: description.chars().take(MAX_DESCRIPTION).collect(),
    }
}

/// How well a function fits: a word in its id counts more than one in its
/// description. `None` when no word fits.
fn score(f: &FoundFunction, words: &[&str]) -> Option<usize> {
    let (id, description) = (f.function_id.to_lowercase(), f.description.to_lowercase());
    let score = words
        .iter()
        .map(|word| match () {
            () if id.contains(word) => 3,
            () if description.contains(word) => 1,
            () => 0,
        })
        .sum();
    (score > 0).then_some(score)
}

pub(super) async fn describe(
    deps: &Deps,
    req: DescribeRequest,
    caller: &Caller,
) -> Result<DescribeResponse, HarnessError> {
    let turn = prove(deps, caller, req.key_digest.as_deref()).await?.turn;
    if req.function_ids.is_empty() || req.function_ids.len() > MAX_IDS {
        return Err(invalid(format!("name 1 to {MAX_IDS} function_ids")));
    }
    let chat = Chat::of(deps, &turn).await?;
    let namespace = req.namespace.as_deref();
    let (open, closed): (Vec<String>, Vec<String>) = req
        .function_ids
        .into_iter()
        .partition(|id| chat.permits(&resolve_namespace(id, namespace), id));
    let mut functions = Vec::new();
    if !open.is_empty() {
        let engine = deps.engine().await.for_session(&turn.session_id);
        let mut ids = json!({ "function_ids": open });
        if let Some(namespace) = namespace {
            ids["namespace"] = json!(namespace);
        }
        let data = call::invoke_target(&engine, chat.policy(), "engine::functions::info", &ids);
        let limit = deps.cfg().await.max_result_bytes;
        let mut data = call::cap_result(data.await, limit);
        if data.is_error {
            return Err(HarnessError::Dependency(
                "engine::functions::info did not answer".into(),
            ));
        }
        if data.details.get("result_capped").is_some() {
            return Err(invalid(
                "these contracts are too long together: ask for fewer",
            ));
        }
        if let Value::Array(rows) = data.details["functions"].take() {
            functions = rows;
        }
    }
    let closed = closed.into_iter();
    functions.extend(closed.map(|id| json!({ "function_id": id, "error": "not available" })));
    Ok(DescribeResponse { functions })
}
