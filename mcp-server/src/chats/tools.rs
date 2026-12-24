//! The tools of a chat, and how the harness's answers read as tool results.
//! The harness decides about every call: nothing here allows anything.

use serde_json::{Map, Value, json};

use super::client::WAIT_MS;
use super::keys::{self, NO_TURN, REFUSED, sha256};
use super::state::Typed;
use crate::bus::{Bus, BusError};
use crate::jsonrpc::JsonRpcId;

pub(super) const SEARCH: &str = "harness::tools::search";
const DESCRIBE: &str = "harness::tools::describe";
const CALL: &str = "harness::tools::call";
const RESULT: &str = "harness::tools::result";

const LOOKUP_TIMEOUT_MS: u64 = 15_000;
/// The wait, and time for the harness to say that it is over.
const CALL_TIMEOUT_MS: u64 = WAIT_MS + 5_000;
/// `initialize` waits for this, and clients give a server little time to start.
const SERVERS_TIMEOUT_MS: u64 = 2_000;
const MAX_SERVERS: usize = 20;
const MAX_DESCRIBED: usize = 10;
/// In characters. The harness cuts a longer one, and the person who decides
/// could not tell that more followed.
const MAX_DESCRIPTION: usize = 2_000;

const INSTRUCTIONS: &str = "The functions of the iii system this chat runs in: mail, calendars, files, databases, schedules, other agents and whatever else is installed. Look here before you say that something is not possible. Find a function with iii_search, read its contract with iii_describe, then run it with iii_call. A person may have to approve a call: when an answer says that it is waiting, ask iii_result for it and never send the call again. A refusal is final: do not look for a way around it.";

/// What the agent reads about this server, with the MCP servers the chat may
/// use through it. Without an answer about those, nothing is said.
pub(super) async fn instructions<B: Bus>(bus: &B, digest: &str) -> String {
    let input = json!({ "key_digest": digest, "query": "" });
    let found = keys::ask(bus, SEARCH, input, SERVERS_TIMEOUT_MS)
        .await
        .unwrap_or_default();
    // One line: a name is what somebody typed into a settings page.
    let names: Vec<&str> = found["servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| (1..=64).contains(&name.len()) && !name.contains(char::is_control))
        .take(MAX_SERVERS)
        .collect();
    if names.is_empty() {
        return INSTRUCTIONS.to_owned();
    }
    format!("{INSTRUCTIONS} Connected servers: {}.", names.join(", "))
}

/// The four tools every chat pays for.
pub(super) fn gateway() -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            // Claude Code would otherwise make the agent search for the search.
            "_meta": { "anthropic/alwaysLoad": true },
        })
    };
    let read_only = |mut tool: Value| {
        tool["annotations"] = json!({ "readOnlyHint": true });
        tool
    };
    vec![
        read_only(tool(
            "iii_search",
            "Find iii functions this chat may call, by what they do.",
            json!({
                "query": { "type": "string", "minLength": 1, "description": "What you want to do, in English." },
                "limit": { "type": "integer", "minimum": 1 },
            }),
            &["query"],
        )),
        read_only(tool(
            "iii_describe",
            "Read the input and output of functions before you first call them.",
            json!({
                "functions": {
                    "type": "array", "items": { "type": "string" },
                    "minItems": 1, "maxItems": MAX_DESCRIBED,
                    "description": "Function ids from iii_search.",
                },
                "namespace": { "type": "string", "description": "Only if iii_search gave one with them." },
            }),
            &["functions"],
        )),
        tool(
            "iii_call",
            "Call an iii function by id.",
            json!({
                "function": { "type": "string", "description": "The function's id." },
                "namespace": { "type": "string", "description": "Only if iii_search gave one with it." },
                "description": {
                    "type": "string", "minLength": 1, "maxLength": MAX_DESCRIPTION,
                    "description": "What this call does, for the person who may have to approve it.",
                },
                "payload": { "type": "object", "description": "The function's arguments." },
            }),
            &["function", "description"],
        ),
        read_only(tool(
            "iii_result",
            "Get the answer of a call that is still waiting.",
            json!({ "call_id": { "type": "string" } }),
            &["call_id"],
        )),
    ]
}

/// One `tools/call`, for the chat behind `digest`.
pub(super) struct Request<'a, B> {
    pub(super) bus: &'a B,
    pub(super) digest: &'a str,
    pub(super) call_id: String,
    /// The functions this chat has as tools of their own.
    pub(super) typed: &'a [Typed],
}

/// A tool result, and the contracts it described.
pub(super) struct Answer {
    pub(super) result: Value,
    pub(super) described: Vec<Typed>,
}

impl From<Value> for Answer {
    fn from(result: Value) -> Self {
        Self {
            result,
            described: Vec::new(),
        }
    }
}

