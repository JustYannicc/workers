//! A goal owns one ACP prompt across the turns Codex starts for it.

use super::*;
use commands::Goal;

mod continuation;
pub(super) use continuation::Run;

fn refused(who: &Value) -> Option<&'static str> {
    if who["limited"] == true {
        Some("A chat with limits can't start or resume a goal.")
    } else if who["delegated"] == true {
        Some("A delegated chat can't start or resume a goal.")
    } else if who["person"] != true {
        Some("Only a person can start or resume a goal.")
    } else {
        None
    }
}

fn status(goal: &Value) -> &'static str {
    match goal["status"].as_str() {
        Some("complete") => "Goal complete.",
        Some("paused") => "Goal paused. Use `/goal resume` to continue.",
        Some("blocked") => "Goal blocked.",
        Some("budgetLimited") => "Goal stopped at its token limit.",
        Some("usageLimited") => "Goal stopped at the account's usage limit.",
        Some("active") => "Goal active.",
        _ if goal.is_null() => "Goal cleared.",
        _ => "Codex didn't say what happened to the goal.",
    }
}

fn show(goal: &Value) -> String {
    if goal.is_null() {
        return "No goal. Set one with `/goal <objective>`.".into();
    }
    let text = goal["objective"].as_str().unwrap_or_default();
    let tokens = goal["tokensUsed"].as_u64().unwrap_or_default();
    let seconds = goal["timeUsedSeconds"].as_u64().unwrap_or_default();
    format!("{} {text} ({tokens} tokens, {seconds} s)", status(goal))
}

fn unsupported(error: &PeerError) -> bool {
    matches!(error, PeerError::Refused { code, message, .. }
        if *code == NO_METHOD || message.contains("unknown variant") || message.contains("unknown method"))
}

async fn set(
    peer: &Peer,
    thread: &str,
    active: bool,
    text: Option<String>,
) -> Result<Value, PeerError> {
    let status = if active { "active" } else { "paused" };
    let mut params = json!({"threadId": thread, "origin": "user", "status": status});
    if let Some(text) = text {
        params["objective"] = json!(text);
    }
    let answer = peer.request("thread/goal/set", params, SHORT).await?;
    let goal = &answer["goal"];
    if !goal["status"].is_string() || (!active && goal["status"] == "active") {
        return Err(PeerError::Unreadable {
            method: "thread/goal/set".into(),
        });
    }
    Ok(goal.clone())
}

impl Bridge {
    /// Codex can start the next turn even before its resume answer is read.
    /// Stop anything already queued, and keep stopping late starts.
    pub(super) async fn recover_goal(&mut self) -> Result<(), PeerError> {
        let chat = self.chat.as_mut().expect("just opened");
        let id = json!({"threadId":chat.thread});
        let result = match self.peer.request("thread/goal/get", id, SHORT).await {
            Err(error) if unsupported(&error) => return Ok(()),
            answer => answer?,
        };
        if !matches!(result.get("goal"), Some(Value::Null)) && !result["goal"]["status"].is_string()
        {
            return Err(PeerError::Unreadable {
                method: "thread/goal/get".into(),
            });
        }
        if result["goal"]["status"] == "active" {
            chat.stopped = true;
            set(&self.peer, &chat.thread, false, None).await?;
            self.notice("Goal paused when the chat reopened. Use `/goal resume` to continue.")
                .await;
            self.catch_up().await;
        }
        Ok(())
    }

    /// An interrupt alone leaves the goal active on the next message.
    pub(super) async fn stop_goal(&mut self, why: &str) {
        let chat = self.chat.as_mut().expect("a goal has a chat");
        let paused = chat.goal.take().is_some_and(|run| run.checking);
        chat.stopped = true;
        if paused {
            self.line(why.to_string(), false).await;
            return;
        }
        let message = match set(&self.peer, &chat.thread, false, None).await {
            Ok(_) => why.to_string(),
            Err(error) => {
                self.closing = true;
                format!("Codex couldn't pause the goal. Closing the connection. {error}")
            }
        };
        self.line(message, false).await;
    }

    pub(super) async fn goal(&mut self, params: &Value, action: Goal) -> Result<Value, Refusal> {
        let result = self.control(params, action).await;
        if self.kept.iter().any(|line| is_stop(line)) {
            return Err(cancelled());
        }
        self.says = match result {
            Ok(says) => says,
            Err(error) if unsupported(&error) => {
                Some("This Codex doesn't support /goal. Update Codex to use it.".into())
            }
            Err(error) => {
                if !matches!(error, PeerError::Refused { .. }) {
                    self.closing = true;
                }
                return Err(error.into());
            }
        };
        Ok(json!({}))
    }

    async fn control(&mut self, params: &Value, action: Goal) -> Result<Option<String>, PeerError> {
        let chat = self.chat.as_mut().expect("prompt checked the session");
        let peer = &self.peer;
        let id = json!({"threadId": chat.thread});
        let goal = match action {
            Goal::Show => {
                let mut result = peer.request("thread/goal/get", id, SHORT).await?;
                // A pause to check permissions belongs to the bridge.
                if result["goal"]["status"] == "paused"
                    && chat.goal.as_ref().is_some_and(|run| run.checking)
                {
                    result["goal"]["status"] = json!("active");
                }
                return Ok(Some(show(&result["goal"])));
            }
            Goal::Clear => {
                peer.request("thread/goal/clear", id, SHORT).await?;
                Value::Null
            }
            Goal::Pause if chat.goal.as_ref().is_some_and(|run| run.checking) => {
                // Codex has confirmed the pause already.
                json!({"status":"paused"})
            }
            Goal::Pause => set(peer, &chat.thread, false, None).await?,
            Goal::Set(_) | Goal::Resume => {
                if let Some(why) = refused(&params["_iii"]) {
                    return Ok(Some(why.into()));
                }
                if chat.busy() {
                    return Ok(Some("Codex is still at work. Stop it first.".into()));
                }
                let objective = match action {
                    Goal::Set(text) => Some(text),
                    _ => None,
                };
                let run = Run::new(&params["_iii"]);
                match self.prepare_goal(&run).await {
                    Ok(false) => return Ok(None),
                    Err(why) => return Ok(Some(format!("Goal not started. {why}"))),
                    Ok(true) => {}
                }
                let chat = self.chat.as_mut().expect("the open chat");
                let result = set(&self.peer, &chat.thread, true, objective).await?;
                if result["status"] == "active" {
                    chat.goal = Some(run);
                    return Ok(None);
                }
                result
            }
        };
        self.chat.as_mut().expect("the open chat").goal = None;
        Ok(Some(status(&goal).into()))
    }
}
