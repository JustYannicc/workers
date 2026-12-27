//! `claude-code::harness::fork`: a copy of a conversation (`session::fork`), before
//! its first turn.
//!
//! The model, the effort and the account come with each turn, and what the person
//! allowed "in this conversation" stays with the original. Left is what Claude Code
//! knows. Over its input and output it copies its own session, up to the line the
//! copy ends with ([`CopyOf`], kept until the first start). A background session
//! can't be cut that way: there, and when that line isn't found or Claude Code
//! refuses, the first turn starts a session that is owed the earlier messages
//! (`earlier.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cli::config::Config;
use crate::cli::surface::{ForkRequest, ForkResponse};
use crate::cli::worker::{Worker, transcript_file};

/// The part of a Claude Code session a conversation goes on in a copy of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyOf {
    pub claude_session_id: String,
    /// The Claude Code folder and the folder it is in: Claude Code finds it only
    /// there.
    pub config_dir: PathBuf,
    pub cwd: String,
    /// The `uuid` of its last line that comes along, and when that was written.
    pub up_to: String,
    pub until: String,
}

/// The line of `transcript` after which the Chat's entry `entry` is complete, with
/// its time: a reply's last part, and behind calls their last result.
fn cut(transcript: &str, entry: &str) -> Option<(String, String)> {
    let is_result = |line: &Value| {
        let content = line["message"]["content"].as_array().into_iter().flatten();
        let mut results = content.filter(|block| block["type"] == "tool_result");
        results.next().is_some()
    };
    let is_end = |line: &Value| match entry.strip_prefix("cc_r_") {
        Some(call) => {
            let content = line["message"]["content"].as_array().into_iter().flatten();
            let mut calls = content.map(|block| &block["tool_use_id"]);
            calls.any(|id| id == call)
        }
        None => {
            let message = entry.strip_prefix("cc_");
            line["type"] == "assistant" && line["message"]["id"].as_str() == message
        }
    };
    let mut end: Option<Value> = None;
    for line in transcript.lines() {
        // Not the rare half line at the end, nor a line that is no message.
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let told = line["type"] == "user" || line["type"] == "assistant";
        if !told || line["isSidechain"] == true {
            continue;
        }
        if is_end(&line) || (end.is_some() && line["type"] == "user" && is_result(&line)) {
            end = Some(line);
        } else if end.is_some() {
            break;
        }
    }
    let end = end?;
    let text = |key: &str| end[key].as_str().map(str::to_string);
    Some((text("uuid")?, text("timestamp")?))
}

impl Worker {
    pub async fn on_fork(self: &Arc<Self>, request: &ForkRequest) -> Result<ForkResponse, String> {
        let (from, copy) = (&request.from_session_id, &request.session_id);
        if from.is_empty() || from == copy {
            return Err("from_session_id names the conversation the copy was made from".into());
        }
        if self.with(copy, |_| ()).is_some() {
            return Err("this copy is already in use".into());
        }
        if let Some(entry) = &request.entry_id
            && let Some(of) = self.copy_of(from, entry).await
        {
            self.world().copies.insert(copy.clone(), of);
            self.save_state();
        }
        Ok(ForkResponse::Forked)
    }

    /// Where in the session of the conversation `from` its entry `entry` is.
    async fn copy_of(&self, from: &str, entry: &str) -> Option<CopyOf> {
        let transcript = self.jsonl_path(from)?;
        let (claude, cwd, child) = self.with(from, |s| {
            (
                s.claude_session_id.clone(),
                s.cwd.clone(),
                s.parent.is_some(),
            )
        })?;
        let claude_session_id = claude.filter(|_| !child)?;
        let entry = entry.to_string();
        let found = tokio::task::spawn_blocking(move || {
            let bytes = std::fs::read(transcript).ok()?;
            cut(&String::from_utf8_lossy(&bytes), &entry)
        });
        let (up_to, until) = found.await.ok().flatten()?;
        Some(CopyOf {
            claude_session_id,
            config_dir: self.claude_config(from).config_dir,
            cwd,
            up_to,
            until,
        })
    }

    /// The session `id`'s first start goes on in a copy of, when `target` and `cwd`
    /// are where it is.
    pub(crate) fn copy_for(&self, id: &str, target: &Config, cwd: &Path) -> Option<CopyOf> {
        let of = self.world().copies.get(id).cloned()?;
        let here = of.config_dir == target.config_dir && Path::new(&of.cwd) == cwd;
        let there = || transcript_file(&of.config_dir, &of.cwd, &of.claude_session_id).is_some();
        (here && there()).then_some(of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::folder::tests::moving;

    // Prevents: a conversation that already runs taken for a new copy, whose agent
    // would then be told nothing of what came before.
    #[tokio::test]
    async fn only_a_conversation_that_never_ran_is_taken_on() {
        let root = tempfile::tempdir().unwrap();
        let w = moving(root.path(), "[]");
        let ask = async |copy: &str, from: &str| {
            let request = ForkRequest {
                session_id: copy.into(),
                from_session_id: from.into(),
                entry_id: Some("cc_msg_unknown".into()),
            };
            w.on_fork(&request).await
        };
        assert_eq!(ask("c2", "c1").await, Ok(ForkResponse::Forked));
        assert!(w.world().copies.is_empty(), "that reply isn't there");
        ask("c1", "c2").await.unwrap_err();
        ask("c2", "c2").await.unwrap_err();
        ask("c2", "").await.unwrap_err();
    }

    // Prevents: a copy that ends within a reply or without the result of a call, or
    // that knows what came after it.
    #[test]
    fn a_copy_ends_after_the_whole_reply_and_its_results() {
        let transcript = [
            r#"{"type":"user","uuid":"u1","timestamp":"1","message":{"content":"Hi"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2","message":{"id":"m1","content":[{"type":"thinking"}]}}"#,
            r#"{"type":"assistant","uuid":"a2","timestamp":"3","message":{"id":"m1","content":[{"type":"tool_use","id":"t1"}]}}"#,
            r#"{"type":"assistant","uuid":"a3","timestamp":"4","message":{"id":"m1","content":[{"type":"tool_use","id":"t2"}]}}"#,
            r#"{"type":"attachment","uuid":"x1","timestamp":"5"}"#,
            r#"{"type":"user","uuid":"r2","timestamp":"6","message":{"content":[{"type":"tool_result","tool_use_id":"t2"}]}}"#,
            r#"{"type":"user","isSidechain":true,"uuid":"s1","timestamp":"6","message":{"content":"Look"}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"7","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#,
            r#"{"type":"assistant","uuid":"a4","timestamp":"8","message":{"id":"m2","content":[{"type":"text"}]}}"#,
            r#"{"type":"user","uuid":"u2","timestamp":"9","message":{"content":"More"}}"#,
            r#"{"type":"assi"#,
        ];
        let transcript = transcript.join("\n");
        let ends = |entry| cut(&transcript, entry).map(|(uuid, at)| format!("{uuid} {at}"));
        for entry in ["cc_m1", "cc_r_t2", "cc_r_t1"] {
            assert_eq!(ends(entry).as_deref(), Some("r1 7"), "{entry}");
        }
        assert_eq!(ends("cc_m2").as_deref(), Some("a4 8"));
        for entry in ["cc_m3", "e_t_1_0_assistant", "cc_n_1_abc"] {
            assert_eq!(ends(entry), None, "{entry}");
        }
    }
}
