//! What must not pass between a client and a function: credentials in an
//! answer, and references to a secret in an input. A backstop, since no rule
//! finds an arbitrary secret in free text.
use regex::{Captures, Regex};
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
    ["name", "key", "header", "Name", "Key", "Header"]
        .iter()
        .any(|field| {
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
        let s = s
            .to_ascii_lowercase()
            .replace(r"\u002f", "/")
            .replace('\\', "");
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
                    } else if (credential_name(&k) || (pair && k.eq_ignore_ascii_case("value")))
                        && !empty
                    {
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

/// The text with every JSON object or array in it searched, alone, line by
/// line or after other words. Only one that held a credential is written
/// anew; everything else keeps its form.
fn redact_json(s: String) -> Option<String> {
    let mut out = String::new();
    let (mut from, mut at) = (0, 0);
    while let Some(next) = s[at..].find(['{', '[']) {
        at += next;
        let mut values = serde_json::Deserializer::from_str(&s[at..]).into_iter::<Value>();
        let Some(Ok(value)) = values.next() else {
            at += 1;
            continue;
        };
        let end = at + values.byte_offset();
        let kept = redact(value.clone())?;
        if kept != value {
            out.push_str(&s[from..at]);
            out.push_str(&kept.to_string());
            from = end;
        }
        at = end;
    }
    if from == 0 {
        return Some(s);
    }
    out.push_str(&s[from..]);
    Some(out)
}

fn redact_text(s: String) -> Option<String> {
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?s)-{4,5} ?BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
            r".*?-{4,5} ?END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)? ?-{4,5}",
        ))
        .unwrap()
    });
    // A bearer, and what a header line carries. Prose that only mentions a
    // header has no scheme or `=` there. None matches past a quote, so JSON
    // text around it stays whole, and none changes what it already replaced.
    static LINES: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| {
        [
            (
                r#"(?i)\b(bearer)\s+[\\"'<]*[^\s"'<>\\,]{8,}"#,
                "$1 [withheld]",
            ),
            (
                r#"(?i)\b((?:proxy-)?authorization:\s*(?:basic|token|apikey))\s+(?:[^\s"'<>\\,=]*=\\?"[^"\\]*\\?"|[^\s"'<>\\,]+)"#,
                "$1 [withheld]",
            ),
            (
                r#"(?i)\b((?:proxy-)?authorization:\s*digest)(?:[\s,]+[a-z]+=(?:\\?"[^"\\]*\\?"|[^\s",]+))+"#,
                "$1 [withheld]",
            ),
            (
                concat!(
                    r#"(?i)\b((?:set-)?cookie:\s*[^\s=;"'\\]+)=(?:\\?"[^"\\\r\n]*\\?"|[^\r\n"'\\;]*)"#,
                    r#"(?:;\s*[^\s=;"'\\]+(?:=(?:\\?"[^"\\\r\n]*\\?"|[^\r\n"'\\;]*))?)*;?"#,
                ),
                "$1=[withheld]",
            ),
        ]
        .map(|(find, put)| (Regex::new(find).unwrap(), put))
    });
    // JSON text cut short, escaped or with a field twice does not show it above.
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(\\?)"([^"\\]{2,40})\\?"(\s*:\s*)(?:\\"[^"\\]+(?:\\"|$)|"(?:[^"\\]|\\.)+(?:"|$))"#,
        )
        .unwrap()
    });
    let s = redact_json(s)?;
    let s = KEY.replace_all(&s, WITHHELD);
    if holds_key(&s) {
        return None;
    }
    let s = FIELD.replace_all(&s, |found: &Captures| {
        if credential_name(&found[2]) {
            let quote = format!("{}\"", &found[1]);
            let (name, colon) = (&found[2], &found[3]);
            format!("{quote}{name}{quote}{colon}{quote}{WITHHELD}{quote}")
        } else {
            found[0].to_owned()
        }
    });
    let mut s = s.into_owned();
    for (find, put) in LINES.iter() {
        s = find.replace_all(&s, *put).into_owned();
    }
    Some(s)
}
