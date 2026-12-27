//! Which way a conversation runs, and the start of its Claude Code over the
//! stream: `Worker::ensure_claude_for` hands over here once it knows the
//! account and holds the launch's lock.

use super::args::{Options, Session};
use super::open::Open;
use super::own_skills::{Places, brings_one, content};
use super::process::{self, Launch as Program, NotStarted, Running};
use super::way::{Next, Way, next};
use crate::cli::accounts;
use crate::cli::config::clean_env;
use crate::cli::fork::CopyOf;
use crate::cli::in_use::{Ended, Holds, ended_words, moved};
use crate::cli::sess::{LAUNCH_VERSION, Launch, Want};
use crate::cli::turns::{EnsureError, Held, Owner, SignInRestart};
use crate::cli::worker::Worker;
use crate::cli::{bg, delegated, skip};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

/// How long Claude Code may take to get ready. It connects to MCP servers
/// meanwhile.
const READY: Duration = Duration::from_secs(60);

const MODE: &str = "--permission-mode";

const NOT_COPIED: &str =
    "Claude Code could not copy its session, so a new one gets the earlier messages as text.";

/// What a start is for, and where.
pub(crate) struct Start<'a> {
    pub want: &'a Want,
    pub owner: Owner<'a>,
    /// The turn it is for.
    pub asking: Option<&'a str>,
    /// The turn runs again after a sign-in error.
    pub restart: Option<&'a SignInRestart>,
    /// The folder of the account (`None`: the worker's own), and which it is.
    pub folder: Option<PathBuf>,
    pub account: Option<String>,
    /// The account a `restart` starts on, for its words.
    pub label: Option<String>,
}

impl Worker {
    /// The way the conversation runs from here on. When the setting changed,
    /// the Claude Code of the old way ended.
    pub(crate) async fn settle_way(self: &Arc<Self>, id: &str) -> Way {
        let setting = self.config.connection;
        let ran = self.with(id, |s| s.started.then_some(s.way)).flatten();
        let at_work = match ran {
            Some(ran) if ran != setting => self.at_work(id, ran).await,
            _ => false,
        };
        let way = match next(setting, ran, at_work) {
            Next::Stay(way) => way,
            Next::Held(way) => {
                tracing::info!(session = %id, ?way, "harness.connection changed: the conversation moves over once nothing runs in it");
                way
            }
            Next::Move(way) => match ran {
                Some(Way::Background) if !self.let_background_go(id).await => Way::Background,
                _ => {
                    self.end_link(id).await;
                    way
                }
            },
        };
        if self.with(id, |s| std::mem::replace(&mut s.way, way) != way) == Some(true) {
            self.save_state();
        }
        way
    }

    /// Whether something runs in the conversation that would end with its
    /// Claude Code.
    async fn at_work(&self, id: &str, way: Way) -> bool {
        let waits = self.with(id, |s| {
            !s.asks.is_empty()
                || crate::cli::message::waits(s)
                || !s.background.live_labels().is_empty()
        });
        if waits == Some(true) || self.running_subagents(id) > 0 {
            return true;
        }
        match way {
            Way::Stream => self.links.get(id).is_some_and(|open| open.at_work()),
            Way::Background => match self.with(id, |s| s.bg.clone()).flatten() {
                Some(bg) => self.claude_busy(&self.claude_config(id), &bg).await,
                None => false,
            },
        }
    }

    /// Stops the conversation's background session and has its daemon forget
    /// it: Claude Code opens a session only once. False when it may still run.
    async fn let_background_go(self: &Arc<Self>, id: &str) -> bool {
        let Some(session) = self.with(id, |s| s.bg.clone()).flatten() else {
            return true;
        };
        let config = self.claude_config(id);
        if let Err(error) = bg::stop(&config, &session).await {
            tracing::info!(session = %id, %error, "stopping the background session failed");
        }
        if let Err(error) = self.ended_in(&config, &session).await {
            tracing::warn!(session = %id, %error, "the conversation stays a background session");
            return false;
        }
        self.set_pane(id, None);
        self.forget_bg(id, &config, &session, None).await;
        self.with(id, |s| s.bg = None);
        true
    }

    /// Ends the Claude Code the conversation talks to, if it does.
    pub(crate) async fn end_link(&self, id: &str) {
        if let Some(open) = self.links.take(id) {
            open.end().await;
        }
    }

