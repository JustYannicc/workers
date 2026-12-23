//! Each tool has a closed input shape. Only a function in the operator's
//! manifest can be a target. Discovery cannot grant permission to call it.
use super::{Grant, Policy};
use crate::bus::{Bus, BusError};
use regex::Regex;
use serde_json::{Value, json};
use std::{borrow::Cow, collections::HashSet, sync::LazyLock};

pub(super) type Refusal = Cow<'static, str>;
type Reply = Result<Value, Refusal>;
pub(super) const DENIED: &str =
    "Not available to this client. It cannot approve calls. Nothing ran.";
const CLOSED: &str = "Required agent policy unavailable. Nothing ran.";
const HELD: &str =
    "This call needs a person's approval. This client cannot resume approvals. Nothing ran.";
const INFO: &str = "engine::functions::info";
const PRE: &str = "harness::hook::on-pre-call";
const WITHHELD: &str = "[withheld]";
pub(super) const MAY_HAVE_RUN: &str = "It may have run: check before trying again.";
pub(super) const FAILED: &str = "Failed or timed out.";

/// Text from elsewhere as one line without control characters.
fn one_line(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let words = line.split(' ').filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// Why the guard refused, in its own words, such as which limit was reached
/// and when it resets. Anything else it answers is a plain refusal.
fn refused(guard: &Value) -> Refusal {
    let reason = guard["reason"]
        .as_str()
        .filter(|_| guard["decision"] == "deny")
        .unwrap_or_default();
    // One line of text first, then the check: dropping a character can put
    // together what the check looks for.
    let why = one_line(reason);
    if why.is_empty() || sensitive(&json!(why)) {
        return DENIED.into();
    }
    format!("Refused by this server's policy. {why}").into()
}

/// Why a function gave no result. Its own words help a client correct its
/// input. After a change, trying again could do it twice.
fn failed(error: &BusError, may_change: bool) -> Refusal {
    let said = if may_change { MAY_HAVE_RUN } else { FAILED };
    let why = one_line(&format!("{}: {}", error.code, error.message));
    match redact(json!(why)).as_ref().and_then(Value::as_str) {
        Some(why) => format!("{said} {why}").into(),
        None => said.into(),
    }
}

pub(super) fn list(policy: &Policy, grant: &Grant) -> Value {
    // A client may run a tool marked read-only without asking its user.
    let reads_only = policy.calls.is_empty();
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        let read_only = name != "call" || reads_only;
        json!({
            "name":name,"description":description,"annotations":{"readOnlyHint":read_only},
            "inputSchema":{"type":"object","additionalProperties":false,"properties":properties,"required":required}
        })
    };
    let string = json!({"type":"string","minLength":1});
    let mut tools = vec![
        tool(
            "search",
            "Find functions by capability or worker name. Returns exact function ids and input fields.",
            json!({"query":string,"namespace":string,"offset":{"type":"integer","minimum":0}}),
            &[],
        ),
        tool(
            "describe",
            "Read the input and output schemas of an available function.",
            json!({"function_id":string}),
            &["function_id"],
        ),
        tool(
            "call",
            if reads_only {
                "Call one read by exact function id. No writes, observers, background calls or credentials."
            } else {
                "Call one function by exact id. It can change things: describe it first. No observers, background calls or credentials."
            },
            json!({"function_id":string,"input":{"type":"object"}}),
            &["function_id"],
        ),
        tool(
            "skills",
            "List worker instructions, or read one listed skill by exact id.",
            json!({"id":string}),
            &[],
        ),
    ];
    if !grant.offers_skills() {
        tools.retain(|tool| tool["name"] != "skills");
    }
    json!({"tools":tools})
}

/// How a private key's header ends in PEM, OpenPGP and SSH2 files, and how a
/// PuTTY file starts.
const PRIVATE_KEYS: [&str; 4] = [
    "PRIVATE KEY-----",
    "PRIVATE KEY BLOCK-----",
    "PRIVATE KEY ----",
    "PuTTY-User-Key-File-",
];

