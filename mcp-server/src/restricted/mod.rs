//! An opt-in transport for exactly the functions an operator lists. The client bearer terminates here, before
//! any engine request. The normal gateway and observer routes are never
//! registered in this mode.
mod credentials;
mod grant;
mod skills;
#[cfg(test)]
mod tests;
mod tools;

use self::grant::Grant;
use crate::bus::Bus;
use crate::config::McpConfig;
use crate::handler::{PROTOCOL_VERSION, SESSION_HEADER};
use crate::jsonrpc::{self, JsonRpcResponseId, json_rpc_error, json_rpc_success};
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::any};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    net::Ipv4Addr,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    port: u16,
    #[serde(default)]
    public_host: Option<String>,
    #[serde(skip)]
    skills: BTreeMap<String, String>,
    clients_function: String,
    guard_function: String,
    // Exact function id -> expected worker name. No wildcard grants.
    // A read must also be marked as one in its own registration.
    #[serde(default)]
    reads: BTreeMap<String, String>,
    // Offered on the operator's word alone, writes among them.
    #[serde(default)]
    calls: BTreeMap<String, String>,
    #[serde(default = "default_call_timeout_secs")]
    call_timeout_secs: u64,
    #[serde(default)]
    hints: BTreeMap<String, Vec<String>>,
}

fn default_call_timeout_secs() -> u64 {
    15
}

impl Policy {
    fn owner(&self, id: &str) -> Option<&String> {
        self.reads.get(id).or_else(|| self.calls.get(id))
    }

    fn offered(&self) -> impl Iterator<Item = (&String, &String)> {
        self.reads.iter().chain(&self.calls)
    }
}

#[derive(PartialEq, Eq)]
struct Principal {
    id: String,
    digest: String,
}

struct Server<B> {
    bus: Arc<B>,
    policy: Policy,
    sessions: Mutex<HashMap<String, (Principal, Instant)>>,
    authentication: Mutex<Option<(Instant, Arc<Value>)>>,
    requests: Arc<tokio::sync::Semaphore>,
    accounts: Mutex<HashMap<String, std::sync::Weak<tokio::sync::Semaphore>>>,
    idle: Duration,
    limit: usize,
}

fn one<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

// Match the configured HTTPS authority literally, except that port 443 is optional.
fn valid_public_host(authority: &str) -> bool {
    let name = match authority.split_once(':') {
        Some((name, port)) => {
            if !port
                .parse::<u16>()
                .is_ok_and(|n| n != 0 && n.to_string() == port)
            {
                return false;
            }
            name
        }
        None => authority,
    };
    !name.eq_ignore_ascii_case("localhost")
        && name != "127.0.0.1"
        && name.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn expected_host(policy: &Policy, req: &Request) -> bool {
    let Some(host) = one(req.headers(), "host") else {
        return false;
    };
    if req
        .uri()
        .authority()
        .is_some_and(|a| !a.as_str().eq_ignore_ascii_case(host))
    {
        return false;
    }
    let Some(authority) = policy.public_host.as_deref() else {
        return !["forwarded", "x-forwarded-for", "x-forwarded-host"]
            .iter()
            .any(|key| req.headers().contains_key(*key))
            && (host == format!("127.0.0.1:{}", policy.port)
                || host.eq_ignore_ascii_case(&format!("localhost:{}", policy.port)));
    };
    let name = authority.strip_suffix(":443").unwrap_or(authority);
    host.eq_ignore_ascii_case(name)
        || (!name.contains(':')
            && host
                .strip_suffix(":443")
                .is_some_and(|h| h.eq_ignore_ascii_case(name)))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, raw) = one(headers, "authorization")?.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer")
        && raw.len() == 64
        && raw
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
    .then_some(raw)
}

