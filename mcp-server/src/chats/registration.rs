//! `mcp-server::chat::endpoint`: where a harness adapter asks for the URL.
//!
//! The harness takes a bare digest only from the connection that registered
//! this function, so it is registered on the connection that makes the
//! `harness::*` calls.

use std::net::Ipv4Addr;
use std::num::NonZeroU16;
use std::sync::Arc;

use anyhow::Context;
use iii_sdk::{IIIClient, RegisterFunction, errors::Error};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use uuid::Uuid;

use super::Server;
use super::keys::{self, Check, REFUSED};
use super::tools;
use crate::bus::Bus;

pub const ENDPOINT_FUNCTION_ID: &str = "mcp-server::chat::endpoint";
const UNAVAILABLE: &str = "chat_endpoint.unavailable";
const PROBE_TIMEOUT_MS: u64 = 5_000;

/// Its input and its answer.
pub fn endpoint_schemas() -> (Value, Value) {
    (
        json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        json!({
            "type": "object",
            "properties": { "url": { "type": "string" } },
            "required": ["url"],
            "additionalProperties": false,
        }),
    )
}

/// Never on another port than the configured one: agents that run on keep the
/// address they were started with.
pub(super) async fn listen(port: NonZeroU16) -> anyhow::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port.get()))
        .await
        .with_context(|| {
            format!(
                "mcp-server: cannot listen on 127.0.0.1:{port} for the chats iii starts. If another program or another mcp-server uses that port, set a different chat_port in config.yaml, or `chats: never` in the one that is not meant to serve chats"
            )
        })
}

/// Listen on loopback, then register the function that says where.
pub async fn start(iii: &Arc<IIIClient>, port: NonZeroU16) -> anyhow::Result<()> {
    let listener = listen(port).await?;
    let server = Server::new(iii.clone(), port.get());
    tracing::info!(url = %server.url(), "serving MCP to the chats iii starts");
    register(iii, Some(server.clone()));
    tokio::spawn(async move {
        if let Err(error) = server.serve(listener).await {
            tracing::error!(%error, "the MCP endpoint for chats stopped");
        }
    });
    Ok(())
}

/// Only so that the published interface lists the function.
pub fn register_unserved(iii: &Arc<IIIClient>) {
    register(iii, None);
}

fn register(iii: &Arc<IIIClient>, server: Option<Arc<Server<IIIClient>>>) {
    let (request, response) = endpoint_schemas();
    iii.register_function(
        ENDPOINT_FUNCTION_ID,
        RegisterFunction::new_async(move |_: Value| {
            let server = server.clone();
            async move {
                let url = match server {
                    Some(server) => usable_url(&server).await,
                    None => Err("this mcp-server serves nothing".into()),
                };
                url.map(|url| json!({ "url": url })).map_err(|message| Error::Remote {
                    code: UNAVAILABLE.into(),
                    message,
                    stacktrace: None,
                })
            }
        })
        .request_format(request)
        .response_format(response)
        .metadata(json!({ "internal": true }))
        .description("Where a chat's agent reaches iii's functions over MCP, with its chat's key. An error means: start the agent without them."),
    );
}

/// The URL, if the harness answers this connection about keys and tools. A
/// digest nobody holds must be refused by name: anything else (no such
/// function, forbidden by rbac-proxy) would give the agent a server that never
/// works. One case stays unseen: behind a middleware of rbac-proxy the harness
/// refuses every key in the same words.
pub(super) async fn usable_url<B: Bus + 'static>(server: &Server<B>) -> Result<String, String> {
    let nobody = keys::sha256(Uuid::new_v4().as_bytes());
    match keys::check(server.bus.as_ref(), &nobody).await {
        Check::Refused => {}
        Check::Valid => return Err("the harness takes any key".into()),
        Check::Unknown(why) => return Err(format!("the harness does not check keys: {why}")),
    }
    let input = json!({ "key_digest": nobody, "query": "" });
    match keys::ask(server.bus.as_ref(), tools::SEARCH, input, PROBE_TIMEOUT_MS).await {
        Err(e) if e.code == REFUSED => Ok(server.url()),
        Err(e) => Err(format!("the harness has no tools for chats: {e}")),
        Ok(_) => Err("the harness gives its tools to any key".into()),
    }
}