    /// Stops what runs in the conversation; one that does not answer that ends.
    /// False when it does not run over the stream.
    pub(crate) fn stop_link(&self, id: &str) -> bool {
        let Some(open) = self.links.get(id) else {
            return false;
        };
        let (id, stop) = (id.to_string(), open.stop());
        tokio::spawn(async move {
            let Err(failed) = stop.await else {
                return;
            };
            let kind = failed.kind();
            // One that says no, or nothing, may be through with it already,
            // and at the next message.
            if open.stopping() {
                tracing::warn!(session = %id, kind, "Claude Code did not take the Stop: it ends");
                open.end().await;
            } else {
                tracing::info!(session = %id, kind, "nothing to stop");
            }
        });
        true
    }

    /// Starts Claude Code over the stream, unless it runs as the turn wants
    /// it. Answers as [`Worker::ensure_claude_for`].
    pub(crate) async fn ensure_link(
        self: &Arc<Self>,
        id: &str,
        start: Start<'_>,
    ) -> Result<bool, EnsureError> {
        let Some((session, launch, cwd, old_folder, delegated)) = self.with(id, |s| {
            (
                s.claude_session_id.clone().filter(|_| s.started),
                s.launch.clone(),
                PathBuf::from(&s.cwd),
                s.config_dir.clone(),
                s.delegated,
            )
        }) else {
            return Err(EnsureError::Failed("conversation gone".into()));
        };
        let target = self.config.on(start.folder.as_deref());
        let skipping = start.want.skip_permissions == Some(true) && !delegated;
        let before =
            |field: fn(&Launch) -> &Option<String>| launch.as_ref().and_then(|l| field(l).clone());
        let model = start.want.model.clone().or_else(|| before(|l| &l.model));
        let effort = start.want.effort.clone().or_else(|| before(|l| &l.effort));
        let flags = self.launch_flags(
            id,
            &target,
            &cwd,
            model.as_deref(),
            effort.as_deref(),
            skipping,
        );
        let skips = skip::in_flags(&flags);
        let moving = old_folder != start.folder;
        let open = self.links.get(id);
        if let Some(open) = open.as_ref().filter(|open| !open.ending()) {
            let fits = !moving
                && start.restart.is_none()
                && launch
                    .as_ref()
                    .is_some_and(|l| l.model == model && l.effort == effort && !l.mode_reset)
                && skip::fits(
                    start.want.skip_permissions,
                    launch.as_ref(),
                    delegated,
                    &self.config.claude_args,
                );
            if fits {
                self.with(id, |s| s.restart_held_told = false);
                self.tell_move_dropped(id).await;
                return Ok(false);
            }
            let sub_agents = self.running_subagents(id);
            if sub_agents > 0 || open.at_work() {
                if start.restart.is_some() {
                    return Err(EnsureError::SignInHeld(Held::AtWork));
                }
                let holds = match sub_agents {
                    0 => Holds::Answer,
                    count => Holds::SubAgents(count),
                };
                let (folder, account) = (start.folder.as_deref(), start.account.as_deref());
                self.tell_held(id, moving, folder, account, holds).await;
                return Ok(false);
            }
        }
        self.still_wanted(id, &start)?;
        if delegated && let Some(why) = delegated::folder_refusal(&cwd) {
            return Err(EnsureError::Failed(why));
        }
        if skipping && let Some(why) = skip::refusal(&target, &cwd) {
            return Err(EnsureError::Refused(why));
        }

        let (commands, account_before) = self
            .with(id, |s| {
                (s.background.live_labels(), s.in_use.account.clone())
            })
            .unwrap_or_default();
        self.end_link(id).await;
        self.give_up_steers(id, "Claude Code starts again").await;
        self.with(id, |s| {
            s.open_calls.clear();
            s.given.clear();
        });
        self.still_wanted(id, &start)?;
        if moving {
            let from = self.config.on(old_folder.as_deref());
            self.move_ended(id, &from, start.folder.as_deref(), None)
                .await
                .map_err(EnsureError::Failed)?;
        }

        let first = session.is_none();
        let copy = match first {
            true => self.copy_for(id, &target, &cwd),
            false => None,
        };
        let new = uuid::Uuid::new_v4().to_string();
        let session = match (session.filter(|_| self.jsonl_path(id).is_some()), &copy) {
            (Some(session), _) => Session::Resume(session),
            (None, Some(copy)) => Session::Copy {
                from: copy.claude_session_id.clone(),
                up_to: copy.up_to.clone(),
                new,
            },
            (None, None) => Session::New(new),
        };
        self.expect_session(id, &session, copy.as_ref());
        self.write_conversation_settings(id, None)
            .map_err(|error| EnsureError::Failed(format!("the harness could not write the conversation's Claude Code settings ({error:#})")))?;
        let mut program = Program {
            claude: target.claude_bin.clone(),
            env: clean_env(&target),
            folder: cwd,
            state: target.claude_state(),
            options: Options {
                session,
                flags: self.with_mode(id, flags),
            },
            limit: READY,
        };
        let launched_at = SystemTime::now();
        let (mut running, mut stopped) = self
            .watching_stop(id, start.asking, process::start(&program))
            .await;
        let session_refused = match &running {
            Err(NotStarted::NoHandshake(_, printed)) if skip::refused_text(printed) => false,
            Err(error) => error.is_about_the_session(),
            Ok(_) => false,
        };
        if copy.is_some() && session_refused && !stopped {
            tracing::info!(session = %id, "Claude Code could not copy the session: a new one gets the messages as text");
            self.world().copies.remove(id);
            let session = Session::New(uuid::Uuid::new_v4().to_string());
            self.expect_session(id, &session, None);
            program.options.session = session;
            self.notice(id, NOT_COPIED).await;
            (running, stopped) = self
                .watching_stop(id, start.asking, process::start(&program))
                .await;
        }
        if stopped {
            // What started is dropped, and ends with that.
            return Err(EnsureError::Stopped);
        }
        let running = running.map_err(|error| self.not_started(id, error, skipping, skips))?;

        let mut launch = Launch {
            version: LAUNCH_VERSION,
            hooks: self.hooks_on.load(Ordering::SeqCst),
            stream: self.stream_on.load(Ordering::SeqCst),
            model: model.clone(),
            effort: effort.clone(),
            config_dir: start.folder.clone(),
            skip_permissions: Some(skips),
            skip_seen: None,
            mode_reset: false,
            waits_ms: None,
            own_settings: true,
        };
        // No daemon has these options: a background session gets every flag.
        launch.forget();
        self.world().copies.remove(id);
        let kept = self.with(id, |s| {
            s.started = true;
            s.launch = Some(launch);
            s.restart_held_told = false;
            s.move_held_told = None;
        });
        if kept.is_none() {
            // Deleted meanwhile: it ends as it is dropped.
            return Err(EnsureError::Failed("conversation gone".into()));
        }
        self.listen(id, running);
        self.save_state();
        self.now_runs_on(id, start.folder.as_deref(), start.account.as_deref())
            .await;
        self.end_children_stopped_before(id, launched_at, "Claude Code started again")
            .await;
        tracing::info!(session = %id, ?model, ?effort, skips, "Claude Code runs over the stream");
        let ended = Ended {
            commands: if open.is_some() { commands } else { Vec::new() },
            ..Default::default()
        };
        self.tell_restarted(id, &start, moving && !first, account_before, ended)
            .await;
        Ok(true)
    }

