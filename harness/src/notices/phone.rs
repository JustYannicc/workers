//! The way to the phone: a function somebody else offers
//! (`notices.phone_function`), which writes the words and the link itself.
//!
//! [`Line`] is what the phone is to be told of one notice, and what it was told
//! last. No clock and no engine in it. Only the harness tries again, and only
//! what was surely not done: an answer that got lost may have rung.

use iii_sdk::errors::Error;
use iii_sdk::protocol::CallRequest;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Kind, PhoneChoice};
use crate::deps::Deps;
use crate::needs_you::ItemKind;

/// How long the phone function has to answer.
pub(crate) const ANSWER_MS: u64 = 15_000;
/// Between two tries of what was refused, for the first [`EAGER_MS`]; after
/// that each pause is twice the last, up to [`LONGEST_PAUSE_MS`].
const PAUSE_MS: i64 = 20_000;
const EAGER_MS: i64 = 120_000;
const LONGEST_PAUSE_MS: i64 = 600_000;
/// How long a take-back that was refused is tried again.
const TAKE_BACK_WORTH_MS: i64 = 24 * 3_600_000;

/// What the person wants of the phone, and whether there is one, at the moment
/// something happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PhoneRules {
    /// `Off` too when no function is configured.
    pub wants: PhoneChoice,
    /// The catalogue has the function.
    pub there: bool,
    /// Quiet hours: only what needs the person comes through.
    pub quiet: bool,
}

impl PhoneRules {
    pub(crate) fn takes(&self, kind: Kind) -> bool {
        match self.wants {
            PhoneChoice::Off => false,
            PhoneChoice::NeedsYou => kind.needs_person(),
            PhoneChoice::All => kind.needs_person() || !self.quiet,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Op {
    Send,
    TakeBack,
}

/// What the phone function answered: `{ result }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Answer {
    Sent,
    /// Surely not done: tried again with the same id and revision.
    Refused,
    /// Nobody can say. Never again for that revision.
    Unknown,
}

/// What waits behind a `needs-you` notice, for the phone function to tell
/// whether another way has rung for it: the index's own id, kind and time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Behind {
    pub id: String,
    pub kind: ItemKind,
    /// The index's `since_ms`, unchanged.
    pub raised_at: i64,
}

/// One call of the phone function. Nothing else ever goes there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Call {
    pub op: Op,
    pub id: String,
    pub revision: u64,
    pub kind: Kind,
    pub session_id: String,
    /// How many conversations a bundle stands for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// Only of a `needs-you` that is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Behind>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Want {
    Nothing,
    Send,
    TakeBack,
}

/// Where one notice stands with the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Line {
    pub kind: Kind,
    pub session_id: String,
    want: Want,
    /// Of what is wanted.
    revision: u64,
    due: i64,
    /// Not worth it after this.
    until: i64,
    /// When this was first tried, and the pause before the next try.
    since: Option<i64>,
    pause: i64,
    /// The call on its way. On disk before the call is made.
    busy: Option<(Op, u64)>,
    /// The phone may show it: something was sent, or may have been.
    there: bool,
    /// What is wanted now was refused or its answer got lost: the consoles do
    /// what the phone should have done.
    pub failed: bool,
}

impl Line {
    pub(crate) fn new(kind: Kind, session_id: &str) -> Self {
        Self {
            kind,
            session_id: session_id.to_owned(),
            want: Want::Nothing,
            revision: 0,
            due: 0,
            until: 0,
            since: None,
            pause: PAUSE_MS,
            busy: None,
            there: false,
            failed: false,
        }
    }

    fn want(&mut self, want: Want, revision: u64, now: i64, until: i64) {
        self.want = want;
        self.revision = revision;
        self.due = now;
        self.until = until;
        self.since = None;
        self.pause = PAUSE_MS;
        self.failed = false;
    }

    pub(crate) fn send(
        &mut self,
        kind: Kind,
        session_id: &str,
        revision: u64,
        now: i64,
        until: i64,
    ) {
        self.kind = kind;
        self.session_id = session_id.to_owned();
        self.want(Want::Send, revision, now, until);
    }

