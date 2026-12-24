//! The commands an agent runs in the background, as it says itself: the
//! `background` list of ACP version 2's `state_update`. Agents on version 1 don't
//! say, and nothing is guessed about them.

use std::collections::HashMap;

use serde_json::Value;

/// Commands whose titles are kept.
const KEPT: usize = 256;
/// Of a command in the line about a stop.
const COMMAND_CHARS: usize = 60;
/// Commands the line names.
const NAMED: usize = 5;

#[derive(Default)]
pub(crate) struct Background {
    /// The title of each command's tool call, by its id.
    titles: HashMap<String, String>,
    /// The ids of the terminals the agent listed last.
    running: Vec<String>,
}

impl Background {
    /// A tool call of the conversation, or a change of one.
    pub(crate) fn note(&mut self, update: &Value) {
        let (Some(id), Some(title)) = (update["toolCallId"].as_str(), update["title"].as_str())
        else {
            return;
        };
        if self.titles.len() >= KEPT && !self.titles.contains_key(id) {
            let running = &self.running;
            self.titles.retain(|id, _| running.contains(id));
        }
        self.titles.insert(id.to_string(), title.to_string());
    }

    /// A `state_update` of the conversation's session. One without a list says
    /// nothing about it.
    pub(crate) fn state(&mut self, state: &Value) {
        let Some(listed) = state["background"].as_array() else {
            return;
        };
        let terminals = listed.iter().filter(|work| work["type"] == "terminal");
        self.running = terminals
            .filter_map(|work| work["terminalId"].as_str())
            .map(str::to_string)
            .collect();
    }

    /// The line for the chat when these commands end with the agent. A terminal
    /// is named by the call it belongs to, which has the same id in Codex.
    pub(crate) fn ended(&self) -> Option<String> {
        let named: Vec<String> = self
            .running
            .iter()
            .filter_map(|id| self.titles.get(id))
            .map(|title| format!("`{}`", short(title)))
            .take(NAMED)
            .collect();
        let count = match self.running.len() {
            0 => return None,
            1 => "a background command".to_string(),
            count => format!("{count} background commands"),
        };
        let more = self.running.len() - named.len();
        Some(match (named.is_empty(), more) {
            (true, _) => format!("The stop ended {count}."),
            (false, 0) => format!("The stop ended {count}: {}.", named.join(", ")),
            (false, _) => format!(
                "The stop ended {count}: {} and {more} more.",
                named.join(", ")
            ),
        })
    }
}

/// One line, cut.
fn short(title: &str) -> String {
    let title = title.replace('`', "'");
    let line = title.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(COMMAND_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn running(ids: &[&str]) -> Value {
        let listed = ids
            .iter()
            .map(|id| json!({"type": "terminal", "terminalId": id}))
            .chain([json!({"type": "subagent", "sessionId": "x"})]);
        json!({"state": "idle", "background": listed.collect::<Vec<_>>()})
    }

    #[test]
    fn the_line_names_what_the_agent_listed_last() {
        let mut background = Background::default();
        assert_eq!(background.ended(), None);
        for (id, title) in [
            ("a", "npm run dev"),
            ("b", "ls"),
            ("c", "tail -f `x`\n | cat"),
        ] {
            background.note(&json!({"toolCallId": id, "title": title}));
        }
        background.state(&running(&["a", "c"]));
        // Neither says anything about the list.
        background.state(&json!({"state": "running"}));
        background.note(&json!({"toolCallId": "a", "status": "completed"}));
        let line = "The stop ended 2 background commands: `npm run dev`, `tail -f 'x' | cat`.";
        assert_eq!(background.ended().as_deref(), Some(line));
        background.state(&running(&["a"]));
        let line = "The stop ended a background command: `npm run dev`.";
        assert_eq!(background.ended().as_deref(), Some(line));
        background.state(&running(&["unknown"]));
        let line = "The stop ended a background command.";
        assert_eq!(background.ended().as_deref(), Some(line));
        background.state(&running(&[]));
        assert_eq!(background.ended(), None);
    }

    #[test]
    fn a_long_list_and_a_long_command_are_cut() {
        let mut background = Background::default();
        let ids: Vec<String> = (0..7).map(|n| n.to_string()).collect();
        for id in &ids {
            background.note(&json!({"toolCallId": id, "title": "x".repeat(99)}));
        }
        background.state(&running(
            &ids.iter().map(String::as_str).collect::<Vec<_>>(),
        ));
        let line = background.ended().unwrap();
        assert!(line.starts_with("The stop ended 7 background commands: `xxx"));
        assert!(line.ends_with("and 2 more.") && line.len() < 400, "{line}");
    }
}
