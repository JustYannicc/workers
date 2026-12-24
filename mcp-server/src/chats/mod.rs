//! MCP for the chats iii starts, on a loopback listener of its own.
//!
//! The endpoint grants nothing by itself. It takes a chat's key, asks the
//! harness about its digest on every request, and passes each call on for the
//! harness to decide. The `http` worker is not involved: its traces would hold
//! the key.

mod client;
mod keys;
mod names;
mod registration;
mod reply;
mod state;
#[cfg(test)]
mod tests;
mod tools;

use std::net::Ipv4Addr;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Semaphore};

use self::keys::{Check, Key};
use self::reply::Done;
use self::state::Chats;
use crate::bus::Bus;
use crate::handler::{PROTOCOL_VERSION, SESSION_HEADER};
use crate::jsonrpc::{
    INVALID_PARAMS, INVALID_REQUEST, JsonRpcId, JsonRpcRequest, JsonRpcResponseId,
    METHOD_NOT_FOUND, json_rpc_error, json_rpc_success,
};
use crate::local_http::{self, Accounts, one};

pub use self::registration::{ENDPOINT_FUNCTION_ID, endpoint_schemas, register_unserved, start};

const PATH: &str = "/mcp";
/// What the MCP SDKs call a session the server does not know (any more).
const SESSION_NOT_FOUND: i64 = -32_001;
/// Arguments may hold a whole file.
const MAX_BODY: usize = 2 * 1024 * 1024;
const MAX_RESULT: usize = 8 * 1024 * 1024;
/// Requests at once: of one chat, of all of them, and still being checked. A
/// call that waits for a person holds its slot.
const PER_CHAT: usize = 16;
const IN_ALL: usize = 512;
const CHECKS: usize = 32;

struct Server<B> {
    bus: Arc<B>,
    /// The one Host a request may name: `127.0.0.1:<port>`.
    authority: String,
    chats: Mutex<Chats>,
    accounts: Accounts,
    requests: Arc<Semaphore>,
    checks: Semaphore,
}

impl<B: Bus + 'static> Server<B> {
    fn new(bus: Arc<B>, port: u16) -> Arc<Self> {
        Arc::new(Self {
            bus,
            authority: format!("{}:{port}", Ipv4Addr::LOCALHOST),
            chats: Mutex::default(),
            accounts: Mutex::default(),
            requests: Arc::new(Semaphore::new(IN_ALL)),
            checks: Semaphore::new(CHECKS),
        })
    }

    fn url(&self) -> String {
        format!("http://{}{PATH}", self.authority)
    }

    async fn serve(self: Arc<Self>, listener: TcpListener) -> std::io::Result<()> {
        let app = Router::new()
            .route(PATH, any(endpoint::<B>))
            .with_state(self);
        axum::serve(listener, app).await
    }
}

/// A refusal says nothing but its status.
async fn endpoint<B: Bus + 'static>(
    State(server): State<Arc<Server<B>>>,
    req: Request,
) -> Response {
    match answer(server, req).await {
        Ok(response) => response,
        Err(status) => status.into_response(),
    }
}

