//! What a worker that starts an agent does to give it iii's functions as MCP
//! tools tied to its chat (tech-specs/2026-12-chat-tools): ask for the
//! endpoint, make the chat's key, register its digest, and end it. The key
//! itself goes to the agent only: never into a call, a log or an error.

use std::borrow::Cow;
use std::fmt::{self, Display};
use std::future::Future;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The name of the MCP server the agent gets. Not `iii`: people are told to
/// add a server of that name, which opens no chat.
pub const SERVER: &str = "iii-chat";
/// Where the chats' MCP endpoint is.
pub const ENDPOINT: &str = "mcp-server::chat::endpoint";
pub const REGISTER: &str = "harness::chat-key::register";
pub const REVOKE: &str = "harness::chat-key::revoke";
/// How long each of these calls may take: the start of an agent waits for them.
pub const CALL_TIMEOUT_MS: u64 = 3_000;

const PREFIX: &str = "iii_chat_";
const SHORT: usize = 16;

/// A chat's key. Only [`ChatKey::bearer`] shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct ChatKey(String);

impl ChatKey {
    fn new() -> Result<Self, String> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|error| format!("no random bytes: {error}"))?;
        Ok(Self(format!("{PREFIX}{}", hex(&bytes))))
    }

    /// The value of the `Authorization` header.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }

    /// The SHA-256 of the whole key, all the harness gets of it.
    pub fn digest(&self) -> String {
        hex(&Sha256::digest(self.0.as_bytes()))
    }
}

impl fmt::Debug for ChatKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatKey(…)")
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// iii's tools for one chat, its key registered.
#[derive(Debug, Clone)]
pub struct ChatTools {
    pub url: String,
    pub key: ChatKey,
    /// The approval gate decides about every call of this key, and one it
    /// cannot decide about is refused, so the agent need not ask as well.
    /// False when the harness does not say.
    pub gated: bool,
}

