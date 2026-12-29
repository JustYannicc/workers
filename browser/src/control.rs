//! Who has a tab: the person who took control of it, and the steps under way
//! in it. Plain state, one per tab; `functions::control` holds every call to
//! it and tells who follows.
//!
//! While a person has a tab nobody else acts in it or reads it. The word they
//! say with each call tells one screen from another and is no password; from an
//! agent, or a worker that calls for others, not even that word passes.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use iii_sdk::IIIClient;
use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::person::{self, Asking};
use crate::session::now_ms;

mod closing;
pub mod step;
pub use closing::Closing;
pub use step::Step;

/// How long one hold may last (seconds): a screen that shows the tab renews
/// it, and one that went away lets go within a minute.
pub const HOLD_SECONDS: RangeInclusive<u64> = 1..=60;
/// How long a step under way has to end before the person has the tab all the
/// same: a page that hangs is no reason to keep them from it.
pub const ENDS_WITHIN: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 5_000 });
/// An agent counts as working in a tab until this long after its last step, so
/// that the pause between two steps doesn't read as an end.
pub const AGENT_QUIET: Duration = Duration::from_secs(5);
/// A hold that is over still keeps the others out while the tab is put in
/// order after it, this long at most.
const PUT_IN_ORDER: Duration = Duration::from_secs(10);
/// Events of a page wait in line before the worker reads them, and carry the
/// time they happened. That is told by the clock of this machine, to within this.
const CLOCKS_DIFFER_MS: i64 = 50;
/// How long after a hold an event without such a time still counts as from it.
pub(crate) const READ_WITHIN: Duration = Duration::from_secs(2);
/// Longest word a holder may call itself.
const MAX_HOLDER_LEN: usize = 128;

/// What everybody else is told while a person has the tab.
pub const BUSY: &str = "busy: a person has control of this tab, and nobody else acts in it or \
     reads it meanwhile. Wait until they give it back (`hold` is gone from \
     browser::sessions::list), then read the page again: they may have changed it, and refs from \
     before no longer count.";
/// What a step that waited its turn is told when the tab was taken first.
pub const TAKEN_BEFORE: &str = "busy: a person took control of this tab before this step began, so \
     nothing was done. Wait until they give the tab back (`hold` is gone from \
     browser::sessions::list), then read the page again.";
/// What an act is told that had only got ready for it: the page may have
/// scrolled, or a field have the focus.
pub const TAKEN_BEFORE_ACT: &str = "busy: a person took control of this tab before this step got to \
     act: nothing was clicked or typed. Wait until they give the tab back (`hold` is gone from \
     browser::sessions::list), then read the page again.";
/// What a step that reads is told when the tab was taken before it ended.
pub const TAKEN_MEANWHILE: &str = "busy: a person took control of this tab before this step \
     ended, so its answer is not told. It may have taken effect. Wait until they give the tab \
     back (`hold` is gone from browser::sessions::list), then read the page again.";
/// What a person's first click or key is told while an agent's step is under way.
pub const AGENT_ACTS: &str = "busy: an agent is in the middle of a step in this tab. Take control \
     first (browser::sessions::hold).";

/// The word a holder calls itself, trimmed; `None` for none, or one too long.
pub fn word(said: Option<&str>) -> Option<String> {
    let said = said?.trim();
    (!said.is_empty() && said.chars().count() <= MAX_HOLDER_LEN).then(|| said.to_string())
}

/// What a person is told who takes a tab while the worker closes it.
pub const CLOSES: &str = "busy: this tab is being closed, or the data of its browser profile is \
     being cleared. Try again in a moment.";

/// Who makes a call, as far as control of a tab goes.
#[derive(Debug, Clone)]
pub struct Caller {
    /// Whom the call is for: only a person has a tab.
    pub from: person::Caller,
    /// The word it says, if any.
    pub holder: Option<String>,
}

