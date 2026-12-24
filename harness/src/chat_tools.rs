//! iii's functions for the agent of a chat that another harness runs
//! (tech-specs/2026-12-chat-tools): `harness::tools::search`, `describe`,
//! `call` and `result`.
//!
//! A call goes the way of an iii agent's: the chat's function policy, the
//! pre-call chain with the approval gate, `observe::invoke`, the post-call
//! chain. It never holds the session lock, so Stop and steering work while a
//! person decides or a function runs. What keeps it from running twice is its
//! row ([`store`]): each step is a compare-and-set, and only the one that
//! writes `running` runs the function.

mod chat;
mod find;
pub(crate) mod kept;
mod run;
mod store;

use std::sync::Arc;
use std::time::Duration;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chat_key::{Caller, prove};
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::types::content::ContentBlock;

pub(crate) use chat::as_iii_turn;
pub use find::{DescribeResponse, FoundFunction, SearchResponse};
pub(crate) use run::resolve;
pub use store::{Calls, SCOPE};
pub(crate) use store::{purge, withdraw};

pub const SEARCH_ID: &str = "harness::tools::search";
pub const DESCRIBE_ID: &str = "harness::tools::describe";
pub const CALL_ID: &str = "harness::tools::call";
pub const RESULT_ID: &str = "harness::tools::result";

const SEARCH_DESC: &str = "Internal: the functions a chat's agent may call that match a query, with their \
descriptions. For the agent of another harness, proven by its chat's key.";
const DESCRIBE_DESC: &str = "Internal: the contracts of functions a chat's agent may call. For the agent of \
another harness, proven by its chat's key.";
const CALL_DESC: &str = "Internal: call a function for a chat's agent, under the chat's function policy and \
approval gate. For the agent of another harness, proven by its chat's key. The same call_id never runs twice.";
const RESULT_DESC: &str = "Internal: the answer of a harness::tools::call that was still waiting.";

/// How long a call waits for its answer when it names no `wait_ms`: below
/// the 30 s an SDK gives a call that names no timeout.
const DEFAULT_WAIT_MS: u64 = 25_000;
/// Some MCP clients give up on a tool after a minute.
const MAX_WAIT_MS: u64 = 50_000;
const MAX_CALL_ID: usize = 128;
/// A description is for the person's card, not for a text of any length.
const MAX_DESCRIPTION: usize = 2_000;

#[derive(Clone, Deserialize, JsonSchema)]
pub struct SearchRequest {
    /// Only from the worker that serves the MCP endpoint.
    #[serde(default)]
    pub key_digest: Option<String>,
    /// Words to look for. Empty: the names of the connected MCP servers.
    pub query: String,
    /// Default 20, at most 50.
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Clone, Deserialize, JsonSchema)]
pub struct DescribeRequest {
    /// Only from the worker that serves the MCP endpoint.
    #[serde(default)]
    pub key_digest: Option<String>,
    /// At most 20.
    pub function_ids: Vec<String>,
    /// Where all of them are, as `search` answered it for a function.
    #[serde(default)]
    pub namespace: Option<String>,
}

#[derive(Clone, Deserialize, JsonSchema)]
pub struct CallRequest {
    /// Only from the worker that serves the MCP endpoint.
    #[serde(default)]
    pub key_digest: Option<String>,
    pub function_id: String,
    #[serde(default)]
    pub namespace: Option<String>,
    pub arguments: Value,
    /// What the call is for, for the person who may have to allow it.
    pub description: String,
    /// The caller's own id for this call, unique in the chat: letters, digits
    /// and `_ - . :`, at most 128. The same one again answers the same call.
    pub call_id: String,
    /// How long to wait for the answer: 25 s by default, at most 50 s.
    #[serde(default)]
    pub wait_ms: Option<u64>,
}

#[derive(Clone, Deserialize, JsonSchema)]
pub struct ResultRequest {
    /// Only from the worker that serves the MCP endpoint.
    #[serde(default)]
    pub key_digest: Option<String>,
    pub call_id: String,
    /// How long to wait for the answer: 25 s by default, at most 50 s.
    #[serde(default)]
    pub wait_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Answer {
    /// The function was called: its result, or its error.
    Done {
        content: Vec<ContentBlock>,
        is_error: bool,
        details: Value,
    },
    /// The function did not run: refused by the policy, the gate or a person,
    /// or withdrawn before.
    Denied { reason: String },
    /// A person has not decided yet, or the function still runs: ask
    /// `harness::tools::result`.
    Waiting { call_id: String },
}

fn invalid(message: impl Into<String>) -> HarnessError {
    HarnessError::InvalidRequest(message.into())
}

fn wait_of(wait_ms: Option<u64>) -> Duration {
    Duration::from_millis(wait_ms.unwrap_or(DEFAULT_WAIT_MS).min(MAX_WAIT_MS))
}

/// It becomes part of a state key and of the gate's.
fn check_call_id(call_id: &str) -> Result<(), HarnessError> {
    let fits = !call_id.is_empty()
        && call_id.len() <= MAX_CALL_ID
        && call_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.:".contains(c));
    fits.then_some(())
        .ok_or_else(|| invalid("call_id takes letters, digits and _ - . : (at most 128)"))
}

/// `harness::tools::call`.
pub async fn call(deps: &Deps, req: CallRequest, caller: &Caller) -> Result<Answer, HarnessError> {
    let proven = prove(deps, caller, req.key_digest.as_deref()).await?;
    check_call_id(&req.call_id)?;
    if req.function_id.trim().is_empty() {
        return Err(invalid("function_id must name the function to call"));
    }
    if !req.arguments.is_object() {
        return Err(invalid("arguments must be a JSON object"));
    }
    let row = store::Row::new(&proven, &req);
    let session_id = row.session_id.clone();
    let first = match store::create(deps, &row).await {
        Ok(first) => first,
        Err(error) => {
            // It may be written all the same, and then nobody works on it.
            run::abandon(deps, row);
            return Err(error);
        }
    };
    match first {
        None => run::start(deps, row, req.arguments),
        Some(first) if first.digest == row.digest => {}
        Some(_) => {
            return Err(HarnessError::rejected(
                "tools.call_id_taken",
                "This call_id belongs to another call of this chat: use a new one for each call.",
                json!({ "call_id": req.call_id }),
            ));
        }
    }
    store::wait(deps, &session_id, &req.call_id, wait_of(req.wait_ms)).await
}

/// `harness::tools::result`.
pub async fn result(
    deps: &Deps,
    req: ResultRequest,
    caller: &Caller,
) -> Result<Answer, HarnessError> {
    let turn = prove(deps, caller, req.key_digest.as_deref()).await?.turn;
    check_call_id(&req.call_id)?;
    store::wait(deps, &turn.session_id, &req.call_id, wait_of(req.wait_ms)).await
}

pub(crate) fn register_functions(iii: &IIIClient, deps: &Arc<Deps>) {
    use crate::quiet_traces::register as quiet;
    quiet(iii, deps, SEARCH_ID, SEARCH_DESC, |d, r| async move {
        find::search(&d, r, &Caller::current()).await
    });
    quiet(iii, deps, DESCRIBE_ID, DESCRIBE_DESC, |d, r| async move {
        find::describe(&d, r, &Caller::current()).await
    });
    quiet(iii, deps, CALL_ID, CALL_DESC, |d, r| async move {
        call(&d, r, &Caller::current()).await
    });
    quiet(iii, deps, RESULT_ID, RESULT_DESC, |d, r| async move {
        result(&d, r, &Caller::current()).await
    });
}

#[cfg(test)]
mod tests;
