//! Who may act on a simulator right now. A person at the console can take
//! control (`ios-simulator::control`): until they give it back, or stop
//! renewing it, everybody else is refused at once, and what was under way
//! ends first. The same rules as the wheel of the `computer` worker.
//!
//! It keeps out agents of a chat, not programs on this machine: a call that no
//! chat makes counts as a person's, and the word a holder is known by tells one
//! window from another. It is no password.

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::Notify;

use crate::bridge::now_ms;

/// One hold lasts at most this long: whoever has control renews it, and one
/// who went away lets go within a minute.
pub const MAX_SECONDS: u64 = 60;
/// How long an act under way has to end before control changes hands all the
/// same: a simulator that hangs is no reason to keep a person from it.
const ACT_ENDS_WITHIN: Duration = Duration::from_secs(5);

const STOPPED: &str = "stopped: a person took control of this simulator";
const BUSY: &str = "busy: a person has control of this simulator. Wait until `control` is gone \
from ios-simulator::devices::list, then take a new screenshot: they may have changed the screen";

/// Whether an agent's chat makes this call: the harness names the chat on the
/// call itself, or in the baggage of its turn. Read it in the handler's own
/// task.
pub fn called_by_a_chat() -> bool {
    use opentelemetry::baggage::BaggageExt;
    let named = |value: &str| !value.trim().is_empty();
    let on_the_call = iii_sdk::current_invocation()
        .and_then(|call| call.metadata?.get("__harness_session")?.as_str().map(named))
        .unwrap_or(false);
    on_the_call
        || opentelemetry::Context::current()
            .baggage()
            .get("iii.session.id")
            .is_some_and(|id| named(id.as_ref()))
}

/// Who makes a call.
#[derive(Debug, Clone, Copy)]
pub struct Caller<'a> {
    pub chat: bool,
    /// The word they took control with.
    pub holder: Option<&'a str>,
}

impl<'a> Caller<'a> {
    pub fn of_this_call(holder: Option<&'a str>) -> Self {
        Self {
            chat: called_by_a_chat(),
            holder,
        }
    }
}

#[derive(Debug, Clone)]
struct Hold {
    holder: String,
    since_ms: i64,
    until: Instant,
}

/// Control as it is told: never the word of whoever has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ControlTold {
    pub since_ms: i64,
    /// It ends then, unless it is renewed.
    pub until_ms: i64,
    /// It is the control of the `holder` who asks.
    pub yours: bool,
}

impl Hold {
    fn told(&self, asker: Option<&str>) -> ControlTold {
        let left = self.until.saturating_duration_since(Instant::now());
        ControlTold {
            since_ms: self.since_ms,
            until_ms: now_ms() + left.as_millis() as i64,
            yours: asker == Some(self.holder.as_str()),
        }
    }
}

#[derive(Default)]
struct Simulator {
    hold: Option<Hold>,
    /// Acts under way.
    acts: usize,
}

/// Forget a simulator nothing is known of.
fn tidy(simulators: &mut HashMap<String, Simulator>, key: &str) {
    if simulators
        .get(key)
        .is_some_and(|s| s.acts == 0 && s.hold.is_none())
    {
        simulators.remove(key);
    }
}

impl Simulator {
    fn held(&self) -> Option<&Hold> {
        self.hold.as_ref().filter(|h| h.until > Instant::now())
    }
}

/// What asking for control came to.
#[derive(Debug)]
pub struct Asked {
    /// Control as it is now; `None` when nobody has it.
    pub control: Option<ControlTold>,
    /// It is somebody else's now than before.
    pub changed: bool,
}

/// Control of every simulator, keyed `<tenant>/<udid>`.
#[derive(Default)]
pub struct Controls {
    simulators: StdMutex<HashMap<String, Simulator>>,
    act_ended: Notify,
}

/// An act under way: control waits for it, and it asks whether it may go on.
pub struct Act {
    controls: Arc<Controls>,
    key: String,
    chat: bool,
    holder: Option<String>,
}

