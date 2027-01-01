//! Who has to act next, from the same read as the list.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Entry, Kind, LastTurn, Part, State, TurnStatus, stuck_at};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Turn {
    #[serde(flatten)]
    pub first: Reason,
    pub also: Vec<Reason>,
}

/// In the order a screen shows them.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    Person,
    Chat,
    Waiting,
    Idle,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Card,
    Action,
    Failed,
    StuckObserver,
    HeldMessages,
    Running,
    Continuing,
    Subagent,
    Timer,
    Observer,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reason {
    pub whose: Whose,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub until_event: bool,
}

impl Reason {
    fn new(whose: Whose, why: Why, since_ms: Option<i64>) -> Self {
        Self {
            whose,
            why: Some(why),
            since_ms,
            until_ms: None,
            until_event: false,
        }
    }
}

fn reason(item: &Entry) -> Option<Reason> {
    let (whose, why) = match item.state {
        State::NeedsYou if item.held_message => (Whose::Person, Why::HeldMessages),
        State::NeedsYou if item.kind == Kind::Action => (Whose::Person, Why::Action),
        State::NeedsYou => (Whose::Person, Why::Card),
        State::Stuck => (Whose::Person, Why::StuckObserver),
        State::Waiting => match item.kind {
            Kind::Subagent => (Whose::Chat, Why::Subagent),
            Kind::Timer => (Whose::Waiting, Why::Timer),
            Kind::Observer => (Whose::Waiting, Why::Observer),
            _ => (Whose::Waiting, Why::Command),
        },
        // Nobody waits for it, even if it runs for good.
        State::Running => return None,
    };
    let since_ms = if item.state == State::Stuck {
        item.until_ms.and_then(stuck_at)
    } else {
        item.since_ms
    };
    Some(Reason {
        whose,
        why: Some(why),
        since_ms,
        until_ms: item.until_ms,
        until_event: item.state == State::Waiting && item.until_ms.is_none(),
    })
}

pub(super) fn next(items: &[Entry], turn: Option<LastTurn>, unknown: &[Part]) -> Turn {
    let mut reasons: Vec<_> = items.iter().filter_map(reason).collect();
    if let Some(turn) = turn {
        if turn.runs() {
            reasons.push(Reason::new(Whose::Chat, Why::Running, Some(turn.began_at)));
        } else if turn.continues {
            // A queued message already has the next turn, even after a failure or a stop.
            reasons.push(Reason::new(Whose::Chat, Why::Continuing, None));
        } else if turn.status == TurnStatus::Failed {
            let goes_on = items.iter().any(|item| item.state == State::Waiting);
            let whose = if goes_on {
                Whose::Waiting
            } else {
                Whose::Person
            };
            if turn.holds_queue && !goes_on {
                reasons.push(Reason::new(whose, Why::HeldMessages, turn.ended_at));
            }
            reasons.push(Reason::new(whose, Why::Failed, turn.ended_at));
        }
    }
    // What brings a failed chat back stands before its failure.
    let after = |r: &Reason| r.whose == Whose::Waiting && r.why == Some(Why::Failed);
    reasons.sort_by_key(|r| (r.whose, after(r), r.since_ms.is_none(), r.since_ms));
    let mut reasons = reasons.into_iter();
    let first = reasons.next().unwrap_or(Reason {
        whose: if unknown.is_empty() {
            Whose::Idle
        } else {
            Whose::Unknown
        },
        why: None,
        since_ms: None,
        until_ms: None,
        until_event: false,
    });
    Turn {
        first,
        also: reasons.collect(),
    }
}

#[cfg(test)]
mod tests;