async fn answer<B: Bus + 'static>(
    server: Arc<Server<B>>,
    req: Request,
) -> Result<Response, StatusCode> {
    if local_http::host(&req) != Some(server.authority.as_str())
        || local_http::forwarded(req.headers())
        || req.headers().contains_key("origin")
        || req.uri().query().is_some()
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let (parts, body) = req.into_parts();
    let key = local_http::bearer(&parts.headers)
        .and_then(Key::parse)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let digest = key.digest();
    let checked = {
        let _slot = server
            .checks
            .acquire()
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        keys::check(server.bus.as_ref(), &digest).await
    };
    match checked {
        Check::Valid => {}
        Check::Refused => {
            server.chats.lock().await.forget(&digest);
            tracing::warn!("a chat's key was refused");
            return Err(StatusCode::UNAUTHORIZED);
        }
        Check::Unknown(why) => {
            tracing::warn!(%why, "the harness did not check a chat's key");
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
    }
    let account = local_http::account_slots(&server.accounts, &digest, PER_CHAT).await;
    let (Ok(own), Ok(shared)) = (
        account.try_acquire_owned(),
        server.requests.clone().try_acquire_owned(),
    ) else {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    };
    let bytes = local_http::read_body(body, MAX_BODY).await?;

    let session = one(&parts.headers, SESSION_HEADER).map(String::from);
    if session.is_none() && parts.headers.contains_key(SESSION_HEADER) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let reloads_tools = match &session {
        None => false,
        Some(session) => {
            let entered = server.chats.lock().await.enter(&digest, session);
            let Some(reloads_tools) = entered else {
                // After a restart too: the client then sends initialize again.
                let refusal = json_rpc_error(
                    JsonRpcResponseId::Null,
                    SESSION_NOT_FOUND,
                    "Session not found",
                );
                return Ok((StatusCode::NOT_FOUND, Json(refusal)).into_response());
            };
            reloads_tools
        }
    };
    match (parts.method, &session) {
        (Method::POST, _) => {}
        (Method::DELETE, Some(session)) => {
            server.chats.lock().await.close(&digest, session);
            return Ok(StatusCode::OK.into_response());
        }
        _ => {
            return Ok(
                (StatusCode::METHOD_NOT_ALLOWED, [("allow", "POST, DELETE")]).into_response(),
            );
        }
    }

    let (body, rpc) = local_http::rpc_message(&bytes).ok_or(StatusCode::BAD_REQUEST)?;
    // An argument is kept in traces and shown on cards. The id may hold the
    // key as well, so the refusal does not repeat it.
    if key.is_in(&body.to_string()) {
        let refusal = json_rpc_error(
            JsonRpcResponseId::Null,
            INVALID_PARAMS,
            "This request holds the chat's own key. Never pass it on.",
        );
        return Ok((StatusCode::BAD_REQUEST, Json(refusal)).into_response());
    }
    let JsonRpcRequest { method, params, id } = rpc;
    let Some(id) = id else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    let reply_to = JsonRpcResponseId::Id(id.clone());
    let Some(session) = session else {
        return Ok(if method == "initialize" {
            initialize(&server, &digest, &params, reply_to).await
        } else {
            // Also the answer to a client that first asks for revision
            // 2026-07-28 (`server/discover`). On a 400 whose error is none of
            // that revision's own it falls back to `initialize`.
            let refusal = json_rpc_error(reply_to, INVALID_REQUEST, "Send initialize first.");
            (StatusCode::BAD_REQUEST, Json(refusal)).into_response()
        });
    };
    let result = match method.as_str() {
        "ping" => json!({}),
        "tools/list" => {
            let mut listed = tools::gateway();
            if reloads_tools {
                let chats = server.chats.lock().await;
                listed.extend(chats.typed(&digest).iter().map(|tool| tool.listing()));
            }
            json!({ "tools": listed })
        }
        "tools/call" => {
            let progress = params["_meta"].get("progressToken").cloned();
            let work = async move {
                let _slots = (own, shared);
                let call = Call {
                    key,
                    digest,
                    session,
                    reloads_tools,
                    id,
                };
                call.run(&server, &params).await
            };
            return Ok(if reply::takes_stream(&parts.headers) {
                reply::stream(work, progress)
            } else {
                reply::plain(work).await
            });
        }
        _ => {
            let refusal = json_rpc_error(reply_to, METHOD_NOT_FOUND, "Unknown method");
            return Ok(Json(refusal).into_response());
        }
    };
    Ok(Json(json_rpc_success(reply_to, result)).into_response())
}

async fn initialize<B: Bus>(
    server: &Server<B>,
    digest: &str,
    params: &Value,
    reply_to: JsonRpcResponseId,
) -> Response {
    let reloads_tools = client::reloads_tools(params);
    let instructions = tools::instructions(server.bus.as_ref(), digest).await;
    let session = server.chats.lock().await.open(digest, reloads_tools);
    let result = json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": reloads_tools } },
        "serverInfo": { "name": "iii-chat", "version": env!("CARGO_PKG_VERSION") },
        "instructions": instructions,
    });
    (
        [(SESSION_HEADER, session)],
        Json(json_rpc_success(reply_to, result)),
    )
        .into_response()
}

/// One `tools/call` that passed every check.
struct Call {
    key: Key,
    digest: String,
    session: String,
    reloads_tools: bool,
    id: JsonRpcId,
}

impl Call {
    async fn run<B: Bus>(self, server: &Server<B>, params: &Value) -> Done {
        let typed = server.chats.lock().await.typed(&self.digest).to_vec();
        let request = tools::Request {
            bus: server.bus.as_ref(),
            digest: &self.digest,
            call_id: tools::call_id(&self.session, &self.id, params),
            typed: &typed,
        };
        let mut answer = tools::run(&request, params).await;
        let text = answer.result.to_string();
        if self.key.is_in(&text) {
            answer =
                tools::error("The answer holds this chat's own key, so it is withheld. If this was a call, it may have run: check before you repeat it.").into();
        } else if text.len() > MAX_RESULT {
            answer =
                tools::error("The answer is too large, so it is withheld. If this was a call, it may have run: check before you repeat it.").into();
        }
        let tools_changed = self.reloads_tools
            && !answer.described.is_empty()
            && server
                .chats
                .lock()
                .await
                .describe(&self.digest, answer.described);
        Done {
            rpc: json_rpc_success(JsonRpcResponseId::Id(self.id), answer.result),
            tools_changed,
        }
    }
}