impl Caller {
    /// Whoever makes the call `by`, who says `holder`. Without a word it has no
    /// tab whoever it is, and the engine is not asked for a missing name.
    pub async fn calling(by: &Asking, iii: &IIIClient, holder: Option<&str>) -> Self {
        let holder = word(holder);
        let from = if holder.is_some() {
            by.caller(iii).await
        } else {
            by.says().unwrap_or(person::Caller::Nameless)
        };
        Self { from, holder }
    }

    /// An agent's turn, or something the harness does for one.
    pub fn is_agent(&self) -> bool {
        self.from == person::Caller::Agent
    }

    pub fn is_person(&self) -> bool {
        self.from == person::Caller::Other
    }

    fn has(&self, hold: &Hold) -> bool {
        self.is_person() && self.holder.as_deref() == Some(hold.holder.as_str())
    }
}

/// A person's control of a tab: until it ends, nobody else does anything there.
#[derive(Debug, Clone)]
struct Hold {
    /// Which one it is, counted per tab.
    nth: u64,
    /// When it was taken, by the clock people see.
    since_ms: i64,
    /// When it ends, unless it is renewed.
    until: Instant,
    /// What the holder calls itself. It is compared, and never told.
    holder: String,
    /// They are giving it back: it is not renewed any more, only taken anew.
    leaving: bool,
}

/// A person's control of a tab, as it is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct HoldTold {
    pub since_ms: i64,
    /// It ends then, unless it is renewed.
    pub until_ms: i64,
    /// It is the hold of the `holder` who asks.
    pub yours: bool,
}

/// What came of taking a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// It is theirs now, and was nobody's.
    Fresh,
    /// It was theirs already, and lasts on.
    Kept,
    /// Somebody else has it, and keeps it.
    SomebodyElses,
    /// It was asked for only between an agent's steps, and one is under way.
    AgentActs,
    /// The worker is closing it: nobody takes it until that is over.
    Closes,
}

struct UnderWay {
    function: &'static str,
    agent: bool,
    person: bool,
    /// The word of the person whose step it is.
    holder: Option<String>,
    /// Somebody else took the tab since it began.
    overtaken: bool,
    /// Its call is over, and a script it left in the page is not: nobody waits
    /// for that.
    outlived: bool,
}

#[derive(Default)]
struct State {
    hold: Option<Hold>,
    /// How many times somebody took it.
    taken: u64,
    /// How many times it changed hands: taken or given back.
    turns: u64,
    /// When the last hold ended, by the clock people see and by one nobody sets.
    ended: Option<(i64, Instant)>,
    /// How many are closing it now.
    closing: u32,
    steps: BTreeMap<u64, UnderWay>,
    next_step: u64,
    agent_left: Option<Instant>,
}

impl State {
    fn hold(&self) -> Option<&Hold> {
        let now = Instant::now();
        self.hold.as_ref().filter(|h| h.until + PUT_IN_ORDER > now)
    }

    /// The hold of `holder` that can still go on.
    fn theirs(&mut self, holder: &str) -> Option<&mut Hold> {
        let now = Instant::now();
        self.hold
            .as_mut()
            .filter(|h| h.holder == holder && !h.leaving && h.until > now)
    }

    /// An agent's call that is being served.
    fn agent_step(&self) -> Option<&'static str> {
        let mut steps = self.steps.values();
        steps.find(|s| s.agent && !s.outlived).map(|s| s.function)
    }

    /// A step somebody was overtaken in, whose call is over (`outlived`) or not.
    fn overtaken(&self, outlived: bool) -> Option<&'static str> {
        let mut steps = self.steps.values();
        let step = steps.find(|s| s.overtaken && s.outlived == outlived);
        step.map(|s| s.function)
    }
}

/// Who has one tab. Kept with the tab, in memory: a worker that starts again
/// knows of no hold.
#[derive(Default)]
pub struct Control {
    state: Mutex<State>,
    /// The tab was taken or given back, or a step or a closing ended.
    changed: Notify,
}

