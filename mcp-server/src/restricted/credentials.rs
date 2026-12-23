//! What must not pass between a client and a function: credentials in an
//! answer, and references to a secret in an input. A backstop, since no rule
//! finds an arbitrary secret in free text.
use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

const WITHHELD: &str = "[withheld]";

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
            | "proxyauthorization"
            | "cookie"
            | "setcookie"
            | "token"
            | "accesstoken"
            | "refreshtoken"
            | "authtoken"
            | "sessiontoken"
            | "idtoken"
            | "password"
            | "passwd"
            | "apikey"
            | "xapikey"
            | "privatekey"
            | "secret"
            | "clientsecret"
            | "signingsecret"
            | "secretkey"
            | "secretaccesskey"
    )
}

/// The object or array a string holds as JSON text, such as a body passed on.
fn nested(s: &str) -> Option<Value> {
    s.trim_start()
        .starts_with(['{', '['])
        .then(|| serde_json::from_str(s).ok())
        .flatten()
}

/// Whether an object names a credential in one field and holds it in another,
/// as a list of headers or variables does.
fn names_a_credential(m: &Map<String, Value>) -> bool {
    ["name", "key", "header"].iter().any(|field| {
        m.get(*field)
            .and_then(Value::as_str)
            .is_some_and(credential_name)
    })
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
/// resolve, so a client could have it sent somewhere of its choosing. JSON
/// text can write the same reference with escapes.
pub(super) fn refers_to_secret(v: &Value) -> bool {
    let named = |s: &str| {
        let s = s.to_ascii_lowercase().replace('\\', "");
        s.contains("secret://") || s.contains("env://")
    };
    match v {
        Value::Object(m) => m.iter().any(|(k, v)| named(k) || refers_to_secret(v)),
        Value::Array(a) => a.iter().any(refers_to_secret),
        Value::String(s) => named(s) || nested(s).is_some_and(|v| refers_to_secret(&v)),
        _ => false,
    }
}

/// An answer without the credentials in it: the value of a field named like
/// one, a bearer, a header that carries one and a private key, also in JSON
/// text inside a string. The rest stays, since a message or a file that
/// mentions one is still worth reading. `None` when a private key starts and
/// its end is not in the same text: the rest of it can be anywhere.
pub(super) fn redact(v: Value) -> Option<Value> {
    match v {
        Value::Object(m) => {
            let pair = names_a_credential(&m);
            m.into_iter()
                .map(|(k, v)| {
                    let empty = matches!(v, Value::Null | Value::Bool(_)) || v == "";
                    if holds_key(&k) {
                        None
                    } else if (credential_name(&k) || (pair && k == "value")) && !empty {
                        Some((k, json!(WITHHELD)))
                    } else {
                        Some((k, redact(v)?))
                    }
                })
                .collect::<Option<Map<_, _>>>()
                .map(Value::Object)
        }
        Value::Array(a) => a
            .into_iter()
            .map(redact)
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        Value::String(s) => redact_text(s).map(Value::String),
        other => Some(other),
    }
}

fn holds_key(s: &str) -> bool {
    PRIVATE_KEYS.iter().any(|header| s.contains(header))
}

fn redact_text(s: String) -> Option<String> {
    static BEARER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\b(bearer)\s+[\\"'<]*[^\s"'<>\\,]{8,}"#).unwrap());
    // A header line. Prose that only mentions one has no scheme or `=` there.
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b((?:proxy-)?authorization:\s*(?:basic|digest|token|apikey)\b|",
            r"(?:set-)?cookie:(?:\s*[^\s=;]+=))[^\r\n]+",
        ))
        .unwrap()
    });
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?s)-{4,5} ?BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
            r".*?-{4,5} ?END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
        ))
        .unwrap()
    });
    // Rewritten only when something was taken out, so other text keeps its form.
    if let Some(inner) = nested(&s) {
        let kept = redact(inner.clone())?;
        if kept != inner {
            return Some(kept.to_string());
        }
    }
    let s = KEY.replace_all(&s, WITHHELD);
    if holds_key(&s) {
        return None;
    }
    let s = BEARER.replace_all(&s, format!("$1 {WITHHELD}"));
    Some(
        HEADER
            .replace_all(&s, format!("$1 {WITHHELD}"))
            .into_owned(),
    )
}
