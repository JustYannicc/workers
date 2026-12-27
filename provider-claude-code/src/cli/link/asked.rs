//! What Claude Code asks the person over the stream, on the Chat's cards: a
//! permission, or its own questions.
//!
//! A background session asks with its hooks, and `cards.rs` answers them. A
//! question of the stream says the same things, so it goes in there as the
//! hook's event and comes back as the hook's answer: who may answer a card,
//! and what an answer allows, is decided in one place for both.

use super::open::Open;
use crate::cli::hooks::Abort;
use crate::cli::worker::Worker;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Claude Code's own questions, for the person.
const QUESTIONS: &str = "AskUserQuestion";

/// The hooks whose events come over the stream here. Left in the settings, they
/// would ask a second time.
pub(crate) fn without_hooks(settings: &mut Value) {
    if let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) {
        hooks.remove("PermissionRequest");
        if let Some(before) = hooks.get_mut("PreToolUse").and_then(Value::as_array_mut) {
            before.retain(|hook| hook["matcher"] != QUESTIONS);
        }
    }
}

/// The cards of a connection that wait, by the id Claude Code asks under.
#[derive(Default)]
pub(crate) struct Waiting(HashMap<String, Abort>);

impl Waiting {
    /// Claude Code no longer waits for this one.
    pub fn withdraw(&mut self, id: &str) {
        if let Some(abort) = self.0.remove(id) {
            abort.fire();
        }
    }

    pub fn withdraw_all(&mut self) {
        for (_, abort) in self.0.drain() {
            abort.fire();
        }
    }
}

impl Worker {
    /// Asks the person, and answers Claude Code once they did.
    pub(crate) fn ask_person(
        self: &Arc<Self>,
        id: &str,
        open: &Arc<Open>,
        waiting: &mut Waiting,
        asked: String,
        request: Value,
    ) {
        let abort = Abort::default();
        waiting.0.insert(asked.clone(), abort.clone());
        let session = self.with(id, |s| s.claude_session_id.clone()).flatten();
        let event = event(&request, session.as_deref());
        let (me, open) = (self.clone(), open.clone());
        tokio::spawn(async move {
            let output = me.on_hook(event, abort.clone()).await;
            if !abort.aborted() {
                let answer = answer(output, &request);
                if answer["interrupt"] == true {
                    open.cut_short();
                }
                let _ = open.link.answer(&asked, Ok(answer));
            }
        });
    }
}

/// The event of the hook that asks the same in a background session.
fn event(request: &Value, session: Option<&str>) -> Value {
    let tool = &request["tool_name"];
    let mut event = json!({
        "hook_event_name": match tool == QUESTIONS {
            true => "PreToolUse",
            false => "PermissionRequest",
        },
        "session_id": session,
        "tool_input": request["input"],
    });
    for field in [
        "tool_name",
        "tool_use_id",
        "agent_id",
        "permission_suggestions",
    ] {
        if !request[field].is_null() {
            event[field] = request[field].clone();
        }
    }
    event
}

/// The hook's answer as the stream's. Without one, nobody was asked: a no.
fn answer(output: Option<Value>, request: &Value) -> Value {
    let output = output.map(|mut output| output["hookSpecificOutput"].take());
    let output = output.unwrap_or_default();
    let mut answer = match output["permissionDecision"].as_str() {
        Some(behavior) => json!({
            "behavior": behavior,
            "updatedInput": output["updatedInput"],
            "message": output["permissionDecisionReason"],
        }),
        None if output["decision"].is_object() => output["decision"].clone(),
        None => json!({
            "behavior": "deny",
            "message": "The Chat could not ask the person.",
        }),
    };
    if answer["behavior"] == "allow" && !answer["updatedInput"].is_object() {
        answer["updatedInput"] = request["input"].clone();
    }
    if let Some(fields) = answer.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::hooks;
    use crate::cli::permission::{Decision, hook_output};
    use std::path::Path;

    fn permission() -> Value {
        json!({
            "subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "toolu_1",
            "input": { "command": "touch rye" }, "display_name": "Bash",
            "permission_suggestions": [{ "type": "setMode", "mode": "acceptEdits" }],
        })
    }

    #[test]
    fn a_permission_reaches_the_cards_as_the_hook_brings_it() {
        let event = event(&permission(), Some("c1"));
        assert_eq!(
            event,
            json!({
                "hook_event_name": "PermissionRequest", "session_id": "c1",
                "tool_name": "Bash", "tool_use_id": "toolu_1",
                "tool_input": { "command": "touch rye" },
                "permission_suggestions": [{ "type": "setMode", "mode": "acceptEdits" }],
            })
        );
    }

    #[test]
    fn an_answer_says_what_the_card_decided() {
        let given =
            |decision, extra: &[Value]| answer(Some(hook_output(&decision, extra)), &permission());
        assert_eq!(
            given(Decision::AllowOnce, &[]),
            json!({ "behavior": "allow", "updatedInput": { "command": "touch rye" } })
        );
        let undo = json!({ "type": "removeRules" });
        assert_eq!(
            given(Decision::AllowOnce, std::slice::from_ref(&undo))["updatedPermissions"],
            json!([undo])
        );
        let no = given(
            Decision::Deny {
                message: Some("Not now".into()),
            },
            &[],
        );
        assert_eq!(
            no,
            json!({ "behavior": "deny", "message": "Not now", "interrupt": false })
        );
    }

    // Prevents: a tool running because no card could be shown for it.
    #[test]
    fn no_answer_is_a_no() {
        for output in [
            None,
            Some(json!({})),
            Some(json!({ "hookSpecificOutput": {} })),
        ] {
            assert_eq!(answer(output, &permission())["behavior"], "deny");
        }
    }

    #[test]
    fn questions_come_back_with_what_the_person_chose() {
        let request = json!({ "tool_name": QUESTIONS, "input": { "questions": [] } });
        assert_eq!(event(&request, None)["hook_event_name"], "PreToolUse");
        let chosen = json!({ "questions": [], "answers": { "Flour?": "Rye" } });
        let output = json!({ "hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": chosen,
        } });
        assert_eq!(
            answer(Some(output), &request),
            json!({ "behavior": "allow", "updatedInput": chosen })
        );
        let dismissed = json!({ "hookSpecificOutput": {
            "permissionDecision": "deny", "permissionDecisionReason": "Dismissed.",
        } });
        assert_eq!(
            answer(Some(dismissed), &request),
            json!({ "behavior": "deny", "message": "Dismissed." })
        );
    }

    // Prevents: every permission asked for twice, or the gate of removed rules
    // gone with the hooks that ask.
    #[test]
    fn only_the_hooks_that_ask_are_left_out() {
        let socket = Path::new("/run/hook.sock");
        let mut settings = hooks::settings(Path::new("/bin/worker"), Some(socket), None, None);
        without_hooks(&mut settings);
        let hooks = &settings["hooks"];
        assert!(hooks.get("PermissionRequest").is_none());
        assert_eq!(hooks["PreToolUse"].as_array().map(Vec::len), Some(1));
        assert_eq!(hooks["PreToolUse"][0]["matcher"], "*");
        assert!(hooks["UserPromptSubmit"].is_array());
        // With no hooks at all, there is nothing to leave out.
        let mut none = json!({ "env": {} });
        without_hooks(&mut none);
        assert_eq!(none["env"], json!({}));
    }
}