impl<B: Bus> Server<B> {
    // Only overlapping authentication attempts share a lookup. No TTL:
    // a request arriving after that lookup completes reads the list again.
    // A failed lookup replaces the previous result with an empty response.
    async fn clients(&self, started: Instant) -> Arc<Value> {
        let mut slot = self.authentication.lock().await;
        if let Some((finished, answer)) = slot.as_ref()
            && *finished > started
        {
            return answer.clone();
        }
        let answer = Arc::new(
            self.bus
                .call(
                    &self.policy.clients_function,
                    json!({"supports_functions": true}),
                    Some(3000),
                )
                .await
                .unwrap_or(Value::Null),
        );
        *slot = Some((Instant::now(), answer.clone()));
        answer
    }
    async fn authenticate(&self, raw: &str) -> Option<(Principal, Grant)> {
        let digest = format!("{:x}", Sha256::digest(raw.as_bytes()));
        let result = self.clients(Instant::now()).await;
        let mut found = None;
        for client in result["clients"].as_array()? {
            let Some(stored) = client["digest"].as_str() else {
                continue;
            };
            if bool::from(stored.as_bytes().ct_eq(digest.as_bytes())) {
                let id = client["id"].as_str()?;
                if id.is_empty()
                    || found.is_some()
                    || client.get("active").is_some_and(|v| v != true)
                {
                    return None;
                }
                found = Some((id.to_owned(), Grant::from_client(client)?));
            }
        }
        let (id, grant) = found?;
        Some((Principal { id, digest }, grant))
    }
}