fn credential_name(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace(['_', '-'], "");
    matches!(
        key.as_str(),
        "authorization"
            | "cookie"
            | "setcookie"
            | "token"
            | "accesstoken"
            | "refreshtoken"
            | "password"
            | "apikey"
            | "privatekey"
            | "secret"
            | "clientsecret"
            | "idtoken"
    )
}

pub(super) fn sensitive(v: &Value) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, v)| credential_name(k) || sensitive(v)),
        Value::Array(a) => a.iter().any(sensitive),
        Value::String(s) => {
            s.to_ascii_lowercase().contains("bearer ")
                || PRIVATE_KEYS.iter().any(|header| s.contains(header))
                || s.contains("secret://")
        }
        _ => false,
    }
}

/// A `secret://` or `env://` reference names a secret that a worker would
/// resolve, so a client could have it sent somewhere of its choosing.
fn refers_to_secret(v: &Value) -> bool {
    let named = |s: &str| {
        let s = s.to_ascii_lowercase();
        s.contains("secret://") || s.contains("env://")
    };
    match v {
        Value::Object(m) => m.iter().any(|(k, v)| named(k) || refers_to_secret(v)),
        Value::Array(a) => a.iter().any(refers_to_secret),
        Value::String(s) => named(s),
        _ => false,
    }
}

/// An answer without the credentials in it: the value of a field named like
/// one, a bearer and a private key. The rest stays, since a message or a file
/// that mentions one is still worth reading. `None` when a private key starts
/// and its end is not in the same text: the rest of it can be anywhere.
pub(super) fn redact(v: Value) -> Option<Value> {
    static BEARER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\b(bearer)\s+["']?[^\s"'<>\\,]{8,}"#).unwrap());
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?s)-{4,5} ?BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
            r".*?-{4,5} ?END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
        ))
        .unwrap()
    });
    let holds_key = |s: &str| PRIVATE_KEYS.iter().any(|header| s.contains(header));
    match v {
        Value::Object(m) => m
            .into_iter()
            .map(|(k, v)| {
                let empty = matches!(v, Value::Null | Value::Bool(_)) || v == "";
                if holds_key(&k) {
                    None
                } else if credential_name(&k) && !empty {
                    Some((k, json!(WITHHELD)))
                } else {
                    Some((k, redact(v)?))
                }
            })
            .collect::<Option<serde_json::Map<_, _>>>()
            .map(Value::Object),
        Value::Array(a) => a
            .into_iter()
            .map(redact)
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        Value::String(s) => {
            let s = KEY.replace_all(&s, WITHHELD);
            (!holds_key(&s)).then(|| json!(BEARER.replace_all(&s, format!("$1 {WITHHELD}"))))
        }
        other => Some(other),
    }
}

async fn hooks<B: Bus>(bus: &B, policy: &Policy) -> Result<(), &'static str> {
    let observers = bus
        .call(
            "engine::observers::list",
            json!({"function_id":PRE}),
            Some(3000),
        )
        .await
        .map_err(|_| "hook lookup failed")?;
    let hooks = observers["observers"]
        .as_array()
        .ok_or("hook lookup failed")?;
    let active = |target: &str| {
        hooks.iter().any(|h| {
            h["function_id"] == PRE
                && h["namespace"] == "default"
                && h["filters"] == json!({})
                && if target == "approval::gate" {
                    h["args"].get("priority").is_none_or(|v| v == 0)
                } else {
                    h["args"]["priority"].as_i64().is_some_and(|v| v < 0)
                }
                && h["state"] == "active"
                && h["target"]["function_id"] == target
                && (h["target"]["namespace"].is_null() || h["target"]["namespace"] == "default")
                && h["args"]["functions"] == json!(["*"])
                && h["args"]["on_error"] == "fail_closed"
                && h["args"]["sessions"].is_null()
        })
    };
    if !active("approval::gate") {
        return Err("gate absent or inactive");
    }
    if !active(&policy.guard_function) {
        return Err("guard absent or inactive");
    }
    if hooks.len() != 2 {
        return Err("unexpected hook");
    }
    Ok(())
}

pub(super) async fn status<B: Bus>(bus: &B, policy: &Policy) -> Value {
    match hooks(bus, policy).await {
        Ok(()) => json!({"ready": true, "message":"door up, guard and gate active"}),
        Err(reason) => json!({"ready": false, "message":format!("door up, refusing: {reason}")}),
    }
}