    /// Whether `message` can reach Claude Code as one of its commands
    /// (`content_for`).
    pub(crate) fn goes_as_command(&self, id: &str, message: &Value) -> bool {
        let open = self.links.get(id);
        open.is_some_and(|open| !open.skills.is_empty()) && brings_one(message)
    }

    /// What goes to Claude Code for `message`, `prompt` as text: a skill it has
    /// itself goes as its command. Not from an agent's sub-agent, whose message
    /// starts no command.
    pub(crate) async fn content_for(
        &self,
        id: &str,
        open: &Open,
        message: &Value,
        attached: String,
        prompt: String,
    ) -> Value {
        let place = self.with(id, |s| (s.delegated, PathBuf::from(&s.cwd)));
        let Some((false, cwd)) = place else {
            return prompt.into();
        };
        if open.skills.is_empty() || !brings_one(message) {
            return prompt.into();
        }
        let places = Places {
            account: self.claude_config(id).config_dir,
            project: cwd.join(".claude"),
        };
        let (message, skills) = (message.clone(), open.skills.clone());
        let blocks = move || content(&message, &attached, &skills, &places);
        let blocks = tokio::task::spawn_blocking(blocks).await.ok().flatten();
        blocks.map_or_else(|| prompt.into(), Value::from)
    }

