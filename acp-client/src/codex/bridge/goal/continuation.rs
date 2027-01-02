//! Pause before asking iii for a goal's next permission mode. The answer
//! can take longer than Codex waits before starting another turn.
use super::*;
use crate::options::{OptionValue, read_chat_mode};

/// A control that must be handled before the next activation. Only the
/// worker can send these lines, including while a steer is waiting.
fn ends_goal(line: &str) -> bool {
    let Ok(frame) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    frame["method"] == "session/cancel"
        || frame["method"] == "session/prompt"
            && matches!(
                commands::parse(&frame["params"]["prompt"]),
                Some(Command::Goal(Goal::Pause | Goal::Clear))
            )
}

const MAX_CROSSINGS: usize = 5;
const TOO_EARLY: &str = "Goal paused: Codex kept starting before the chat's permission mode could be checked. Use `/goal resume` to try again.";

#[derive(Clone)]
pub(in crate::codex::bridge) struct Run {
    /// Wait for the pause notification before allowing another turn.
    pub(super) checking: bool,
    /// The notification can come on either side of an early turn's end.
    confirmed: bool,
    crossings: usize,
    pub(in crate::codex::bridge) heartbeat: Duration,
    /// The iii session whose permission mode decides, when it does.
    follow: Option<String>,
}

impl Run {
    pub(super) fn new(who: &Value) -> Self {
        let idle = who["idleMs"].as_u64().unwrap_or(120_000);
        let follow = who["session"].as_str().filter(|_| who["follow"] == true);
        Self {
            checking: false,
            confirmed: false,
            crossings: 0,
            heartbeat: STILL_ASLEEP.min(Duration::from_millis((idle / 2).max(1))),
            follow: follow.map(str::to_string),
        }
    }

    /// Apply changes for this goal alone. The next ordinary prompt still
    /// goes through the worker's usual options and reset handling.
    async fn settings(
        &self,
        chat: &Chat,
        options: &Options,
        modes: &Modes,
        models: &[Model],
    ) -> Result<Map<String, Value>, String> {
        let unread = "Couldn't read the chat's permission mode.";
        let current = OptionValue::Text(chat.picks.mode().into());
        let by_chat = match &self.follow {
            None => None,
            Some(session) => {
                let host = options.host.as_deref().ok_or(unread)?;
                let mode = read_chat_mode(host, session)
                    .await
                    .ok()
                    .flatten()
                    .ok_or(unread)?;
                mode.narrow(Some(&current))
            }
        };
        let mode = match options.pending_mode.as_ref().and_then(|read| read()) {
            Some(Some(mode)) => Some(mode),
            Some(None) => {
                return Err("Use `/goal resume` after the mode resets.".into());
            }
            None => by_chat,
        };
        let mut picks = chat.picks.clone();
        if let Some(mode) = mode {
            picks.set("mode", &json!(mode), modes, models)?;
        }
        let mut settings = picks.turn(modes, models);
        if let Some(plans) = chat.plans {
            let mode = chat.collaboration(plans, &settings);
            settings.insert("collaborationMode".into(), mode);
        }
        Ok(settings)
    }
}

impl Bridge {
    pub(in crate::codex::bridge) async fn hold_goal(&mut self) -> Result<(), String> {
        let chat = self.chat.as_mut().expect("a goal has a chat");
        let why = match set(&self.peer, &chat.thread, false, None).await {
            Ok(goal) if goal["status"] == "paused" => {
                let run = chat.goal.as_mut().expect("active goal");
                run.checking = true;
                run.confirmed = false;
                run.crossings = 0;
                return Ok(());
            }
            Ok(goal) => status(&goal).to_string(),
            Err(error) => {
                self.closing = true;
                format!("Codex couldn't pause the goal. Closing the connection. {error}")
            }
        };
        chat.goal = None;
        Err(why)
    }

    pub(in crate::codex::bridge) async fn goal_update(&mut self, goal: &Value) {
        let Some(chat) = self.chat.as_mut().filter(|chat| chat.goal.is_some()) else {
            return;
        };
        if goal["status"] == "active" {
            return;
        }
        let run = chat.goal.as_mut().expect("active goal");
        if run.checking && goal["status"] == "paused" {
            run.confirmed = true;
        } else {
            chat.goal = None;
            let idle = chat.turn.is_none();
            self.line(status(goal).into(), idle).await;
        }
    }