struct Reader<'a, B> {
    bus: &'a B,
    policy: &'a Policy,
    grant: &'a Grant,
    session: &'a str,
}

impl<B: Bus> Reader<'_, B> {
    async fn check(&self, id: &str, input: &Value) -> Result<(), Refusal> {
        hooks(self.bus, self.policy).await.map_err(|_| CLOSED)?;
        let guard = self
            .bus
            .call(
                &self.policy.guard_function,
                json!({"session_id":self.session,"call":{"function_id":id,"namespace":"default"}}),
                Some(3000),
            )
            .await
            .map_err(|_| CLOSED)?;
        if guard["decision"] != "continue" || guard.get("mutations").is_some() {
            return Err(refused(&guard));
        }
        // Outside a harness turn there is no owner for a pending approval.
        // Ask the same ladder without creating an orphaned pending record.
        let request = json!({
            "session_id": self.session,
            "function_id": id,
            "namespace": "default",
            "implicit_namespace": "default",
            "arguments": input,
        });
        let gate = self
            .bus
            .call("approval::evaluate", request, Some(5000))
            .await
            .map_err(|_| CLOSED)?;
        match gate["verdict"].as_str() {
            Some("allow") => Ok(()),
            Some("needs_approval") => Err(HELD.into()),
            Some("deny") => Err(DENIED.into()),
            _ => Err(CLOSED.into()),
        }
    }

    /// A lookup this server makes for its own answer.
    async fn read(&self, id: &str, input: Value) -> Reply {
        self.check(id, &input).await?;
        self.bus
            .call(id, input, Some(15000))
            .await
            .map_err(|_| "Read failed or timed out.".into())
    }

    /// The function a client asked for.
    async fn call(&self, id: &str, input: Value) -> Reply {
        self.check(id, &input).await?;
        let timeout = self.policy.call_timeout_secs * 1000;
        self.bus
            .call(id, input, Some(timeout))
            .await
            .map_err(|error| failed(&error, self.policy.calls.contains_key(id)))
    }

    fn visible(&self, row: &Value) -> bool {
        let Some(id) = row["function_id"].as_str() else {
            return false;
        };
        let Some(owner) = self.grant.owner(self.policy, id) else {
            return false;
        };
        let m = &row["metadata"];
        let plain_read = m["read_only"] == true && m.get("on_behalf").is_none();
        row["namespace"] == "default"
            && row["worker_name"] == *owner
            && (plain_read || self.policy.calls.contains_key(id))
            && m.get("returns_credential").is_none()
            && m["internal"] != true
            && row["private"] != true
            && (m["ui"]["visibility"].is_null()
                || m["ui"]["visibility"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == "model")))
    }

    async fn info(&self, id: &str) -> Reply {
        if self.grant.owner(self.policy, id).is_none() {
            return Err(DENIED.into());
        }
        let row = self.read(INFO, json!({"function_id":id})).await?;
        if row["function_id"] != id || !self.visible(&row) {
            return Err(DENIED.into());
        }
        Ok(
            json!({"function_id":id,"description":row["description"],"read_only":row["metadata"]["read_only"] == true,"input":row["request_schema"],"output":row["response_schema"]}),
        )
    }

    async fn search(&self, args: &Value) -> Reply {
        if let Grant::Only(ids) = self.grant
            && !ids.iter().any(|id| self.policy.owner(id).is_some())
        {
            return Ok(json!({"items":[],"next_offset":null}));
        }
        let q = args["query"].as_str().unwrap_or("").trim().to_lowercase();
        let ns = args["namespace"].as_str();
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |id: &str| {
            if let Some(worker) = self.grant.owner(self.policy, id)
                && ns.is_none_or(|n| n == worker)
                && seen.insert(id.to_owned())
            {
                ids.push(id.to_owned());
            }
        };
        if !q.is_empty() {
            add(&q);
            // Operator vocabulary supplements directory ranking. A hint can
            // only promote a function already present in the manifest.
            for (phrase, preferred) in &self.policy.hints {
                if !phrase.is_empty() && q.contains(&phrase.to_lowercase()) {
                    for id in preferred {
                        add(id)
                    }
                }
            }
            let search = "directory::search_functions";
            let payload = json!({"capabilities":[q]});
            self.check(search, &payload).await?;
            // A failed ranking read can fall back to worker names. A failed
            // policy check above must never take that path.
            let result = self
                .bus
                .call(search, payload, Some(15000))
                .await
                .unwrap_or(Value::Null);
            for group in result["workers"].as_array().into_iter().flatten() {
                for row in group["functions"].as_array().into_iter().flatten() {
                    if let Some(id) = row["function_id"].as_str() {
                        add(id)
                    }
                }
            }
        }
        for (id, worker) in self.policy.offered() {
            if q.is_empty() || ns.is_some() || id.contains(&q) || q.contains(worker) {
                add(id)
            }
        }
        let page = ids.iter().skip(offset).take(10).collect::<Vec<_>>();
        let next = (offset.saturating_add(10) < ids.len()).then(|| offset + 10);
        let mut items = Vec::new();
        if !page.is_empty() {
            let info = self.read(INFO, json!({"function_ids":page})).await?;
            let rows = info["functions"].as_array().ok_or(CLOSED)?;
            for id in page {
                if let Some(row) = rows
                    .iter()
                    .find(|r| r["function_id"] == *id && self.visible(r))
                {
                    let schema = &row["request_schema"];
                    let fields = schema["properties"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .map(|(name, field)| (name.clone(), field["type"].clone()))
                        .collect::<serde_json::Map<_, _>>();
                    items.push(json!({"function_id":id,"description":row["description"],"read_only":row["metadata"]["read_only"] == true,"input":fields,"required":schema["required"]}))
                }
            }
        }
        Ok(json!({"items":items,"next_offset":next}))
    }

    async fn skills(&self, args: &Value) -> Reply {
        // Apply the same policy as the corresponding directory operations
        // without giving the worker access to any directory skill source.
        self.check("directory::skills::list", &json!({})).await?;
        if let Some(id) = args.get("id") {
            let id = id.as_str().ok_or(DENIED)?;
            let body = self.policy.skills.get(id).ok_or(DENIED)?;
            self.check("directory::skills::get", &json!({"id":id}))
                .await?;
            return Ok(json!({"id":id,"body":body}));
        }
        Ok(json!({"skills":self.policy.skills.keys().collect::<Vec<_>>()}))
    }
}

