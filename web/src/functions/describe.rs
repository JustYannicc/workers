//! The one line a person reads before they allow a `web::send`: the method,
//! whose address, the address and what is sent. It goes wherever an approval
//! is shown, notifications included, so it repeats no secret it can tell by
//! name, and nothing in it can pass for something else.

use serde_json::Value;

use crate::functions::fetch::to_send;
use crate::schemas::FetchPayload;
use crate::ssrf::parse_target;

/// The most characters of a host, an address, a body and the headers' names.
const SHOWN_HOST: usize = 50;
const SHOWN_ADDRESS: usize = 100;
/// Beside a long host, so that the body still has room in the line.
const SHOWN_SHORT_ADDRESS: usize = 60;
const SHOWN_BODY: usize = 60;
const SHOWN_HEADERS: usize = 60;

const HIDDEN: &str = "<hidden>";
/// How many texts inside one another are looked at: an address in a query, a
/// form or JSON in a string. What lies deeper is taken to hold a credential.
const LAYERS: u8 = 4;

/// Endings that name a credential, of a name in small letters and digits
/// alone: approval-gate's list, so the line hides what its card hides, and
/// the signature of a signed address.
const CREDENTIAL_ENDINGS: [&str; 40] = [
    "password",
    "passwords",
    "passwordconfirm",
    "passwordconfirmation",
    "passwd",
    "passcode",
    "passphrase",
    "secret",
    "secrets",
    "token",
    "accesstokens",
    "apitokens",
    "authtokens",
    "refreshtokens",
    "jwt",
    "bearer",
    "apikey",
    "apikeys",
    "accesskey",
    "accesskeys",
    "secretkey",
    "secretkeys",
    "privatekey",
    "privatekeys",
    "privatekeypem",
    "sshkey",
    "sshkeys",
    "signingkey",
    "signingkeys",
    "clientkey",
    "clientkeys",
    "auth",
    "authorization",
    "authheader",
    "authheaders",
    "credential",
    "credentials",
    "cookie",
    "cookies",
    "signature",
];
/// Names too short to look for at the end of another.
const CREDENTIAL_NAMES: [&str; 6] = ["key", "sig", "pwd", "pass", "pin", "otp"];
/// Words that say a text may hold a credential, wherever they stand in it.
const CREDENTIAL_WORDS: [&str; 16] = [
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "secret",
    "token",
    "bearer",
    "apikey",
    "privatekey",
    "credential",
    "authorization",
    "cookie",
    "accesskey",
    "signature",
    "jwt",
    "pwd",
];
/// The same, but only as words of their own: `pin` is in `shipping`.
const CREDENTIAL_WHOLE_WORDS: [&str; 4] = ["pin", "otp", "sig", "pass"];

/// A name in small letters and digits alone: `user[api_key]` is `userapikey`.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn names_credential(name: &str) -> bool {
    let name = plain(name);
    // `password2` names one as `password` does.
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
    CREDENTIAL_NAMES.contains(&name)
        || (!name.ends_with("pagetoken")
            && CREDENTIAL_ENDINGS.iter().any(|end| name.ends_with(end)))
}

/// JSON with the values under a credential's name hidden, and every text that
/// may hold one. A switch stays, as on approval-gate's card: `skip_auth: true`
/// is no credential.
fn hide(value: &Value, layers: u8) -> Value {
    match value {
        Value::Array(items) => items.iter().map(|item| hide(item, layers)).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| {
                let switch = matches!(value, Value::Bool(_) | Value::Null);
                let kept = if names_credential(name) && !switch {
                    Value::from(HIDDEN)
                } else {
                    hide(value, layers)
                };
                (name.clone(), kept)
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        Value::String(text) if may_hold_credential(text, layers) => Value::from(HIDDEN),
        other => other.clone(),
    }
}

/// Whether a text speaks of a credential.
fn mentions_credential(text: &str) -> bool {
    let words = plain(text);
    CREDENTIAL_WORDS.iter().any(|word| words.contains(word))
        || text
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| CREDENTIAL_WHOLE_WORDS.contains(&word.to_lowercase().as_str()))
}

/// `a=1&b=2`, of a query or a form, with every value hidden that is under a
/// credential's name or may hold one itself, as an address in it can.
fn hide_pairs(pairs: &str, layers: u8) -> String {
    // Percent signs and `+` read as the server reads them.
    let read = |text: &str| -> String {
        url::form_urlencoded::parse(text.replace('=', "%3D").as_bytes())
            .map(|(name, _)| name)
            .collect()
    };
    pairs
        .split_inclusive(['&', ';'])
        .map(|pair| {
            let end = pair.len() - usize::from(pair.ends_with(['&', ';']));
            let (pair, separator) = pair.split_at(end);
            match pair.split_once('=') {
                Some((name, value))
                    if names_credential(&read(name))
                        || may_hold_credential(&read(value), layers) =>
                {
                    format!("{name}={HIDDEN}{separator}")
                }
                None if mentions_credential(&read(pair)) => format!("{HIDDEN}{separator}"),
                _ => format!("{pair}{separator}"),
            }
        })
        .collect()
}