    /// A turn may have started before Codex read the pause. Its id stays
    /// separate from the turn the person can send a message into.
    pub(in crate::codex::bridge) async fn crossing(
        &mut self,
        method: &str,
        params: &Value,
    ) -> bool {
        let Some(chat) = self.chat.as_mut() else {
            return false;
        };
        match method {
            "turn/started" => {
                let Some(run) = chat.goal.as_mut().filter(|run| run.checking) else {
                    return false;
                };
                let Some(id) = params["turn"]["id"].as_str() else {
                    return false;
                };
                chat.crossed = Some(id.to_string());
                run.crossings += 1;
                halt(&self.peer, &chat.thread, Some(id)).await;
                true
            }
            "turn/completed"
                if chat.crossed.is_some()
                    && chat.crossed.as_deref() == params["turn"]["id"].as_str() =>
            {
                let id = chat.crossed.take();
                let Some(run) = chat.goal.as_mut().filter(|run| run.checking) else {
                    return true;
                };
                match params["turn"]["status"].as_str() {
                    Some("interrupted") => {}
                    Some("completed") => run.crossings = 0,
                    _ => {
                        // A real failure still ends the prompt with Codex's error.
                        chat.turn = id;
                        return false;
                    }
                }
                if run.crossings > MAX_CROSSINGS {
                    chat.goal = None;
                    chat.stopped = true;
                    self.line(TOO_EARLY.into(), true).await;
                }
                true
            }
            "error" | "turn/plan/updated" => chat.cutting(params),
            _ => method.starts_with("item/") && chat.cutting(params),
        }
    }

    /// A message in the gap belongs to the next turn. A turn that refused
    /// the steer as already over may still have its end in the queue.
    pub(in crate::codex::bridge) async fn wait_for_goal_turn(&mut self) -> Result<(), Refusal> {
        let previous = self.chat.as_ref().and_then(|chat| chat.turn.clone());
        loop {
            let Some(chat) = self.chat.as_ref() else {
                return Err(cancelled());
            };
            if self.closing || chat.stopped || self.kept.iter().any(|line| ends_goal(line)) {
                return Err(cancelled());
            }
            let Some(run) = &chat.goal else {
                return Err(cancelled());
            };
            if chat.turn.is_some() && chat.turn != previous {
                return Ok(());
            }
            tokio::select! {
                biased;
                line = self.lines.next_line() => {
                    let line = line.ok().flatten().ok_or_else(cancelled)?;
                    self.kept.push_back(line);
                }
                event = self.events.recv() => self.event(event.ok_or_else(cancelled)?).await,
                () = sleep(run.heartbeat) => self.running().await,
            }
        }
    }

    /// False when Stop came while the mode was read or while Codex took
    /// the settings. Leave it to the loop without starting another turn.
    pub(super) async fn prepare_goal(&mut self, run: &Run) -> Result<bool, String> {
        if run.checking && self.kept.iter().any(|line| ends_goal(line)) {
            return Ok(false);
        }
        let chat = self.chat.as_mut().expect("the open chat");
        chat.told = None;
        let peer = &self.peer;
        let check = async {
            let picked = run
                .settings(chat, &self.options, &self.modes, &self.models)
                .await?;
            let mut settings = picked.clone();
            settings.insert("threadId".into(), json!(chat.thread));
            peer.request("thread/settings/update", Value::Object(settings), SHORT)
                .await
                .map_err(|why| format!("Codex couldn't apply the chat's settings. {why}"))?;
            Ok::<_, String>(picked)
        };
        let picked = {
            let mut check = pin!(check);
            loop {
                tokio::select! {
                    biased;
                    line = self.lines.next_line() => {
                        let Some(line) = line.ok().flatten() else {
                            self.closing = true;
                            return Ok(false);
                        };
                        let stop = if run.checking { ends_goal(&line) } else { is_stop(&line) };
                        self.kept.push_back(line);
                        if stop { return Ok(false); }
                    }
                    result = &mut check => break result?,
                }
            }
        };
        chat.told = Some(picked);
        Ok(true)
    }

    pub(in crate::codex::bridge) fn ready_to_resume(&self) -> bool {
        self.chat.as_ref().is_some_and(|chat| {
            chat.crossed.is_none()
                && chat
                    .goal
                    .as_ref()
                    .is_some_and(|run| run.checking && run.confirmed)
        })
    }

    pub(in crate::codex::bridge) async fn continue_goal(&mut self) {
        let why = loop {
            let run = self
                .chat
                .as_ref()
                .and_then(|chat| chat.goal.clone())
                .expect("paused goal");
            let prepared = self.prepare_goal(&run).await;
            // A turn already queued when Codex answered the settings request
            // still crossed the pause. Never mistake it for the one we start.
            self.catch_up().await;
            if !self.ready_to_resume() {
                return;
            }
            match prepared {
                Ok(false) => return,
                Err(why) => break format!("Goal paused. {why}"),
                Ok(true) => {}
            }
            let chat = self.chat.as_mut().expect("the open chat");
            let current = chat.goal.as_mut().expect("paused goal");
            if current.crossings != run.crossings {
                continue;
            }
            match set(&self.peer, &chat.thread, true, None).await {
                Ok(goal) if goal["status"] == "active" => {
                    current.checking = false;
                    return;
                }
                Ok(goal) => break status(&goal).into(),
                Err(error) => {
                    self.closing = !matches!(error, PeerError::Refused { .. });
                    break format!("Codex couldn't resume the goal. {error}");
                }
            }
        };
        self.chat.as_mut().expect("the open chat").goal = None;
        self.line(why, true).await;
    }
}