/// The same request sent again has the same id, so the harness runs it once.
/// JSON-RPC forbids a second request under a used id. The arguments are part
/// of it all the same, for a client that does it anyway.
pub(super) fn call_id(session: &str, id: &JsonRpcId, params: &Value) -> String {
    let request = json!([
        session,
        format!("{id:?}"),
        params["name"],
        params["arguments"]
    ]);
    format!("mcp_{}", &sha256(request.to_string().as_bytes())[..32])
}

pub(super) async fn run<B: Bus>(req: &Request<'_, B>, params: &Value) -> Answer {
    let name = params["name"].as_str().unwrap_or_default();
    let none = Map::new();
    let args = match &params["arguments"] {
        Value::Null => &none,
        Value::Object(args) => args,
        _ => return error("The arguments must be an object.").into(),
    };
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    match name {
        "iii_search" => {
            let Some(query) = text("query") else {
                return error("query is required.").into();
            };
            let mut input = json!({ "query": query });
            if let Some(limit) = args.get("limit").and_then(Value::as_u64) {
                input["limit"] = json!(limit);
            }
            match lookup(req, SEARCH, input).await {
                Ok(found) => ok(found.to_string()).into(),
                Err(refusal) => refusal.into(),
            }
        }
        "iii_describe" => describe(req, args.get("functions"), text("namespace")).await,
        "iii_call" => {
            let (Some(function_id), Some(description)) = (text("function"), text("description"))
            else {
                return error("function and description are required.").into();
            };
            if description.chars().count() > MAX_DESCRIPTION {
                return error(format!(
                    "description may have at most {MAX_DESCRIPTION} characters. Say in a sentence what this call does."
                ))
                .into();
            }
            if let Some(stray) = args.keys().find(|key| {
                !["function", "namespace", "description", "payload"].contains(&key.as_str())
            }) {
                return error(format!(
                    "iii_call has no `{stray}`. The function's own arguments go into payload."
                ))
                .into();
            }
            let payload = match args.get("payload") {
                None | Some(Value::Null) => json!({}),
                Some(payload) if payload.is_object() => payload.clone(),
                Some(_) => return error("payload must be an object.").into(),
            };
            call(req, function_id, text("namespace"), payload, description)
                .await
                .into()
        }
        "iii_result" => {
            let Some(call_id) = text("call_id") else {
                return error("call_id is required.").into();
            };
            let input = json!({ "call_id": call_id, "wait_ms": WAIT_MS });
            outcome(
                ask(req, RESULT, input, CALL_TIMEOUT_MS).await,
                call_id,
                Asked::Result,
            )
            .into()
        }
        _ => match req.typed.iter().find(|tool| tool.name == name) {
            Some(tool) => {
                let payload = Value::Object(args.clone());
                // The function's own schema has no room for a reason.
                let description = format!("Runs {}.", tool.function_id);
                let namespace = tool.namespace.as_deref();
                call(req, &tool.function_id, namespace, payload, &description)
                    .await
                    .into()
            }
            None => error(
                "There is no such tool. Find a function with iii_search and run it with iii_call.",
            )
            .into(),
        },
    }
}

async fn describe<B: Bus>(
    req: &Request<'_, B>,
    functions: Option<&Value>,
    namespace: Option<&str>,
) -> Answer {
    let ids: Option<Vec<&str>> = functions
        .and_then(Value::as_array)
        .and_then(|ids| ids.iter().map(Value::as_str).collect());
    let Some(ids) = ids.filter(|ids| (1..=MAX_DESCRIBED).contains(&ids.len())) else {
        return error(format!(
            "functions must be a list of 1 to {MAX_DESCRIBED} function ids."
        ))
        .into();
    };
    let mut input = json!({ "function_ids": ids });
    if let Some(namespace) = namespace {
        input["namespace"] = json!(namespace);
    }
    match lookup(req, DESCRIBE, input).await {
        Ok(contracts) => Answer {
            described: contracts["functions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|contract| Typed::from_contract(contract, namespace))
                .collect(),
            result: ok(contracts.to_string()),
        },
        Err(refusal) => refusal.into(),
    }
}

async fn call<B: Bus>(
    req: &Request<'_, B>,
    function_id: &str,
    namespace: Option<&str>,
    payload: Value,
    description: &str,
) -> Value {
    let mut input = json!({
        "function_id": function_id,
        "arguments": payload,
        "description": description,
        "call_id": req.call_id,
        "wait_ms": WAIT_MS,
    });
    if let Some(namespace) = namespace {
        input["namespace"] = json!(namespace);
    }
    outcome(
        ask(req, CALL, input, CALL_TIMEOUT_MS).await,
        &req.call_id,
        Asked::Call,
    )
}

/// Every call to the harness carries the digest, and none the key.
async fn ask<B: Bus>(
    req: &Request<'_, B>,
    function_id: &str,
    mut input: Value,
    timeout_ms: u64,
) -> Result<Value, BusError> {
    input["key_digest"] = json!(req.digest);
    keys::ask(req.bus, function_id, input, timeout_ms).await
}

async fn lookup<B: Bus>(
    req: &Request<'_, B>,
    function_id: &str,
    input: Value,
) -> Result<Value, Value> {
    ask(req, function_id, input, LOOKUP_TIMEOUT_MS)
        .await
        .map_err(|e| {
            refused(&e, Asked::Lookup)
                .unwrap_or_else(|| error(format!("The harness did not answer. {e}")))
        })
}

/// What a request was for: it decides what is certain once it is refused.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Lookup,
    Call,
    Result,
}