async fn endpoint<B: Bus + 'static>(
    State(server): State<Arc<Server<B>>>,
    req: Request,
) -> Response {
    if !expected_host(&server.policy, &req)
        || req.headers().contains_key("origin")
        || req.uri().query().is_some()
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (parts, body) = req.into_parts();
    let Some(token) = bearer(&parts.headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some((principal, grant)) = server.authenticate(token).await else {
        tracing::warn!("MCP authentication refused");
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // Slow clients cannot retain the authentication lock or occupy the
    // entire request pool. Remove inactive account limits as they drain.
    let account = {
        let mut limits = server.accounts.lock().await;
        limits.retain(|_, limit| limit.strong_count() > 0);
        let limit = limits.entry(principal.id.clone()).or_default();
        limit.upgrade().unwrap_or_else(|| {
            let slots = Arc::new(tokio::sync::Semaphore::new(16));
            *limit = Arc::downgrade(&slots);
            slots
        })
    };
    let (Ok(local), Ok(global)) = (
        account.try_acquire_owned(),
        server.requests.clone().try_acquire_owned(),
    ) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let bytes =
        match tokio::time::timeout(Duration::from_secs(10), to_bytes(body, 128 * 1024)).await {
            Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
            Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
            Ok(Ok(bytes)) => bytes,
        };
    let sid = one(&parts.headers, SESSION_HEADER).map(String::from);
    if parts.headers.contains_key(SESSION_HEADER) && sid.is_none() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(sid) = &sid {
        let mut sessions = server.sessions.lock().await;
        let Some((owner, last)) = sessions.get_mut(sid) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if *owner != principal || last.elapsed() >= server.idle {
            return StatusCode::NOT_FOUND.into_response();
        }
        *last = Instant::now();
        if parts.method == Method::DELETE {
            tracing::info!(client_id=%principal.id,"restricted MCP session closed");
            sessions.remove(sid);
            return StatusCode::OK.into_response();
        }
    }
    if parts.method != Method::POST {
        return (StatusCode::METHOD_NOT_ALLOWED, [("allow", "POST, DELETE")]).into_response();
    }
    let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(rpc) = jsonrpc::is_json_rpc_request(&body)
        .then(|| jsonrpc::parse_json_rpc_request(&body))
        .flatten()
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // A client must never pass its bearer on as an argument or JSON-RPC id.
    if body.to_string().contains(token) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let init = rpc.method == "initialize";
    if init == sid.is_some() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(id) = rpc.id.map(JsonRpcResponseId::Id) else {
        return StatusCode::ACCEPTED.into_response();
    };
    if init {
        let mut sessions = server.sessions.lock().await;
        sessions.retain(|_, (_, t)| t.elapsed() < server.idle);
        let used = sessions
            .values()
            .filter(|(p, _)| p.id == principal.id)
            .count();
        if sessions.len() >= server.limit || used >= server.limit.div_ceil(2) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let sid = Uuid::new_v4().to_string();
        tracing::info!(client_id=%principal.id,"restricted MCP session opened");
        sessions.insert(sid.clone(), (principal, Instant::now()));
        let instructions = if grant.offers_skills() {
            "Search for available functions, describe an exact id before calling, and use skills for worker guidance. A refusal is final unless it says when to try again. Never supply credentials."
        } else {
            "Search for available functions and describe an exact id before calling. A refusal is final unless it says when to try again. Never supply credentials."
        };
        return ([(SESSION_HEADER,sid)],Json(json_rpc_success(id,json!({
            "protocolVersion":PROTOCOL_VERSION,"capabilities":{"tools":{}},
            "serverInfo":{"name":env!("CARGO_PKG_NAME"),"version":env!("CARGO_PKG_VERSION")},
            "instructions":instructions
        })))).into_response();
    }
    // Do not pass the transport session capability into logs or hook payloads.
    let session = format!(
        "mcp-{:x}",
        Sha256::digest(sid.unwrap_or_default().as_bytes())
    );
    let value = match rpc.method.as_str() {
        "ping" => json!({}),
        "mcp::status" => tools::status(server.bus.as_ref(), &server.policy).await,
        "tools/list" => tools::list(&server.policy, &grant),
        "tools/call" => {
            // A client that hangs up ends its request, not a change already
            // under way. So the call has a task of its own, which keeps its
            // place among the limits and writes the audit line at its end.
            let task = tokio::spawn({
                let (server, token) = (server.clone(), token.to_owned());
                async move {
                    let answer = answer(&server, &principal, &grant, &session, &rpc.params, &token);
                    let answer = answer.await;
                    drop((local, global));
                    answer
                }
            });
            match task.await {
                Ok(value) => value,
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
        _ => {
            return Json(json_rpc_error(
                id,
                jsonrpc::METHOD_NOT_FOUND,
                "Unknown method",
            ))
            .into_response();
        }
    };
    Json(json_rpc_success(id, value)).into_response()
}

/// The result of one tool, as a client may see it, with its audit line.
async fn answer<B: Bus>(
    server: &Server<B>,
    principal: &Principal,
    grant: &Grant,
    session: &str,
    params: &Value,
    token: &str,
) -> Value {
    let id = params["arguments"]["function_id"].as_str();
    // Only the operator-supplied account id and manifest ids are safe to
    // log. Unknown names and arbitrary input stay out.
    let tool = params["name"]
        .as_str()
        .filter(|name| matches!(*name, "search" | "describe" | "skills" | "call"))
        .unwrap_or("unknown");
    let function = id
        .filter(|id| server.policy.owner(id).is_some())
        .unwrap_or_default();
    // Before it runs too: a server that is stopped meanwhile writes no second line.
    if tool == "call" {
        tracing::info!(client_id=%principal.id,tool,function,"restricted call started");
    }
    let result = tools::run(server.bus.as_ref(), &server.policy, grant, session, params).await;
    // Without its answer, a change must not look like one that failed.
    let called = params["name"] == "call";
    let changed = called && id.is_some_and(|id| server.policy.calls.contains_key(id));
    let withheld = |what: &str| {
        let ran = if changed { "It ran. " } else { "" };
        (format!("{ran}{what}"), true)
    };
    let (text, error) = match result {
        // Far too large already, so it is not searched for credentials first.
        Ok(value) if value.to_string().len() > 10 * MOST_TEXT => {
            withheld("Result too large. Ask for less.")
        }
        Ok(value) => {
            // Schemas and instructions name fields such as `password`.
            let value = if called {
                credentials::redact(value)
            } else {
                Some(value)
            };
            match value.map(|value| value.to_string()) {
                Some(text) if text.contains(token) => withheld("Sensitive result withheld."),
                Some(text) if text.len() > MOST_TEXT => withheld("Result too large. Ask for less."),
                Some(text) => (text, false),
                None => withheld("Sensitive result withheld."),
            }
        }
        // The reason can hold words of the guard or the function. Cut them
        // last, so that no part of the bearer is left.
        Err(reason) if reason.contains(token) => {
            let known = [tools::MAY_HAVE_RUN, tools::FAILED];
            let said = known.into_iter().find(|said| reason.starts_with(said));
            (said.unwrap_or(tools::DENIED).to_string(), true)
        }
        Err(reason) => (reason.chars().take(500).collect(), true),
    };
    tracing::info!(client_id=%principal.id,tool,function,error,"restricted tool request");
    json!({"content":[{"type":"text","text":text}],"isError":error})
}

/// The longest answer a client gets, in bytes.
const MOST_TEXT: usize = 100_000;

/// Requests at once. A call can take minutes: room for eight busy accounts.
const REQUESTS: u32 = 128;

/// What the lookups and policy checks before a call can take at most.
const CHECKS: Duration = Duration::from_secs(40);

/// Only the verified, in-memory snapshot can be served.
pub struct Bundle(Policy);

pub fn verify_bundle(cfg: &McpConfig, path: &Path, digest: &str) -> anyhow::Result<Bundle> {
    let policy = skills::load(path, digest)?;
    anyhow::ensure!(
        policy.port != 0
            && policy.public_host.as_deref().is_none_or(valid_public_host)
            && policy.guard_function != policy.clients_function
            && policy.guard_function != "approval::gate"
            && policy.guard_function != "approval::evaluate"
            && !policy.guard_function.is_empty()
            && !policy.clients_function.is_empty()
            && policy.offered().next().is_some()
            && policy.reads.keys().all(|id| !policy.calls.contains_key(id))
            // An approval must never be within reach of the client that needs it.
            && policy.calls.keys().all(|id| !id.starts_with("approval::"))
            && (1..=600).contains(&policy.call_timeout_secs)
            && policy
                .offered()
                .all(|(id, owner)| skills::valid_id(owner)
                    && id.contains("::")
                    && !id.contains(['*', '/'])
                    && id != &policy.clients_function
                    && id != &policy.guard_function)
            && cfg.api_path == "/mcp"
            && cfg.middleware_function_ids.is_empty()
            && cfg.allowed_origins.is_empty()
            && cfg.max_sessions > 0
            && cfg.session_idle_ttl_secs > 0,
        "invalid restricted mode configuration"
    );
    Ok(Bundle(policy))
}

pub async fn serve(
    bus: Arc<iii_sdk::IIIClient>,
    cfg: &McpConfig,
    Bundle(policy): Bundle,
) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, policy.port)).await?;
    let server = Arc::new(Server {
        bus,
        policy,
        sessions: Mutex::default(),
        authentication: Mutex::default(),
        accounts: Mutex::default(),
        requests: Arc::new(tokio::sync::Semaphore::new(REQUESTS as usize)),
        idle: Duration::from_secs(cfg.session_idle_ttl_secs),
        limit: cfg.max_sessions,
    });
    let status = tools::status(server.bus.as_ref(), &server.policy).await;
    let message = status["message"].as_str().unwrap_or_default();
    if status["ready"] == true {
        tracing::info!("mcp::status {message}");
    } else {
        tracing::warn!("mcp::status {message}");
    }
    let app = Router::new()
        .route("/mcp", any(endpoint))
        .with_state(server.clone());
    let longest = Duration::from_secs(server.policy.call_timeout_secs) + CHECKS;
    serve_until(listener, app, &server.requests, longest, stopped()).await
}

/// Serves until `stop`, then lets what is under way finish: open requests,
/// and calls whose client hung up, which keep their place until they have
/// written their audit line. `longest` ends both waits, since a client that
/// never reads its answer would hold a connection open for good.
async fn serve_until(
    listener: tokio::net::TcpListener,
    app: Router,
    requests: &tokio::sync::Semaphore,
    longest: Duration,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let (tell, told) = tokio::sync::oneshot::channel();
    let serving = axum::serve(listener, app).with_graceful_shutdown(async move {
        stop.await;
        let _ = tell.send(());
    });
    tokio::select! {
        served = async {
            serving.await?;
            let _ = requests.acquire_many(REQUESTS).await;
            anyhow::Ok(())
        } => served,
        Ok(()) = async {
            told.await?;
            tokio::time::sleep(longest).await;
            anyhow::Ok(())
        } => {
            tracing::warn!("stopped with requests still open");
            Ok(())
        }
    }
}

/// Ctrl-C, or SIGTERM as a supervisor sends it.
async fn stopped() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