    /// Settled: what the phone may show has to go, also what is on its way.
    pub(crate) fn take_back(&mut self, revision: u64, now: i64) {
        self.want(Want::TakeBack, revision, now, now + TAKE_BACK_WORTH_MS);
    }

    /// The person has seen it: what was not sent yet isn't needed any more.
    pub(crate) fn not_needed(&mut self) {
        if self.want == Want::Send {
            self.want = Want::Nothing;
        }
    }

    /// The next call, if one is due: it is on its way from here on.
    pub(crate) fn next(&mut self, now: i64, rules: &PhoneRules) -> Option<(Op, u64)> {
        if self.busy.is_some() || self.want == Want::Nothing || self.due > now {
            return None;
        }
        let op = match self.want {
            Want::TakeBack => Op::TakeBack,
            _ => Op::Send,
        };
        let nothing_to_take = op == Op::TakeBack && !self.there;
        let unwanted = op == Op::Send && !rules.takes(self.kind);
        if nothing_to_take || unwanted || now >= self.until {
            self.want = Want::Nothing;
            return None;
        }
        if !rules.there {
            // The same as a call that finds no function.
            self.refused(now);
            return None;
        }
        self.since.get_or_insert(now);
        self.busy = Some((op, self.revision));
        self.busy
    }

    /// `true` when `answer` is that of the call on its way.
    pub(crate) fn answered(&mut self, call: (Op, u64), answer: Answer, now: i64) -> bool {
        if self.busy != Some(call) {
            return false;
        }
        self.busy = None;
        let (op, revision) = call;
        if op == Op::Send && answer != Answer::Refused {
            self.there = true;
        }
        // Something newer is wanted meanwhile: it goes next.
        if revision != self.revision || self.want == Want::Nothing {
            return true;
        }
        self.failed = answer != Answer::Sent;
        if answer == Answer::Refused {
            self.refused(now);
        } else {
            self.want = Want::Nothing;
            self.there = op == Op::Send;
        }
        true
    }

    fn refused(&mut self, now: i64) {
        self.failed = true;
        let since = *self.since.get_or_insert(now);
        if now - since >= EAGER_MS {
            self.pause = (self.pause * 2).min(LONGEST_PAUSE_MS);
        }
        self.due = now + self.pause;
    }

    /// The call a restart cut off.
    pub(crate) fn on_its_way(&self) -> Option<(Op, u64)> {
        self.busy
    }

    pub(crate) fn due_at(&self) -> Option<i64> {
        (self.busy.is_none() && self.want != Want::Nothing).then_some(self.due)
    }

    /// Nothing is wanted, on its way, or on the phone.
    pub(crate) fn is_over(&self) -> bool {
        self.busy.is_none() && self.want == Want::Nothing && !self.there
    }
}

/// What came back of a call, read strictly: only a function that isn't there
/// and a clear `refused` were surely not done.
pub(crate) fn read_answer(result: Result<Value, Error>) -> Answer {
    match result {
        Ok(value) => serde_json::from_value(value["result"].clone()).unwrap_or(Answer::Unknown),
        Err(Error::Remote { code, .. }) if code == "function_not_found" => Answer::Refused,
        Err(_) => Answer::Unknown,
    }
}

/// Call the configured phone function once.
pub(crate) async fn call(deps: &Deps, call: &Call) -> Answer {
    let Some(function_id) = deps.cfg().await.notices.phone_function.clone() else {
        return Answer::Refused;
    };
    let answer = deps
        .iii
        .call(CallRequest {
            function_id,
            payload: serde_json::to_value(call).unwrap_or(Value::Null),
            action: None,
            timeout_ms: Some(ANSWER_MS),
        })
        .await;
    let answer = read_answer(answer);
    // Never what the function said besides: that may hold words of the chat.
    if answer == Answer::Sent {
        tracing::debug!(id = %call.id, revision = call.revision, op = ?call.op, "notices: the phone has it");
    } else {
        tracing::info!(id = %call.id, revision = call.revision, op = ?call.op, ?answer, "notices: the phone may not have it");
    }
    answer
}