/// Errors that need no second look with `iii_result`. None of them says that
/// nothing ran: the same call may have been sent before, and one that was
/// waiting goes on when its turn ends.
fn refused(e: &BusError, asked: Asked) -> Option<Value> {
    // About the arguments, before anything else is done with them.
    if let Some((_, why)) = e.message.split_once("harness/invalid_request: ") {
        return Some(error(why));
    }
    let why = match e.code.as_str() {
        NO_TURN => {
            "This chat has no running turn. Its iii tools work again once the next turn has started."
        }
        REFUSED => "This chat's key is no longer valid. Go on without the iii tools.",
        "tools.call_id_taken" => return Some(error(e.message.clone())),
        "tools.unknown_call" if asked == Asked::Result => return Some(error(e.message.clone())),
        // Not a function the agent named: that one is not `harness::tools::*`.
        _ if e.is_missing_function() && e.message.contains("harness::tools::") => {
            "The harness of this system has no tools for chats. Go on without the iii tools."
        }
        _ => return None,
    };
    // The harness checks the key and the turn before it starts a call.
    let started_nothing = asked == Asked::Call && [NO_TURN, REFUSED].contains(&e.code.as_str());
    Some(error(match asked {
        Asked::Lookup => why.to_owned(),
        _ if started_nothing => format!(
            "{why} This request started nothing. If you sent the same call before, it may have run then: check what it did before you repeat it."
        ),
        _ => format!("{why} The call may have run: check what it did before you repeat it."),
    }))
}

/// What the harness said about a call, as the agent reads it.
fn outcome(answer: Result<Value, BusError>, call_id: &str, asked: Asked) -> Value {
    let answer = match answer {
        Ok(answer) => answer,
        Err(e) => {
            return refused(&e, asked).unwrap_or_else(|| {
                error(format!(
                    "No answer came back, but the call may have run. Ask iii_result with call_id \"{call_id}\" before you try again. {e}"
                ))
            });
        }
    };
    match answer["status"].as_str() {
        Some("done") => {
            let mut content: Vec<Value> = answer["content"]
                .as_array()
                .into_iter()
                .flatten()
                .map(block)
                .collect();
            if content.is_empty() {
                content.push(text(answer["details"].to_string()));
            }
            json!({ "content": content, "isError": answer["is_error"] == true })
        }
        // The reason says whether anything ran, where the harness knows it.
        Some("denied") => {
            let reason = answer["reason"].as_str().unwrap_or_default();
            error(format!("Refused. {reason}").trim_end())
        }
        Some("waiting") => {
            let call_id = answer["call_id"].as_str().unwrap_or(call_id);
            ok(format!(
                "Still waiting: a person has not decided about this call yet, or the function is still running. Do not send the call again. Call iii_result with call_id \"{call_id}\" to get its answer."
            ))
        }
        _ => error(format!(
            "The harness gave an answer this server does not know, and the call may have run. Ask iii_result with call_id \"{call_id}\" before you try again."
        )),
    }
}

/// A block of the harness as one of MCP. What MCP has no form for stays JSON.
fn block(block: &Value) -> Value {
    let field = |name: &str| block[name].as_str();
    match (field("type"), field("text"), field("data"), field("mime")) {
        (Some("text"), Some(body), _, _) => text(body.to_owned()),
        (Some("image"), _, Some(data), Some(mime)) => {
            json!({ "type": "image", "data": data, "mimeType": mime })
        }
        _ => text(block.to_string()),
    }
}

fn text(text: String) -> Value {
    json!({ "type": "text", "text": text })
}

fn ok(body: String) -> Value {
    json!({ "content": [text(body)], "isError": false })
}

pub(super) fn error(message: impl Into<String>) -> Value {
    json!({ "content": [text(message.into())], "isError": true })
}
