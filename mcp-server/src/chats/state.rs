//! What the endpoint remembers of each chat: its MCP sessions and the
//! functions that are tools of their own. All of it hangs off the key's
//! digest, so no key can reach what another one opened.

use std::collections::HashMap;
use std::time::Instant;

use serde_json::{Value, json};
use uuid::Uuid;

use super::names::tool_name;

const MAX_CHATS: usize = 256;
/// An agent that starts anew for every turn opens a session each time and
/// rarely ends one. The least recently used one makes room.
const MAX_SESSIONS: usize = 8;
/// Every listed tool costs the chat context.
const MAX_TYPED: usize = 20;
const MAX_TYPED_BYTES: usize = 64 * 1024;
/// A larger one would push out all the others. `iii_call` still reaches it.
const MAX_ONE_BYTES: usize = 16 * 1024;

/// A function as a tool of its own.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Typed {
    pub(super) name: String,
    pub(super) function_id: String,
    pub(super) namespace: Option<String>,
    description: String,
    /// The function's own input schema, unchanged.
    schema: Value,
}

impl Typed {
    /// From one contract, read in `namespace`: the tool calls it the same way.
    /// `None` when its input is not declared as an object, which MCP asks for,
    /// or is a choice at the top, which Anthropic's API refuses. `iii_call`
    /// still reaches it.
    pub(super) fn from_contract(contract: &Value, namespace: Option<&str>) -> Option<Self> {
        let function_id = contract["function_id"].as_str()?;
        let schema = &contract["request_schema"];
        let choice = ["oneOf", "anyOf", "allOf"]
            .iter()
            .any(|key| schema.get(key).is_some());
        if schema["type"] != "object" || choice {
            return None;
        }
        Some(Self {
            name: tool_name(namespace, function_id),
            function_id: function_id.to_owned(),
            namespace: namespace.map(String::from),
            description: contract["description"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            schema: schema.clone(),
        })
    }

    /// Not marked to load at once: Claude Code then only hears the name, and
    /// the prompt it has cached stays valid.
    pub(super) fn listing(&self) -> Value {
        json!({
            "name": self.name,
            "title": self.function_id,
            "description": self.description,
            "inputSchema": self.schema,
        })
    }

    fn same_function(&self, other: &Self) -> bool {
        self.function_id == other.function_id && self.namespace == other.namespace
    }
}

struct Session {
    reloads_tools: bool,
    used: Instant,
}

struct Chat {
    sessions: HashMap<String, Session>,
    typed: Vec<Typed>,
    used: Instant,
}

#[derive(Default)]
pub(super) struct Chats(HashMap<String, Chat>);

impl Chats {
    pub(super) fn open(&mut self, digest: &str, reloads_tools: bool) -> String {
        if !self.0.contains_key(digest) && self.0.len() >= MAX_CHATS {
            drop_oldest(&mut self.0, |chat| chat.used);
        }
        let used = Instant::now();
        let chat = self.0.entry(digest.to_owned()).or_insert_with(|| Chat {
            sessions: HashMap::new(),
            typed: Vec::new(),
            used,
        });
        chat.used = used;
        if chat.sessions.len() >= MAX_SESSIONS {
            drop_oldest(&mut chat.sessions, |session| session.used);
        }
        let id = Uuid::new_v4().to_string();
        chat.sessions.insert(
            id.clone(),
            Session {
                reloads_tools,
                used,
            },
        );
        id
    }

    /// Use a session this digest opened. Says whether its client reloads tools.
    pub(super) fn enter(&mut self, digest: &str, session: &str) -> Option<bool> {
        let chat = self.0.get_mut(digest)?;
        let session = chat.sessions.get_mut(session)?;
        session.used = Instant::now();
        chat.used = session.used;
        Some(session.reloads_tools)
    }

    pub(super) fn close(&mut self, digest: &str, session: &str) {
        if let Some(chat) = self.0.get_mut(digest) {
            chat.sessions.remove(session);
        }
    }

    /// The key ended, and everything it opened with it.
    pub(super) fn forget(&mut self, digest: &str) {
        self.0.remove(digest);
    }

    pub(super) fn typed(&self, digest: &str) -> &[Typed] {
        self.0
            .get(digest)
            .map_or(&[][..], |chat| chat.typed.as_slice())
    }

    /// List functions as tools, newest last. Says whether the list changed.
    pub(super) fn describe(&mut self, digest: &str, found: Vec<Typed>) -> bool {
        let Some(chat) = self.0.get_mut(digest) else {
            return false;
        };
        let before = chat.typed.clone();
        for tool in found {
            if tool.listing().to_string().len() > MAX_ONE_BYTES {
                continue;
            }
            // Two functions never share a name: the first one keeps it.
            if chat
                .typed
                .iter()
                .any(|t| t.name == tool.name && !t.same_function(&tool))
            {
                continue;
            }
            match chat.typed.iter_mut().find(|t| t.same_function(&tool)) {
                Some(listed) => *listed = tool,
                None => chat.typed.push(tool),
            }
        }
        let size = |typed: &[Typed]| -> usize {
            typed.iter().map(|t| t.listing().to_string().len()).sum()
        };
        while chat.typed.len() > MAX_TYPED || size(&chat.typed) > MAX_TYPED_BYTES {
            chat.typed.remove(0);
        }
        chat.typed != before
    }
}

fn drop_oldest<T>(entries: &mut HashMap<String, T>, used: impl Fn(&T) -> Instant) {
    let oldest = entries
        .iter()
        .min_by_key(|(_, entry)| used(entry))
        .map(|(id, _)| id.clone());
    if let Some(id) = oldest {
        entries.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(id: &str, description: &str) -> Typed {
        let contract = json!({
            "function_id": id, "description": description, "request_schema": { "type": "object" }
        });
        Typed::from_contract(&contract, None).unwrap()
    }

    #[test]
    fn a_chat_lists_the_newest_functions_and_no_huge_one() {
        let mut chats = Chats::default();
        chats.open("d", true);
        let many = (0..25).map(|n| tool(&format!("a::f{n}"), "x")).collect();
        assert!(chats.describe("d", many));
        assert_eq!(chats.typed("d").len(), MAX_TYPED);
        assert_eq!(chats.typed("d")[0].name, "a__f5");
        assert!(!chats.describe("d", vec![tool("a::big", &"x".repeat(MAX_ONE_BYTES))]));
        assert!(
            !chats.describe("d", vec![tool("a::f9", "x")]),
            "nothing new"
        );
        assert!(chats.typed("other").is_empty());
    }
}
