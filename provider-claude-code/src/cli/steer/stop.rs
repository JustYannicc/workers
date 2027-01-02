//! Escape alone lets Claude Code run the queue. Recall it first, only
//! while Claude Code offers to do that in an otherwise empty prompt.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::cli::pane::Pane;
use crate::cli::put_back::Typed;
use crate::cli::sess::{Sess, Steer};
use crate::cli::util::{now_ms, sleep_ms};
use crate::cli::worker::Worker;

pub(crate) const STOPPED: &str = "You stopped Claude Code before it read your queued message.";

pub(crate) const INTERRUPTED: &str =
    "Stop interrupted the queue. Claude Code may already have read your message.";

pub(crate) struct Stop {
    turn: String,
    at: Instant,
    escaped: bool,
    draft: bool,
}

impl Stop {
    pub(crate) fn new(turn: &str) -> Self {
        Self {
            turn: turn.into(),
            at: Instant::now(),
            escaped: false,
            draft: false,
        }
    }

    fn includes(&self, steer: &Steer) -> bool {
        self.turn == steer.turn_id
    }

    pub(crate) fn recent(&self, turn: &str) -> bool {
        self.turn == turn && self.at.elapsed() < Duration::from_secs(5)
    }
}

pub(super) fn stopped(s: &Sess, steer: &Steer) -> bool {
    s.steer_stop
        .as_ref()
        .is_some_and(|stop| stop.includes(steer))
        || s.turn
            .as_ref()
            .is_some_and(|t| t.id == steer.turn_id && t.stopping && !t.switched)
}

impl Worker {
    /// Do not wait for a report or a notice before pressing Escape.
    pub(crate) fn lost_on_stop(self: &Arc<Self>, id: &str, lost: &[Steer], notice: &'static str) {
        if lost.is_empty() {
            return;
        }
        self.tell(id, "lost", lost);
        self.save_state();
        let (me, id) = (self.clone(), id.to_string());
        tokio::spawn(async move { me.notice(&id, notice).await });
    }

    /// Recheck the unread messages on each look. A queued_command can
    /// arrive as Up is pressed. Only take what still stands there in full.
    pub(crate) async fn recall_steers(&self, id: &str, turn: &str, pane: &Pane) -> Vec<Steer> {
        let started = self
            .with(id, |s| {
                let stop = s.steer_stop.as_ref().filter(|stop| stop.turn == turn)?;
                let waiting = s
                    .steers
                    .iter()
                    .any(|p| stop.includes(p) && p.typed.is_some());
                (waiting && pane.recall_queue()).then_some(stop.at)
            })
            .flatten();
        let Some(started) = started else {
            self.keep_draft_on_stop(id, turn, pane);
            return vec![];
        };
        while started.elapsed() < Duration::from_millis(460) {
            let found = self.with(id, |s| {
                let stop = s.steer_stop.as_ref().filter(|stop| stop.at == started)?;
                let texts: Vec<_> = s
                    .steers
                    .iter()
                    .filter(|p| stop.includes(p))
                    .filter_map(|p| p.typed.clone())
                    .collect();
                if texts.is_empty() || s.turn.as_ref().is_none_or(|t| t.id != turn) {
                    return Some(vec![]);
                }
                pane.find_recalled(&texts, s.pasted)
                    .filter(|found| found.sure)?;
                // Hold the next paste if the person edits this before erasure.
                s.kept.store(true, Ordering::SeqCst);
                let before_queue = s
                    .typed
                    .take()
                    .filter(|t| t.read)
                    .map(|t| t.texts)
                    .unwrap_or_default();
                s.typed = Some(Typed {
                    texts,
                    before_queue: Some(before_queue),
                    ..Typed::new("")
                });
                Some(
                    s.steers
                        .extract_if(.., |p| stop.includes(p) && p.typed.is_some())
                        .collect(),
                )
            });
            match found {
                Some(None) => sleep_ms(15).await,
                // The queue ran while Up was in flight. It may have
                // recalled history instead, so leave that prompt alone.
                Some(Some(taken)) if taken.is_empty() => break,
                Some(Some(taken)) => return taken,
                None => return vec![],
            }
        }
        self.keep_draft_on_stop(id, turn, pane);
        vec![]
    }

    /// Do not send the next message behind a draft or mistake the draft for
    /// the turn's own message when Escape leaves it in place.
    fn keep_draft_on_stop(&self, id: &str, turn: &str, pane: &Pane) {
        self.with(id, |s| {
            if let Some(stop) = s.steer_stop.as_mut().filter(|stop| stop.turn == turn)
                && pane.draft().is_some_and(|d| !d.is_empty())
            {
                stop.draft = true;
                s.kept.store(true, Ordering::SeqCst);
                s.typed = None;
            }
        });
    }
}

/// An older terminal or a missed redraw ran the queue anyway. Several
/// transcript lines can describe a single prompt. Interrupt it only once.
pub(super) fn interrupt(s: &mut Sess, pane: Option<&Pane>, taken: &[Steer]) -> bool {
    let Some(stop) = s.steer_stop.as_mut() else {
        return false;
    };
    if s.turn.is_some() || !taken.iter().all(|p| stop.recent(&p.turn_id)) {
        return false;
    }
    if !stop.escaped {
        stop.escaped = true;
        let empty = pane
            .and_then(Pane::draft)
            .is_some_and(|draft| draft.is_empty());
        stop.draft |= !pane.is_some_and(|p| matches!(p.escape(), Ok(true))) || !empty;
        if !stop.draft {
            let texts: Option<Vec<_>> = taken.iter().map(|p| p.typed.clone()).collect();
            s.typed = texts.map(|texts| Typed {
                texts,
                read: true,
                ..Typed::new("")
            });
        }
    }
    if stop.draft {
        // The person's draft was there first, even if the words match.
        s.typed = None;
        return true;
    }
    // follow_prompt joins subsequent lines to this one.
    if let Some(typed) = &mut s.typed {
        typed.before_queue = Some(Vec::new());
        typed.stopped = Some(now_ms());
    }
    true
}
