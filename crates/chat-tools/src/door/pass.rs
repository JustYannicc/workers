//! One request: what it may look like, and how it is passed on with the key.

use std::sync::Arc;

use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::net::TcpStream;

use super::{Chat, Closed, Inner, Visit};
use crate::ChatTools;

pub(super) const PATH: &str = "/chat/";
/// Above what the endpoint takes, so that the endpoint is the one to say so.
const MAX_BODY: usize = 8 * 1024 * 1024;

pub(super) type Body = UnsyncBoxBody<Bytes, hyper::Error>;

pub(super) async fn answer(
    door: &Arc<Inner>,
    visit: &Visit,
    request: Request<Incoming>,
) -> Response<Body> {
    let Some(chat) = addressed(door, &request) else {
        door.log_refused(None, "the request is not one of an agent");
        return forbidden();
    };
    if !door.is_agent(visit, &chat).await {
        return forbidden();
    }
    if ![Method::POST, Method::DELETE].contains(request.method()) {
        let mut refused = said(StatusCode::METHOD_NOT_ALLOWED, "");
        let allowed = HeaderValue::from_static("POST, DELETE");
        refused.headers_mut().insert(header::ALLOW, allowed);
        return refused;
    }
    let (parts, body) = request.into_parts();
    let Ok(body) = Limited::new(body, MAX_BODY).collect().await else {
        return closing(said(StatusCode::PAYLOAD_TOO_LARGE, ""));
    };
    let body = body.to_bytes();
    if parts.method == Method::POST
        && let Err(why) = is_an_agents(&body, chat.mark)
    {
        door.log_refused(Some(&chat), why);
        // No words: a program that sends something else may act on them.
        return closing(said(StatusCode::BAD_REQUEST, ""));
    }
    let tools = match chat.tools(&door.call).await {
        Ok(tools) => tools,
        Err(closed) => {
            tracing::debug!(session = %chat.session_id, ?closed, "a request to iii's tools was not passed on");
            return said(StatusCode::SERVICE_UNAVAILABLE, words(&closed));
        }
    };
    let request = Passed {
        method: parts.method,
        headers: picked(&parts.headers, &REQUEST),
        body,
    };
    pass(door, &chat, tools, &request).await
}

/// The chat a request names. Only as an agent asks: at this address, for a
/// chat's path and nothing after it, and not from a web page.
fn addressed(door: &Inner, request: &Request<Incoming>) -> Option<Arc<Chat>> {
    let (headers, uri) = (request.headers(), request.uri());
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next()?.as_bytes();
    if host != door.host().as_bytes()
        || hosts.next().is_some()
        || headers.contains_key(header::ORIGIN)
        || uri.query().is_some()
        || uri.authority().is_some()
    {
        return None;
    }
    let id = uri.path().strip_prefix(PATH)?;
    super::lock(&door.chats).get(id).cloned()
}

/// Whether an agent sends this for itself. The right process may also send what
/// a project's files tell it to, such as an event to a hook's address: that is no
/// message of MCP. And it may call a tool for them: then it doesn't carry `mark`.
/// Only a sign, since code inside the agent could forge it: the approval gate
/// decides about each call as if nobody had been asked.
fn is_an_agents(body: &[u8], mark: Option<&str>) -> Result<(), &'static str> {
    let message: Value = serde_json::from_slice(body).unwrap_or_default();
    let method = message["method"].as_str();
    let (Some(method), "2.0") = (method, message["jsonrpc"].as_str().unwrap_or_default()) else {
        return Err("it sent no message of MCP");
    };
    match mark {
        Some(mark) if method == "tools/call" => match message["params"]["_meta"][mark].as_str() {
            Some(id) if !id.is_empty() => Ok(()),
            _ => Err("a tool call that is not its model's"),
        },
        _ => Ok(()),
    }
}

/// For the agent, which the person may ask.
fn words(closed: &Closed) -> &'static str {
    match closed {
        Closed::NoTurn => "iii's tools answer only while a turn of this chat runs.",
        Closed::NoGate => "The approval gate, which this chat relies on, is not running.",
        Closed::NoTools(_) => "iii's tools are not available now.",
    }
}

struct Passed {
    method: Method,
    headers: HeaderMap,
    body: Bytes,
}

