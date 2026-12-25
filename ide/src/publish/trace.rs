//! git's own account of what it started: which hooks ran, and which one refused.

use std::collections::BTreeMap;

use serde_json::Value;

use super::act::{clean, last_lines};
use super::checkout::{Checkout, Place};
use super::git::{Command, Output};
use super::scratch::Scratch;
use super::wire::{Stop, StopCode};

/// The file git writes it to.
pub(super) struct Trace(Option<Scratch>);

impl Trace {
    pub fn new(checkout: &Checkout) -> Self {
        Self(Scratch::private(&checkout.git_dir, "trace").ok())
    }

    pub fn on(&self, command: Command) -> Command {
        match &self.0 {
            Some(file) => command.env("GIT_TRACE2_EVENT", file.path()),
            None => command,
        }
    }

    fn read(&self) -> String {
        let file = self.0.as_ref().map(|file| file.path());
        file.and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default()
    }

    /// Whether this hook was started.
    pub fn ran(&self, hook: &str) -> bool {
        self.read()
            .contains(&format!(r#""child_class":"hook","hook_name":"{hook}""#))
    }

    pub fn ran_a_hook(&self) -> bool {
        self.read().contains(r#""child_class":"hook""#)
    }

    /// The stop when a hook ended with an error.
    pub fn refused(&self, place: &Place, output: &Output, what: &str) -> Option<Box<Stop>> {
        let hook = refusing_hook(&self.read())?;
        let mut stop = Stop::new(
            StopCode::HookFailed,
            format!("The {hook} hook refused {what}."),
        );
        stop.output = last_lines(&clean(place, &output.said()));
        Some(Box::new(stop))
    }
}

/// The hook that ended with an error in a trace of git.
fn refusing_hook(trace: &str) -> Option<String> {
    let mut hooks = BTreeMap::new();
    for line in trace.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // What a hook runs itself writes here too, under a longer id.
        if event["sid"].as_str().is_none_or(|sid| sid.contains('/')) {
            continue;
        }
        let child = event["child_id"].as_i64();
        match event["event"].as_str() {
            Some("child_start") if event["child_class"] == "hook" => {
                let name = event["hook_name"].as_str().unwrap_or("git");
                hooks.insert(child, name.to_string());
            }
            Some("child_exit") if event["code"].as_i64() != Some(0) => {
                if let Some(name) = hooks.remove(&child) {
                    return Some(name);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_is_named_by_gits_trace() {
        let start = |sid: &str, id: u8, class: &str, name: &str| {
            format!(
                r#"{{"event":"child_start","sid":"{sid}","child_id":{id},"child_class":"{class}","hook_name":"{name}"}}"#
            )
        };
        let exit = |sid: &str, id: u8, code: u8| {
            format!(r#"{{"event":"child_exit","sid":"{sid}","child_id":{id},"code":{code}}}"#)
        };
        let refused = [
            start("a", 0, "hook", "pre-commit"),
            // Inside the hook.
            start("a/b", 1, "hook", "post-checkout"),
            exit("a/b", 1, 1),
            exit("a", 0, 0),
            "not json".to_string(),
            start("a", 1, "hook", "commit-msg"),
            exit("a", 1, 3),
        ];
        assert_eq!(
            refusing_hook(&refused.join("\n")).as_deref(),
            Some("commit-msg")
        );
        let editor = [start("a", 0, "editor", ""), exit("a", 0, 1)];
        assert_eq!(refusing_hook(&editor.join("\n")), None);
    }
}