impl Act {
    /// Refuse to go on when somebody took control since it began. Ask after
    /// everything that takes time, right before the simulator is touched or
    /// looked at.
    pub fn check(&self) -> Result<(), String> {
        let caller = Caller {
            chat: self.chat,
            holder: self.holder.as_deref(),
        };
        self.controls
            .may(&self.key, caller)
            .map_err(|_| STOPPED.to_string())
    }

    pub fn by_a_chat(&self) -> bool {
        self.chat
    }
}

impl Drop for Act {
    fn drop(&mut self) {
        let mut simulators = self.controls.lock();
        if let Some(simulator) = simulators.get_mut(&self.key) {
            simulator.acts = simulator.acts.saturating_sub(1);
        }
        tidy(&mut simulators, &self.key);
        drop(simulators);
        self.controls.act_ended.notify_waiters();
    }
}

impl Controls {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Simulator>> {
        self.simulators.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Refuse a caller while somebody else has control.
    pub fn may(&self, key: &str, caller: Caller<'_>) -> Result<(), String> {
        may(self.lock().get(key), caller)
    }

    /// Begin an act, or refuse it.
    pub fn begin(self: &Arc<Self>, key: &str, caller: Caller<'_>) -> Result<Act, String> {
        let mut simulators = self.lock();
        may(simulators.get(key), caller)?;
        simulators.entry(key.to_string()).or_default().acts += 1;
        Ok(Act {
            controls: self.clone(),
            key: key.to_string(),
            chat: caller.chat,
            holder: caller.holder.map(str::to_string),
        })
    }

    pub fn told(&self, key: &str, asker: Option<&str>) -> Option<ControlTold> {
        let simulators = self.lock();
        Some(simulators.get(key)?.held()?.told(asker))
    }

    /// Take control for `seconds`, or go on with one's own; with 0, give one's
    /// own back. `if_free` takes it from nobody else. Nothing new begins from
    /// here on; [`Self::acts_end`] waits for what is under way.
    pub fn ask(&self, key: &str, holder: &str, seconds: u64, if_free: bool) -> Asked {
        let mut simulators = self.lock();
        let simulator = simulators.entry(key.to_string()).or_default();
        let before = simulator.held().map(|h| (h.holder == holder, h.since_ms));
        let mine = before.and_then(|(mine, since_ms)| mine.then_some(since_ms));
        let taken = before.is_some() && mine.is_none();
        let changed = if seconds == 0 {
            if mine.is_some() {
                simulator.hold = None;
            }
            mine.is_some()
        } else if taken && if_free {
            false
        } else {
            simulator.hold = Some(Hold {
                holder: holder.to_string(),
                since_ms: mine.unwrap_or_else(now_ms),
                until: Instant::now() + Duration::from_secs(seconds.min(MAX_SECONDS)),
            });
            mine.is_none()
        };
        let control = simulator.held().map(|h| h.told(Some(holder)));
        tidy(&mut simulators, key);
        Asked { control, changed }
    }

    /// Wait until no act is under way, 5 seconds at most.
    pub async fn acts_end(&self, key: &str) {
        let _ = tokio::time::timeout(ACT_ENDS_WITHIN, self.no_act(key)).await;
    }

    async fn no_act(&self, key: &str) {
        loop {
            // Listening before looking: an act that ends in between is heard.
            let mut ended = std::pin::pin!(self.act_ended.notified());
            ended.as_mut().enable();
            if self.lock().get(key).is_none_or(|s| s.acts == 0) {
                return;
            }
            ended.await;
        }
    }

    /// Take out the holds that ended without a word, and name their simulators.
    pub fn lapse(&self) -> Vec<String> {
        let mut simulators = self.lock();
        let lapsed: Vec<String> = simulators
            .iter()
            .filter(|(_, s)| s.hold.is_some() && s.held().is_none())
            .map(|(key, _)| key.clone())
            .collect();
        for key in &lapsed {
            if let Some(simulator) = simulators.get_mut(key) {
                simulator.hold = None;
            }
            tidy(&mut simulators, key);
        }
        lapsed
    }