pub(super) async fn run<B: Bus>(
    bus: &B,
    policy: &Policy,
    grant: &Grant,
    session: &str,
    params: &Value,
) -> Reply {
    let r = Reader {
        bus,
        policy,
        grant,
        session,
    };
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty);
    let raw = args.as_object().ok_or(DENIED)?;
    let shape = list(policy, grant);
    let tool = shape["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == params["name"])
        .ok_or(DENIED)?;
    if raw.iter().any(
        |(k, v)| match tool["inputSchema"]["properties"][k]["type"].as_str() {
            Some("string") => v
                .as_str()
                .is_none_or(|s| s.trim().is_empty() || s.len() > 512),
            Some("integer") => !v.is_u64(),
            Some("object") => !v.is_object(),
            _ => true,
        },
    ) {
        return Err(DENIED.into());
    }
    // What a client writes in someone's name may well mention a password.
    let operator_call = args["function_id"]
        .as_str()
        .is_some_and(|id| policy.calls.contains_key(id));
    if refers_to_secret(args) || (!operator_call && sensitive(args)) {
        return Err("The input holds a credential or a reference to a secret. Nothing ran.".into());
    }
    match params["name"].as_str() {
        Some("search") => r.search(args).await,
        Some("skills") => r.skills(args).await,
        Some("describe") => r.info(args["function_id"].as_str().ok_or(DENIED)?).await,
        Some("call") => {
            let id = args["function_id"].as_str().ok_or(DENIED)?;
            let input = args.get("input").unwrap_or(&empty);
            r.info(id).await?;
            r.call(id, input.clone()).await
        }
        _ => Err(DENIED.into()),
    }
}