/// Whether a text may hold a credential: it speaks of one, or has a field of
/// its name, as a form or as JSON.
fn may_hold_credential(text: &str, layers: u8) -> bool {
    let Some(inside) = layers.checked_sub(1) else {
        return true;
    };
    mentions_credential(text)
        || (text.contains('=') && hide_pairs(text, inside) != text)
        || serde_json::from_str::<Value>(text).is_ok_and(|fields| hide(&fields, inside) != fields)
}

/// What is sent, as the line shows it. `json` is sent as it is written here,
/// so single values can be hidden in it. Text is shown exactly or not at all:
/// read as fields and written again, one that names a field twice would show
/// one value where a server may take the other.
fn shown_body(request: &FetchPayload) -> String {
    match (&request.json, &request.body) {
        (Some(json), _) => format!(
            "body {}",
            shown(&hide(json, LAYERS).to_string(), SHOWN_BODY)
        ),
        (None, Some(body)) if may_hold_credential(body, LAYERS) => format!(
            "a body of {} characters, not shown here since it may hold a credential",
            body.chars().count()
        ),
        (None, Some(body)) => format!("body {}", shown(body, SHOWN_BODY)),
        (None, None) => "without a body".to_string(),
    }
}

/// Whether nobody sees a character, or it turns the line round.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
                | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}')
}

/// Text as the line shows it: in quotes, cut with the number of characters
/// left out, and with what nobody sees written out, so it cannot pass for the
/// end of the text or hide what follows.
fn shown(text: &str, most: usize) -> String {
    let length = text.chars().count();
    let mut line = String::from("\"");
    for c in text.chars().take(most) {
        match c {
            '"' | '\\' => line.extend(['\\', c]),
            c if is_unseen(c) => line.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => line.push(c),
        }
    }
    line.push('"');
    if length > most {
        line.push_str(&format!(" ({} more characters)", length - most));
    }
    line
}

/// Whose address it is, and the address. The end of a host says whose it is,
/// so a long one loses its beginning, and stands in the line once.
fn shown_address(host: &str, address: &str) -> String {
    let length = host.chars().count();
    if length <= SHOWN_HOST {
        return format!("{host}: {}", shown(address, SHOWN_ADDRESS));
    }
    let end: String = host.chars().skip(length - SHOWN_HOST).collect();
    let rest = shown(&address.replacen(host, "…", 1), SHOWN_SHORT_ADDRESS);
    format!("…{end} (a host of {length} characters): {rest}")
}

/// One line for the person who decides on a `web::send`. Headers are named
/// without their values, a sign-in in the address is left out and said, and a
/// value under a credential's name, in the address or in `json`, is hidden.
pub fn describe(payload: Value) -> String {
    describe_sent(payload)
        .unwrap_or_else(|why| format!("Send nothing: web::send refuses this call ({why})"))
}

fn describe_sent(payload: Value) -> Result<String, String> {
    // The parser's own words repeat what the call holds.
    let parsed: FetchPayload = serde_json::from_value(payload)
        .map_err(|_| "a field is missing or of the wrong kind".to_string())?;
    let parsed = to_send(parsed)?;
    let refused = || "url: not an address it sends to".to_string();
    parse_target(&parsed.url).map_err(|_| refused())?;
    let mut url = url::Url::parse(&parsed.url).map_err(|_| refused())?;
    let signed_in = !url.username().is_empty() || url.password().is_some();
    url.set_username("").map_err(|()| refused())?;
    url.set_password(None).map_err(|()| refused())?;
    let query = url.query().map(|query| hide_pairs(query, LAYERS));
    // A fragment is never sent.
    url.set_fragment(None);
    url.set_query(None);
    let address = query.map_or_else(|| url.to_string(), |query| format!("{url}?{query}"));
    let headers: Vec<&str> = parsed
        .headers
        .iter()
        .flat_map(|h| h.keys().map(String::as_str))
        .collect();
    let mut line = format!(
        "{} to {}",
        parsed.normalized_method(),
        shown_address(url.host_str().ok_or_else(refused)?, &address),
    );
    if signed_in {
        line.push_str(", with a sign-in");
    }
    line.push_str(", ");
    line.push_str(&shown_body(&parsed));
    if !headers.is_empty() {
        line.push_str(&format!(
            ", {} own headers: {}",
            headers.len(),
            shown(&headers.join(", "), SHOWN_HEADERS)
        ));
    }
    Ok(line)
}
