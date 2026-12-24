//! A stop of a conversation that has iii's tools ends its session. Stop means
//! stop: a command or a sub-agent that outlives it in Claude Code would have the
//! tools again in the next turn. The next message starts Claude Code again and
//! goes on with the conversation.

use std::sync::Arc;

use crate::cli::bg;
use crate::cli::in_use::{Ended, ended_words};
use crate::cli::util::{now_ms, sleep_ms};
use crate::cli::worker::Worker;

/// How long the turn may take to end by itself, a little over the Stop's grace.
const TURN_ENDS_MS: u64 = 12_000;

impl Worker {
    /// The turn `turn_id` was just stopped. Nothing gets through any more, at
    /// once; the session ends as soon as the turn has.
    pub(crate) fn stop_chat_tools(self: &Arc<Self>, id: &str, turn_id: &str) {
        self.leave_door(id);
        let launching = self.with(id, |s| {
            let tools = s.launch.as_ref().is_some_and(|l| l.tools.is_some());
            tools.then(|| s.launching.clone())
        });
        let Some(launching) = launching.flatten() else {
            return;
        };
        // Taken before the next turn can ask for it: that one then starts
        // Claude Code, and doesn't type into a session that is about to end.
        let taken = launching.clone().try_lock_owned();
        let (me, id, turn_id) = (self.clone(), id.to_string(), turn_id.to_string());
        tokio::spawn(async move {
            let _launching = match taken {
                Ok(taken) => taken,
                Err(_) => launching.lock_owned().await,
            };
            // A start that was under way opened it again.
            me.leave_door(&id);
            let until = now_ms() + TURN_ENDS_MS;
            while now_ms() < until && me.turn_is(&id, &turn_id) {
                sleep_ms(50).await;
            }
            // What Claude Code says of its end opens no turn.
            me.with(&id, |s| s.switching += 1);
            me.end_stopped_session(&id).await;
            me.end_switching_soon(&id);
        });
    }

    async fn end_stopped_session(self: &Arc<Self>, id: &str) {
        let running = self.with(id, |s| (s.bg.clone(), s.config_dir.clone()));
        let Some((Some(bg), folder)) = running else {
            return;
        };
        let config = self.config.on(folder.as_deref());
        match bg::find_strict(&config, &bg).await {
            Ok(None) => return,
            Ok(Some(_)) => {}
            Err(error) => {
                tracing::warn!(session = %id, %error, "Claude Code's service did not say whether the stopped session runs");
            }
        }
        // Its sub-agents with Claude Code's own stop: else they start again with
        // the conversation.
        let held = self.stop_background(id, &bg).await;
        if held.left > 0 {
            tracing::warn!(session = %id, left = held.left, "sub-agents of the stopped session did not say that they ended: Claude Code may start them again with the next message");
        }
        let commands = self.with(id, |s| s.background.live_labels());
        let ended = Ended {
            answer: false,
            sub_agents: held.sub_agents.saturating_sub(held.left) as usize,
            commands: commands.unwrap_or_default(),
        };
        self.set_pane(id, None);
        if let Err(error) = bg::stop(&config, &bg).await
            && let Err(still) = self.ended_in(&config, &bg).await
        {
            tracing::warn!(session = %id, %error, %still, "the stopped session could not be ended: it goes on without iii's tools");
            return;
        }
        tracing::info!(session = %id, sub_agents = ended.sub_agents, commands = ended.commands.len(), "the stop ended the session");
        if let Some(what) = ended_words(&ended) {
            self.notice(id, &format!("The stop ended {what}.")).await;
        }
    }
}