/// Asks for the endpoint and registers a new key for `session_id`, which
/// replaces the one before. `call` calls a function on the worker's own
/// connection, within [`CALL_TIMEOUT_MS`]. The error is for the log: the
/// agent starts without the tools.
pub async fn offer<F, E>(
    session_id: &str,
    call: impl Fn(&'static str, Value) -> F,
) -> Result<ChatTools, String>
where
    F: Future<Output = Result<Value, E>>,
    E: Display,
{
    let failed = |function: &str, error: E| format!("{function}: {error}");
    let answer = call(ENDPOINT, json!({}))
        .await
        .map_err(|error| failed(ENDPOINT, error))?;
    let url = answer["url"].as_str().unwrap_or_default();
    if !is_loopback(url) {
        return Err(format!("{ENDPOINT} named no address on this computer"));
    }
    let key = ChatKey::new()?;
    let payload = json!({"session_id": session_id, "digest": key.digest()});
    let answer = call(REGISTER, payload)
        .await
        .map_err(|error| failed(REGISTER, error))?;
    if answer["ok"] != true {
        return Err(format!("{REGISTER} did not take the key"));
    }
    Ok(ChatTools {
        url: url.to_string(),
        key,
        gated: answer["gated"] == true,
    })
}

/// Ends the key of `session_id`, if it has one.
pub async fn revoke<F, E>(
    session_id: &str,
    call: impl Fn(&'static str, Value) -> F,
) -> Result<(), String>
where
    F: Future<Output = Result<Value, E>>,
    E: Display,
{
    call(REVOKE, json!({"session_id": session_id}))
        .await
        .map(drop)
        .map_err(|error| format!("{REVOKE}: {error}"))
}

/// Whether `url` is plain `http` on this computer, so the key never leaves
/// it, in characters that mean nothing to an agent's configuration (Claude
/// Code fills in `${NAME}` there).
fn is_loopback(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        Some(_) => return false,
        None => authority,
    };
    ["127.0.0.1", "localhost", "[::1]"].contains(&host)
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
}

/// `text` without the chat keys in it, whole or cut short: an agent may
/// repeat what it was given in an error. Fewer than [`SHORT`] characters of
/// one open nothing, and may be a name that only looks like it.
pub fn redact(text: &str) -> Cow<'_, str> {
    if !text.contains(PREFIX) {
        return Cow::Borrowed(text);
    }
    let mut parts = text.split(PREFIX);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push_str(PREFIX);
        let rest = part.trim_start_matches(|c: char| c.is_ascii_hexdigit());
        if part.len() - rest.len() < SHORT {
            out.push_str(part);
        } else {
            out.push('…');
            out.push_str(rest);
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;

    const URL: &str = "http://127.0.0.1:49210/mcp";

    /// The value of a future that never waits.
    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("it waits"),
        }
    }

    /// Runs `offer` against these answers, and gives the calls it made.
    fn offered(
        endpoint: Result<Value, &'static str>,
        register: Result<Value, &'static str>,
    ) -> (Result<ChatTools, String>, Vec<(&'static str, Value)>) {
        let calls = RefCell::new(Vec::new());
        let result = now(offer("s1", |function, payload| {
            calls.borrow_mut().push((function, payload));
            let answer = match function {
                ENDPOINT => endpoint.clone(),
                _ => register.clone(),
            };
            async move { answer }
        }));
        (result, calls.into_inner())
    }

    #[test]
    fn the_harness_gets_the_digest_and_nothing_shows_the_key() {
        let (tools, calls) = offered(Ok(json!({"url": URL})), Ok(json!({"ok": true})));
        let tools = tools.unwrap();
        let bearer = tools.key.bearer();
        let key = bearer.strip_prefix("Bearer ").unwrap();
        let hex = key.strip_prefix("iii_chat_").unwrap();
        assert_eq!(hex.len(), 64);
        assert!(hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_eq!(tools.url, URL);
        assert!(
            !tools.gated,
            "a harness that does not say is not taken for a yes"
        );
        assert_eq!(
            calls,
            [
                (ENDPOINT, json!({})),
                (
                    REGISTER,
                    json!({"session_id": "s1", "digest": tools.key.digest()})
                ),
            ]
        );
        assert!(!format!("{tools:?}{calls:?}").contains(hex));
        let (again, _) = offered(Ok(json!({"url": URL})), Ok(json!({"ok": true})));
        assert!(again.unwrap().key != tools.key);
    }

    #[test]
    fn the_digest_is_the_sha_256_of_the_whole_key() {
        assert_eq!(
            ChatKey("abc".into()).digest(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn only_a_harness_that_says_so_makes_the_chat_gated() {
        for (answer, gated) in [
            (json!({"ok": true, "gated": true}), true),
            (json!({"ok": true, "gated": false}), false),
            (json!({"ok": true, "gated": "yes"}), false),
        ] {
            let (tools, _) = offered(Ok(json!({"url": URL})), Ok(answer));
            assert_eq!(tools.unwrap().gated, gated);
        }
    }

    #[test]
    fn without_an_endpoint_no_key_is_registered() {
        for endpoint in [
            Err("function_not_found"),
            Ok(json!({})),
            Ok(json!({"url": "http://192.168.1.2:80/mcp"})),
        ] {
            let (tools, calls) = offered(endpoint, Ok(json!({"ok": true})));
            assert!(tools.unwrap_err().starts_with(ENDPOINT));
            assert_eq!(calls.len(), 1);
        }
    }

    #[test]
    fn a_key_the_harness_does_not_take_gives_no_tools() {
        for register in [Err("chat_key.not_owner"), Ok(json!({}))] {
            let (tools, _) = offered(Ok(json!({"url": URL})), register);
            assert!(tools.unwrap_err().starts_with(REGISTER));
        }
    }

    #[test]
    fn the_key_goes_to_this_computer_only() {
        for url in [
            URL,
            "http://localhost:1/mcp",
            "http://[::1]:49210/mcp/",
            "http://127.0.0.1",
        ] {
            assert!(is_loopback(url), "{url}");
        }
        for url in [
            "",
            "https://127.0.0.1:1/mcp",
            "http://example.com/mcp",
            "http://127.0.0.1.example.com/mcp",
            "http://127.0.0.1:1@example.com/mcp",
            "http://127.0.0.1:1/${HOME}",
            "http://127.0.0.1:1/mcp?a=b",
        ] {
            assert!(!is_loopback(url), "{url}");
        }
    }

    #[test]
    fn a_key_in_a_text_is_taken_out_whole_or_cut() {
        let key = ChatKey::new().unwrap();
        let bearer = key.bearer();
        assert_eq!(
            redact(&format!("bad header {bearer}, and {bearer}")),
            "bad header Bearer iii_chat_…, and Bearer iii_chat_…"
        );
        assert_eq!(redact(&bearer[..40]), "Bearer iii_chat_…");
        assert_eq!(redact("src/iii_chat_feed.rs"), "src/iii_chat_feed.rs");
        assert!(matches!(redact("plain"), Cow::Borrowed("plain")));
    }
}