impl std::fmt::Debug for Control {
    /// Without the word of whoever has it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control").finish_non_exhaustive()
    }
}

impl Control {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn held(&self) -> bool {
        self.state().hold().is_some()
    }

    /// A person's call may finish after they give the tab back.
    pub(crate) fn person_working(&self) -> bool {
        self.state().steps.values().any(|step| step.person)
    }

    /// Listen before checking the hold, so a change cannot be missed.
    pub(crate) fn changed(&self) -> impl Future<Output = ()> + '_ {
        self.changed.notified()
    }

    /// The hold as `caller` is told of it.
    pub fn told(&self, caller: &Caller) -> Option<HoldTold> {
        let state = self.state();
        let hold = state.hold().filter(|h| !(h.leaving && caller.has(h)))?;
        let left = hold.until.saturating_duration_since(Instant::now());
        Some(HoldTold {
            since_ms: hold.since_ms,
            until_ms: now_ms() + left.as_millis() as i64,
            yours: caller.has(hold),
        })
    }

    /// Whether what `holder` does in the live picture counts now.
    pub fn drives(&self, holder: &str) -> bool {
        self.state().theirs(holder).is_some()
    }

    /// Refuse everybody but whoever has the tab.
    pub fn refuse(&self, caller: &Caller) -> Result<(), &'static str> {
        match self.state().hold() {
            Some(hold) if !caller.has(hold) => Err(BUSY),
            _ => Ok(()),
        }
    }

    /// Counts each time the tab is taken or given back: whoever reads the page
    /// and has to wait for it compares before and after.
    pub fn turns(&self) -> u64 {
        self.state().turns
    }

    /// Whether what the page did at `at_ms` may be from while a person had the
    /// tab, though it is only read now. `None`: nobody can say when it was.
    pub fn theirs_at(&self, at_ms: Option<i64>) -> bool {
        let state = self.state();
        if state.hold().is_some() {
            return true;
        }
        let Some((ended_ms, ended)) = state.ended else {
            return false;
        };
        match at_ms {
            Some(at_ms) => at_ms <= ended_ms + CLOCKS_DIFFER_MS,
            None => ended.elapsed() < READ_WITHIN,
        }
    }

    // ── steps ───────────────────────────────────────────────────────────

    /// Begin a step, unless somebody else has the tab. True beside it when an
    /// agent begins to work here.
    pub fn begin(
        self: &Arc<Self>,
        caller: &Caller,
        function: &'static str,
    ) -> Result<(Step, bool), &'static str> {
        let begins = caller.is_agent() && !self.agent_working();
        let mut state = self.state();
        if state.hold().is_some_and(|hold| !caller.has(hold)) {
            return Err(BUSY);
        }
        let id = state.next_step;
        state.next_step += 1;
        state.steps.insert(
            id,
            UnderWay {
                function,
                agent: caller.is_agent(),
                person: caller.is_person(),
                holder: caller.holder.clone(),
                overtaken: false,
                outlived: false,
            },
        );
        let (held, turns) = (state.hold().is_some(), state.turns);
        Ok((Step::new(self.clone(), id, held, turns), begins))
    }

    /// The function of an agent's step that is under way.
    pub fn agent_step(&self) -> Option<&'static str> {
        self.state().agent_step()
    }

    /// An agent's step is under way, or one ended a moment ago and another may
    /// follow: none does while a person has the tab.
    pub fn agent_working(&self) -> bool {
        let state = self.state();
        state.steps.values().any(|step| step.agent)
            || state.hold().is_none()
                && state
                    .agent_left
                    .is_some_and(|left| left.elapsed() < AGENT_QUIET)
    }

    /// Wait until the steps somebody was overtaken in have ended, for `within`
    /// at most; the function of one that has not. A script that outlived its
    /// call is only named.
    pub async fn settled(&self, within: Duration) -> Option<&'static str> {
        let deadline = Instant::now() + within;
        loop {
            // Listen before looking, so that no end is missed in between.
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let left = self.state().overtaken(false);
            let Some(left) = left else {
                return self.state().overtaken(true);
            };
            if tokio::time::timeout_at(deadline, changed).await.is_err() {
                return Some(left);
            }
        }
    }

    /// Returns once nobody has the tab.
    pub async fn free(&self) {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let Some(over) = self.state().hold().map(|h| h.until + PUT_IN_ORDER) else {
                return;
            };
            let _ = tokio::time::timeout_at(over, changed).await;
        }
    }

    // ── the hold ────────────────────────────────────────────────────────

    /// Take the tab, or go on with a hold that is `holder`'s already. One that
    /// is somebody else's stays theirs. With `if_idle`, not while an agent's
    /// step is under way.
    pub fn take(&self, seconds: u64, holder: &str, if_idle: bool) -> Taken {
        let mut state = self.state();
        let until = ends(seconds);
        if let Some(hold) = state.theirs(holder) {
            hold.until = until;
            return Taken::Kept;
        }
        if state.hold().is_some_and(|hold| hold.holder != holder) {
            return Taken::SomebodyElses;
        }
        if state.closing > 0 {
            return Taken::Closes;
        }
        if if_idle && state.agent_step().is_some() {
            return Taken::AgentActs;
        }
        state.taken += 1;
        state.turns += 1;
        state.hold = Some(Hold {
            nth: state.taken,
            since_ms: now_ms(),
            until,
            holder: holder.to_string(),
            leaving: false,
        });
        // What they do themselves goes on.
        for step in state.steps.values_mut() {
            step.overtaken |= step.agent || step.holder.as_deref() != Some(holder);
        }
        drop(state);
        self.changed.notify_waiters();
        Taken::Fresh
    }

    /// Go on with a hold that is still `holder`'s; false when it is not, and
    /// nothing changed.
    pub fn renew(&self, seconds: u64, holder: &str) -> bool {
        match self.state().theirs(holder) {
            Some(hold) => {
                hold.until = ends(seconds);
                true
            }
            None => false,
        }
    }

    /// `holder` gives it back: which hold that was. The others wait on until
    /// it [ends](Self::end).
    pub fn leave(&self, holder: &str) -> Option<u64> {
        let mut state = self.state();
        let hold = state.theirs(holder)?;
        hold.leaving = true;
        Some(hold.nth)
    }

    /// Which hold there is now.
    pub fn now(&self) -> Option<u64> {
        self.state().hold().map(|hold| hold.nth)
    }

    /// When the `nth` hold ends; `None` once it did, or is being given back.
    pub fn until(&self, nth: u64) -> Option<Instant> {
        let state = self.state();
        let hold = state.hold.as_ref()?;
        (hold.nth == nth && !hold.leaving).then_some(hold.until)
    }

    /// The time of the `nth` hold is over: it is not renewed any more. False
    /// when it was, or is gone.
    pub fn lapse(&self, nth: u64) -> bool {
        let now = Instant::now();
        match self.state().hold.as_mut() {
            Some(hold) if hold.nth == nth && !hold.leaving && hold.until <= now => {
                hold.leaving = true;
                true
            }
            _ => false,
        }
    }

    /// The tab is anybody's again; false when it was not the `nth` hold's.
    pub fn end(&self, nth: u64) -> bool {
        let mut state = self.state();
        let given = state.hold.take_if(|hold| hold.nth == nth).is_some();
        if given {
            state.turns += 1;
            state.ended = Some((now_ms(), Instant::now()));
        }
        drop(state);
        self.changed.notify_waiters();
        given
    }
}

fn ends(seconds: u64) -> Instant {
    let seconds = seconds.clamp(*HOLD_SECONDS.start(), *HOLD_SECONDS.end());
    Instant::now() + Duration::from_secs(seconds)
}

#[cfg(test)]
mod tests;