    /// The simulator was deleted.
    pub fn forget(&self, key: &str) {
        self.lock().remove(key);
    }
}

fn may(simulator: Option<&Simulator>, caller: Caller<'_>) -> Result<(), String> {
    match simulator.and_then(Simulator::held) {
        // No chat has control, whatever word it says.
        Some(hold) if caller.chat || caller.holder != Some(hold.holder.as_str()) => {
            Err(BUSY.into())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "default/U1";

    fn person(holder: &str) -> Caller<'_> {
        Caller {
            chat: false,
            holder: Some(holder),
        }
    }

    const AGENT: Caller<'static> = Caller {
        chat: true,
        holder: None,
    };

    /// An agent that learned the word is still an agent.
    const SPY: Caller<'static> = Caller {
        chat: true,
        holder: Some("a"),
    };

    #[test]
    fn only_the_holder_acts_until_control_is_given_back() {
        let c = Arc::new(Controls::default());
        assert!(c.begin(KEY, AGENT).is_ok());
        let asked = c.ask(KEY, "a", 30, false);
        assert!(asked.changed && asked.control.unwrap().yours);

        assert!(c.begin(KEY, AGENT).is_err());
        assert!(c.begin(KEY, SPY).is_err());
        assert!(c.begin(KEY, person("b")).is_err());
        assert!(c.begin(KEY, person("a")).is_ok());
        // Another simulator is not theirs.
        assert!(c.begin("default/U2", AGENT).is_ok());

        // Somebody else can't give it back.
        assert!(!c.ask(KEY, "b", 0, false).changed);
        assert!(c.begin(KEY, AGENT).is_err());
        let given = c.ask(KEY, "a", 0, false);
        assert!(given.changed && given.control.is_none());
        assert!(c.begin(KEY, AGENT).is_ok());
        assert!(c.lock().is_empty(), "nothing is kept of a free simulator");
    }

    #[test]
    fn a_touch_takes_control_from_nobody() {
        let c = Controls::default();
        assert!(c.ask(KEY, "a", 30, true).changed);
        assert!(!c.ask(KEY, "a", 30, true).changed);
        let theirs = c.ask(KEY, "b", 30, true);
        assert!(!theirs.changed && !theirs.control.unwrap().yours);
        // Pressing the button does.
        assert!(c.ask(KEY, "b", 30, false).changed);
        assert!(c.may(KEY, person("a")).is_err());
    }

    #[test]
    fn control_ends_by_itself_and_that_is_told_once() {
        let c = Controls::default();
        c.ask(KEY, "a", 30, false);
        assert!(c.lapse().is_empty());
        c.lock().get_mut(KEY).unwrap().hold.as_mut().unwrap().until = Instant::now();
        assert!(c.may(KEY, AGENT).is_ok());
        assert!(c.told(KEY, Some("a")).is_none());
        assert_eq!(c.lapse(), [KEY]);
        assert!(c.lapse().is_empty());
    }

    #[test]
    fn a_hold_is_never_longer_than_a_minute() {
        let c = Controls::default();
        let told = c.ask(KEY, "a", 86_400, false).control.unwrap();
        assert!(told.until_ms - now_ms() <= 60_000, "{told:?}");
    }

    #[tokio::test]
    async fn taking_control_waits_for_the_act_under_way() {
        let c = Arc::new(Controls::default());
        let act = c.begin(KEY, SPY).unwrap();
        assert!(act.check().is_ok());
        c.ask(KEY, "a", 30, false);
        assert!(act.check().is_err());
        let taking = tokio::spawn({
            let c = c.clone();
            async move { c.acts_end(KEY).await }
        });
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(!taking.is_finished());
        drop(act);
        tokio::time::timeout(Duration::from_secs(1), taking)
            .await
            .expect("it hears the act end")
            .unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn an_act_that_hangs_keeps_nobody_out() {
        let c = Arc::new(Controls::default());
        let _hangs = c.begin(KEY, AGENT).unwrap();
        let began = tokio::time::Instant::now();
        c.ask(KEY, "a", 30, false);
        c.acts_end(KEY).await;
        assert!(began.elapsed() >= ACT_ENDS_WITHIN);
        assert!(began.elapsed() < ACT_ENDS_WITHIN * 2);
    }
}
