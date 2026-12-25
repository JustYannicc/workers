//! What Claude Code says over the stream, for the Chat.
//!
//! What it answers comes from its transcript, as for a background session: it
//! writes the same file either way, each line before it says it here, with the
//! same ids (seen on 2.1.357), so `mirror.rs` reads both and nothing is shown
//! twice. What only the terminal showed comes from here: when a turn ends, and
//! how.

use super::asked::Waiting;
use super::connection::Event;
use super::failure::{Failure, Kind};
use super::open::{News, Open};
use super::turns::End;
use crate::cli::accounts;
use crate::cli::worker::Worker;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;

impl Worker {
    /// Follows `open` until Claude Code is gone.
    pub(crate) async fn follow_link(
        self: Arc<Self>,
        id: String,
        open: Arc<Open>,
        mut events: UnboundedReceiver<Event>,
    ) {
        let mut waiting = Waiting::default();
        while let Some(event) = events.recv().await {
            let news = match event {
                Event::Message(message) => {
                    let news = open.read(&message);
                    // Shown now, not at the next regular look.
                    if matches!(message["type"].as_str(), Some("assistant" | "user")) {
                        self.poll_session(&id).await;
                    }
                    news
                }
                Event::Asked { id: asked, request } => {
                    self.ask_person(&id, &open, &mut waiting, asked, request);
                    continue;
                }
                Event::Withdrawn { id: asked } => {
                    waiting.withdraw(&asked);
                    continue;
                }
                Event::Ended => break,
            };
            self.on_news(&id, news).await;
        }
        waiting.withdraw_all();
        // First: a turn that starts now starts another.
        self.links.drop_ended(&id, &open);
        self.on_news(&id, open.gone()).await;
        open.end().await;
        tracing::info!(session = %id, "Claude Code ended");
    }

    async fn on_news(self: &Arc<Self>, id: &str, news: Vec<News>) {
        for news in news {
            // What it said before its end stands in the transcript by now.
            self.catch_up(id).await;
            match news {
                News::Ended(Some(turn), end) if self.turn_is(id, &turn) => {
                    self.on_answered(id, &turn, end).await;
                }
                // One Claude Code began by itself, or one a card ended in the
                // Chat, whose answer opened another. The regular look ends the
                // Chat's turn when Claude Code is gone.
                News::Ended(_, end) => {
                    if let End::Failed(failure) = &end {
                        if failure.kind == Kind::Gone {
                            continue;
                        }
                        let turn = self.with(id, |s| s.turn_id()).flatten();
                        self.keep_words(id, turn.as_deref(), failure);
                    }
                    self.on_idle(id).await;
                }
                News::Lost(Some(turn)) => {
                    // The harness hands it over again.
                    self.with(id, |s| {
                        if let Some(running) = s.turn.as_mut().filter(|t| t.id == turn) {
                            running.untyped = true;
                            s.typed_entry = None;
                        }
                    });
                    let gone = End::Failed(Failure::gone());
                    self.on_answered(id, &turn, gone).await;
                }
                News::Lost(None) => {
                    self.give_up_steers(id, "Claude Code did not take them")
                        .await;
                }
            }
        }
    }

    /// Ends the Chat's turn `turn`.
    async fn on_answered(self: &Arc<Self>, id: &str, turn: &str, end: End) {
        let (status, extra) = match end {
            End::Done => ("completed", json!({})),
            End::Stopped { .. } => ("cancelled", json!({})),
            End::Failed(failure) => {
                self.keep_words(id, Some(turn), &failure);
                ("failed", report(&failure))
            }
        };
        self.end_turn_of(id, Some(turn), status, extra, false).await;
    }

    /// Keeps what went wrong for the turn's end, unless the transcript or the
    /// proxy said it already.
    fn keep_words(&self, id: &str, turn: Option<&str>, failure: &Failure) {
        if failure.kind == Kind::Gone {
            return;
        }
        self.with(id, |s| {
            if turn.is_some() && s.turn_id().as_deref() == turn {
                s.failure.get_or_insert_with(|| accounts::Failure::Api {
                    message: failure.words.clone(),
                });
            }
        });
    }
}

fn report(failure: &Failure) -> Value {
    let mut report = json!({ "reason": failure.words });
    if failure.kind == Kind::Gone {
        report["error_kind"] = json!("agent_exited");
    }
    report
}