    /// Its hooks and requests name `session` before the start is through. The
    /// transcript of a copy starts with what the Chat has already.
    fn expect_session(&self, id: &str, session: &Session, copy: Option<&CopyOf>) {
        let new = match session {
            Session::Resume(_) => return,
            Session::New(new) | Session::Copy { new, .. } => new.clone(),
        };
        let until = copy.map(|copy| copy.until.clone());
        self.with(id, |s| {
            s.claude_session_id = Some(new);
            s.offset = 0;
            s.partial.clear();
            s.tail_bytes = None;
            s.earlier = until.is_none().then(Default::default);
            s.last_ts = until.clone();
            s.floor = until;
        });
    }

    fn listen(self: &Arc<Self>, id: &str, mut running: Running) {
        let events = running.events.take();
        let open = Arc::new(Open::new(running, self.links.said.clone()));
        self.links.set(id, open.clone());
        if let Some(mode) = open.mode() {
            self.tell_mode(id, &mode);
        }
        if let Some(events) = events {
            tokio::spawn(self.clone().follow_link(id.to_string(), open, events));
        }
    }

    fn still_wanted(&self, id: &str, start: &Start<'_>) -> Result<(), EnsureError> {
        match start.restart {
            Some(restart) => self.restart_still_wanted(id, restart),
            None => self.launch_still_wanted(id, start.owner, start.asking),
        }
    }

    /// `flags` with the mode a background session of the conversation would
    /// start in, unless they say one, or a settings file asks for bypass: how
    /// far that one counts is Claude Code's to say.
    pub(crate) fn with_mode(&self, id: &str, mut flags: Vec<String>) -> Vec<String> {
        let named = flags
            .iter()
            .any(|flag| flag == MODE || flag.starts_with("--permission-mode="));
        if !named
            && !skip::in_flags(&flags)
            && let Some(mode) = self.restart_mode(id)
        {
            flags.extend([MODE.to_string(), mode]);
        }
        flags
    }

    fn not_started(&self, id: &str, error: NotStarted, skipping: bool, skips: bool) -> EnsureError {
        let why = match error {
            NotStarted::NotTrusted => return EnsureError::NotTrusted,
            NotStarted::NoHandshake(_, printed) if skips && skip::refused_text(&printed) => {
                return skip::refusal_error(&printed, skipping, &self.config.claude_args);
            }
            NotStarted::NoHandshake(kind, printed) => {
                tracing::warn!(session = %id, kind, bytes = printed.len(), "Claude Code did not get ready");
                let what = match kind {
                    "gone" => "it ended before it was ready",
                    "silent" => "it was not ready in time",
                    _ => "it refused to start",
                };
                format!("{what}; run `claude` in this folder to see why")
            }
            NotStarted::NoProgram(error) => format!("the program could not be run ({error})"),
            NotStarted::InBackground => {
                "the conversation is still open as a background session of Claude Code".into()
            }
            NotStarted::NoSession => "Claude Code no longer has the conversation".into(),
        };
        EnsureError::Failed(why)
    }

    /// Says what the person would miss after a start: another account, or what
    /// ended with the old Claude Code. That it started again is no news.
    async fn tell_restarted(
        self: &Arc<Self>,
        id: &str,
        start: &Start<'_>,
        moving: bool,
        account_before: Option<String>,
        ended: Ended,
    ) {
        let what_ended = ended_words(&ended).map(|what| format!("Ended with the restart: {what}."));
        let line = if let Some(label) = &start.label {
            let wake = self.with(id, |s| s.turn.as_ref().is_some_and(|t| t.wake)) == Some(true);
            let words = match wake {
                true => accounts::going_on_again(label, moving),
                false => accounts::running_again(label, moving),
            };
            Some(
                [Some(words), what_ended]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        } else if moving && let Some(to) = self.moved_label(id, account_before.as_deref()).await {
            Some(moved(&to, &ended))
        } else {
            what_ended
        };
        if let Some(line) = line {
            self.notice(id, &line).await;
        }
    }
}