/// Sends the request to the endpoint, and once more only if it was not reached
/// and has another address now: no request goes out twice.
async fn pass(door: &Inner, chat: &Chat, mut tools: ChatTools, request: &Passed) -> Response<Body> {
    let unavailable = || {
        said(
            StatusCode::SERVICE_UNAVAILABLE,
            "iii's tools are not available now.",
        )
    };
    let stream = match reach(&tools.url).await {
        Ok(stream) => stream,
        Err(error) => {
            let now = crate::endpoint(|function, payload| (door.call)(function, payload)).await;
            let Some(url) = now.ok().filter(|url| *url != tools.url) else {
                tracing::warn!(session = %chat.session_id, %error, "the endpoint of iii's tools was not reached");
                return unavailable();
            };
            tools.url = url;
            chat.moved(&tools);
            match reach(&tools.url).await {
                Ok(stream) => stream,
                Err(error) => {
                    tracing::warn!(session = %chat.session_id, %error, "the endpoint of iii's tools was not reached");
                    return unavailable();
                }
            }
        }
    };
    let Some(answer) = send(stream, &tools, request).await else {
        tracing::warn!(session = %chat.session_id, "the endpoint of iii's tools did not answer");
        return unavailable();
    };
    let status = answer.status();
    if status == StatusCode::UNAUTHORIZED {
        tracing::warn!(session = %chat.session_id, "the endpoint of iii's tools takes the chat's key no more");
        chat.refused_by_endpoint(&tools);
        return said(StatusCode::SERVICE_UNAVAILABLE, words(&Closed::NoTurn));
    }
    if status.is_redirection() || status.is_informational() {
        tracing::warn!(session = %chat.session_id, %status, "the endpoint of iii's tools gave an answer that is not passed on");
        return said(StatusCode::BAD_GATEWAY, "");
    }
    let (parts, body) = answer.into_parts();
    let mut passed = Response::new(body.boxed_unsync());
    *passed.status_mut() = status;
    *passed.headers_mut() = picked(&parts.headers, &RESPONSE);
    passed
}

async fn reach(url: &str) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect(authority(url)).await?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// Host and port. The address is one on this computer over `http`
/// (`crate::endpoint`).
fn authority(url: &str) -> String {
    let uri: Uri = url.parse().unwrap_or_default();
    let host = uri.host().unwrap_or_default();
    format!("{host}:{}", uri.port_u16().unwrap_or(80))
}

async fn send(
    stream: TcpStream,
    tools: &ChatTools,
    request: &Passed,
) -> Option<Response<Incoming>> {
    let uri: Uri = tools.url.parse().ok()?;
    let mut key = HeaderValue::try_from(tools.key.bearer()).ok()?;
    key.set_sensitive(true);
    let mut sent = Request::new(Full::new(request.body.clone()));
    *sent.method_mut() = request.method.clone();
    *sent.uri_mut() = uri.path_and_query()?.as_str().parse().ok()?;
    *sent.headers_mut() = request.headers.clone();
    let host = HeaderValue::try_from(uri.authority()?.as_str()).ok()?;
    sent.headers_mut().insert(header::HOST, host);
    sent.headers_mut().insert(header::AUTHORIZATION, key);
    let connected =
        hyper::client::conn::http1::handshake::<_, Full<Bytes>>(TokioIo::new(stream)).await;
    let (mut sender, connection) = connected.ok()?;
    // It ends with the answer, or once nobody reads that.
    tokio::spawn(connection);
    sender.send_request(sent).await.ok()
}

const REQUEST: [HeaderName; 5] = [
    header::ACCEPT,
    header::CONTENT_TYPE,
    header::CONTENT_ENCODING,
    header::USER_AGENT,
    HeaderName::from_static("last-event-id"),
];
const RESPONSE: [HeaderName; 5] = [
    header::ALLOW,
    header::CACHE_CONTROL,
    header::CONTENT_TYPE,
    header::CONTENT_ENCODING,
    header::RETRY_AFTER,
];

/// The headers that are passed on: these, and MCP's own. Whatever the agent
/// sends as its authorization stays here.
fn picked(headers: &HeaderMap, names: &[HeaderName]) -> HeaderMap {
    let passed = headers
        .iter()
        .filter(|(name, _)| names.contains(name) || name.as_str().starts_with("mcp-"));
    let mut picked = HeaderMap::new();
    for (name, value) in passed {
        picked.append(name.clone(), value.clone());
    }
    picked
}

/// It doesn't say what was wrong.
fn forbidden() -> Response<Body> {
    closing(said(StatusCode::FORBIDDEN, ""))
}

fn closing(mut response: Response<Body>) -> Response<Body> {
    let close = HeaderValue::from_static("close");
    response.headers_mut().insert(header::CONNECTION, close);
    response
}

fn said(status: StatusCode, words: &'static str) -> Response<Body> {
    let body = Full::new(Bytes::from_static(words.as_bytes()));
    let mut response = Response::new(body.map_err(|never| match never {}).boxed_unsync());
    *response.status_mut() = status;
    response
}
