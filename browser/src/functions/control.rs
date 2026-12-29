//! `browser::sessions::hold`: a person takes a tab, keeps it, and gives it
//! back. [`gated`] is the one gate every function passes that acts in a tab or
//! reads it, by its rule ([`super::rules`]); the state is `crate::control`.

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::rules::{Rule, rule};
use super::*;
use crate::control::{
    AGENT_ACTS, AGENT_QUIET, BUSY, CLOSES, Caller, ENDS_WITHIN, HOLD_SECONDS, HoldTold, Taken, step,
};

pub const SESSIONS_HOLD_ID: &str = "browser::sessions::hold";
pub const SESSIONS_HOLD_DESC: &str = "Take control of a tab for a while (at most 60 s; renew it to keep it): until it is given \
     back, only calls that say the same `holder` act in the tab or read it, and everything else \
     is refused with `busy`. A tab somebody else has stays theirs. Answers once a step under way \
     ended, or 5 s passed. seconds: 0 gives it back. For people, not agents.";
pub const HANDOFF_EXTEND_ID: &str = "browser::handoff::extend";
pub const HANDOFF_EXTEND_DESC: &str = "Give a waiting browser::handoff ten more minutes from now, or as long as its caller still \
     waits. For the person who was asked, not for agents.";

/// The page keeps its element registry (`elements.js`) here.
const FORGET_ELEMENTS: &str = "void delete window.__iiiElements";
/// How long a page that answers nothing holds up the hand-back.
const FORGETS_WITHIN: Duration = Duration::from_secs(1);

/// A request that names a tab.
pub trait Aimed {
    fn tab(&self) -> &str;
    /// The word of whoever has control. A function only agents and scripts use
    /// has no place for it, and is refused to everybody then.
    fn holder(&self) -> Option<&str> {
        None
    }
    /// A click or a key in the page: a person's first one takes control.
    fn takes(&self) -> bool {
        false
    }
}

macro_rules! aimed {
    (with holder: $($input:ty),+ $(,)?) => {$(
        impl Aimed for $input {
            fn tab(&self) -> &str {
                &self.session_id
            }
            fn holder(&self) -> Option<&str> {
                self.holder.as_deref()
            }
        }
    )+};
    ($($input:ty),+ $(,)?) => {$(
        impl Aimed for $input {
            fn tab(&self) -> &str {
                &self.session_id
            }
        }
    )+};
}

aimed!(
    snapshot::SnapshotInput,
    elements::ElementsInput,
    run::RunInput,
    steps::StepsInput,
    evaluate::EvaluateInput,
    execute::ExecuteInput,
    handoff::HandoffInput,
    dom::DomReadInput,
    styles::StylesReadInput,
    styles::StylesWriteInput,
    frame::ScreencastStartInput,
    frame::ScreencastStopInput,
    frame::FrameInput,
    stream::StreamStartInput,
    stream::StreamAnswerInput,
    stream::StreamRenewInput,
    stream::StreamStopInput,
);
aimed!(with holder:
    sessions::StopInput,
    navigate::NavigateInput,
    screenshot::ScreenshotInput,
    console::ConsoleReadInput,
    network::NetworkReadInput,
    history::HistoryInput,
    recording::RecordingStartInput,
    recording::RecordingStopInput,
    hint::PickHintInput,
    pick::PickStartInput,
    pick::PickResolveInput,
    pick::PickStopInput,
    find_in_page::FindInput,
    zoom::ZoomInput,
    pdf::PdfInput,
    history_list::HistoryListInput,
    clear_data::ClearDataInput,
    downloads::DownloadsListInput,
    downloads::DownloadInput,
    downloads::DownloadRemoveInput,
    upload::UploadInput,
    resize::ResizeInput,
    cookies::CookiesListInput,
    cookies::CookiesSetInput,
    cookies::CookiesClearInput,
);

impl Aimed for act::ActInput {
    fn tab(&self) -> &str {
        &self.session_id
    }
    fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }
    fn takes(&self) -> bool {
        !matches!(self.step.action.as_str(), "hover" | "scroll")
    }
}

/// A handler that passes the gate before it is called.
pub struct Gated<F>(F);

pub fn gated<Req, Fut, F>(handler: F) -> Gated<F>
where
    F: Fn(Req) -> Fut + Send + Sync + 'static,
{
    Gated(handler)
}

impl<F> Gated<F> {
    /// The handler is called only when its caller may do in the tab what
    /// `function_id` does ([`rule`]). A tab nobody knows has no holder, and is
    /// the handler's to answer for.
    pub fn on<Req, Resp, Fut>(
        self,
        sessions: &Arc<Sessions>,
        function_id: &'static str,
    ) -> RegisterFunction
    where
        Req: Aimed + DeserializeOwned + JsonSchema + Send + 'static,
        Resp: Serialize + JsonSchema + Send + 'static,
        F: Fn(Req) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Resp, Error>> + Send + 'static,
    {
        let rule = rule(function_id).unwrap_or(Rule::Read);
        let sessions = sessions.clone();
        let handler = Arc::new(self.0);
        RegisterFunction::new_async(move |req: Req| {
            let (sessions, handler) = (sessions.clone(), handler.clone());
            async move {
                let Some(tab) = sessions.tab(req.tab()) else {
                    return handler(req).await;
                };
                let by = Asking::now();
                // First: whoever may not use the tab is at no work in it.
                guard_closed(&sessions, &by, &tab.id).await?;
                match rule {
                    Rule::Open => return handler(req).await,
                    Rule::Watch => {
                        if tab.control.held() && by.is_for_others(&sessions.iii).await {
                            return Err(handler_err(BUSY));
                        }
                        return handler(req).await;
                    }
                    Rule::Ask | Rule::Act | Rule::Read => {}
                }
                let caller = Caller::calling(&by, &sessions.iii, req.holder()).await;
                if rule == Rule::Ask {
                    tab.control.refuse(&caller).map_err(handler_err)?;
                    return handler(req).await;
                }
                if req.takes() {
                    sessions.take_by_hand(&tab, &caller).await?;
                }
                let (step, begins) = tab
                    .control
                    .begin(&caller, function_id)
                    .map_err(handler_err)?;
                let step = Arc::new(step);
                if begins {
                    sessions.tell_after(&tab, Duration::ZERO);
                }
                let out = step::run(step.clone(), handler(req)).await;
                let told = match step.may_tell() {
                    Err(busy) if rule == Rule::Read => Err(handler_err(busy)),
                    _ => out,
                };
                drop(step);
                if caller.is_agent() {
                    sessions.tell_quiet(&tab);
                }
                told
            }
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HoldInput {
    pub session_id: String,
    /// How long to keep control (at most 60). Renew it before it ends to go
    /// on; it is given back by itself otherwise. 0 gives it back now, when it
    /// is this holder's: a waiting browser::handoff is answered with it.
    pub seconds: u64,
    /// A word of the caller's own making that nobody can guess. Whoever says it
    /// has control; it is never told.
    pub holder: String,
    /// Go on with a hold that is still this holder's, and change nothing when
    /// it is not.
    #[serde(default)]
    pub renew: bool,
    /// Take it only while no agent's step is under way, as a person's first
    /// click does.
    #[serde(default)]
    pub if_idle: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HoldOutput {
    /// Who has control now (`yours` says whether you do); absent when nobody
    /// has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<HoldTold>,
    /// The function of a step that has not ended: it goes on in the tab for a
    /// while, or, with `if_idle`, is why the tab was not taken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub still_running: Option<String>,
}

/// Take the tab for `holder`, once nobody is closing it any more.
async fn take(tab: &Tab, seconds: u64, holder: &str, if_idle: bool) -> Result<Taken, Error> {
    let taken = async {
        loop {
            match tab.control.take(seconds, holder, if_idle) {
                Taken::Closes => tab.control.closed().await,
                taken => return taken,
            }
        }
    };
    let taken = timeout(ENDS_WITHIN, taken).await;
    taken.map_err(|_| handler_err(CLOSES))
}

/// Take, keep or give back a tab. For people: an agent that could hold a tab
/// could lock its owner out.
async fn hold(sessions: &Arc<Sessions>, req: HoldInput) -> Result<HoldOutput, Error> {
    let by = Asking::now();
    for_people(sessions, &by, "control of a tab").await?;
    let caller = Caller::calling(&by, &sessions.iii, Some(&req.holder)).await;
    let holder = caller.holder.clone().ok_or_else(|| {
        handler_err(
            "control needs a `holder`: a word of at most 128 characters that only its holder knows",
        )
    })?;
    let tab = get_tab(sessions, &req.session_id).await?;
    let mut still_running = None;
    if req.seconds == 0 {
        if let Some(nth) = tab.control.leave(&holder) {
            sessions.give_back(&tab, nth, true).await;
        }
    } else if req.renew {
        if tab.control.renew(req.seconds, &holder) {
            // Said again each time: the live view may have missed it.
            sessions.streams_follow_control(&tab).await;
        }
    } else {
        match take(&tab, req.seconds, &holder, req.if_idle).await? {
            Taken::Fresh => {
                sessions.tab_taken(&tab).await;
                still_running = tab.control.settled(ENDS_WITHIN).await;
                // Nobody has much of a tab that sleeps.
                if let Err(error) = sessions.activate(&tab.id).await {
                    if let Some(nth) = tab.control.leave(&holder) {
                        sessions.give_back(&tab, nth, false).await;
                    }
                    return Err(handler_err(error));
                }
            }
            Taken::AgentActs => still_running = tab.control.agent_step(),
            Taken::Kept => sessions.streams_follow_control(&tab).await,
            Taken::SomebodyElses | Taken::Closes => {}
        }
    }
    Ok(HoldOutput {
        hold: tab.control.told(&caller),
        still_running: still_running.map(str::to_string),
    })
}

/// A script of an agent that outlived its call keeps its step until the page
/// is through with it, or gone.
pub(super) fn outlives_its_call(sessions: &Arc<Sessions>, session: &Arc<Session>) {
    let Some(step) = step::current() else {
        return;
    };
    step.outlives();
    let (sessions, session) = (sessions.clone(), session.clone());
    tokio::spawn(async move {
        while execute::still_runs(&session.page).await {}
        drop(step);
        sessions.tell_quiet(&session.tab);
    });
}

/// Refuse what is a person's, and say how an agent gets there.
pub(super) async fn for_people(sessions: &Sessions, by: &Asking, what: &str) -> Result<(), Error> {
    let refused = by.refuse_for_others(&sessions.iii, what).await;
    refused.map_err(|why| {
        handler_err(format!(
            "{why}; an agent asks a person with browser::handoff"
        ))
    })
}

/// Whether the call may see what was recorded while a person had the tab. While
/// there is none of it (`any`), nobody is asked who the call is from, and it may
/// not: what is recorded after that look stays out.
pub(super) async fn may_see_held(iii: &IIIClient, by: &Asking, any: bool) -> bool {
    any && !by.is_for_others(iii).await
}

impl Sessions {
    /// A person's first click or key: the tab is theirs from here on, unless an
    /// agent is in the middle of a step. A caller without a word takes nothing.
    async fn take_by_hand(self: &Arc<Self>, tab: &Arc<Tab>, caller: &Caller) -> Result<(), Error> {
        let Some(holder) = caller.holder.as_deref().filter(|_| caller.is_person()) else {
            return Ok(());
        };
        match take(tab, *HOLD_SECONDS.end(), holder, true).await? {
            Taken::Fresh => self.tab_taken(tab).await,
            Taken::AgentActs => return Err(handler_err(AGENT_ACTS)),
            // Somebody else's: the gate says so.
            Taken::Kept | Taken::SomebodyElses | Taken::Closes => {}
        }
        Ok(())
    }

    /// Somebody has just taken `tab`: the live picture follows, everybody hears
    /// of it, and it ends by itself.
    async fn tab_taken(self: &Arc<Self>, tab: &Arc<Tab>) {
        if let Some(nth) = tab.control.now() {
            let (sessions, tab) = (self.clone(), tab.clone());
            tokio::spawn(async move {
                while let Some(until) = tab.control.until(nth) {
                    if tab.control.lapse(nth) {
                        sessions.give_back(&tab, nth, false).await;
                        return;
                    }
                    tokio::time::sleep_until(until).await;
                }
            });
        }
        self.streams_follow_control(tab).await;
        self.tell_after(tab, Duration::ZERO);
    }

    /// End the `nth` hold of `tab`. The others wait until the page is in order:
    /// no key or button is held, and refs from before name nothing. `done`: it is
    /// given back on purpose, and the questions asked there are answered with it.
    async fn give_back(self: &Arc<Self>, tab: &Arc<Tab>, nth: u64, done: bool) {
        // Nobody drives any more, so the live picture lets go of its keys.
        self.streams_follow_control(tab).await;
        if let Some(session) = self.get(&tab.id) {
            session.clear_refs();
            // A page too busy to answer in time forgets them all the same,
            // before it answers anything asked later.
            let forget = session.page.evaluate(FORGET_ELEMENTS);
            let _ = timeout(FORGETS_WITHIN, forget).await;
        }
        let ended = tab.control.end(nth);
        if let Some(session) = self.get(&tab.id).filter(|_| ended) {
            self.expect_picture_after_hold(&session);
        }
        // Before anything that takes a while: a question must not run out of
        // time under an answer that was given.
        if ended && done {
            self.handoffs_given_back(&tab.id);
        }
        self.streams_follow_control(tab).await;
        // Taken anew meanwhile.
        if !ended {
            return;
        }
        // It may sleep again, counted from now.
        tab.touch();
        self.tell_after(tab, Duration::ZERO);
        // An agent that was at work a moment ago counts as working again.
        if tab.control.agent_working() {
            self.tell_after(tab, AGENT_QUIET);
        }
    }

    /// An agent's step ended: tell it once no other one follows, or at once to a
    /// person who has the tab, since none does.
    pub(super) fn tell_quiet(self: &Arc<Self>, tab: &Arc<Tab>) {
        let held = tab.control.held();
        self.tell_after(tab, if held { Duration::ZERO } else { AGENT_QUIET });
    }

    /// Tell that who works in `tab` changed: at once, or once an agent has been
    /// quiet for `wait`.
    fn tell_after(self: &Arc<Self>, tab: &Arc<Tab>, wait: Duration) {
        let (sessions, tab) = (self.clone(), tab.clone());
        tokio::spawn(async move {
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
                if tab.control.agent_working() {
                    return;
                }
            }
            if sessions.tab(&tab.id).is_none() {
                return;
            }
            let active = sessions.get(&tab.id).is_some();
            sessions.emit_updated(&tab, active, true).await;
        });
    }
}

pub(super) fn register_sessions_hold(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    let sx = sessions.clone();
    iii.register_function(
        SESSIONS_HOLD_ID,
        RegisterFunction::new_async(move |req: HoldInput| {
            let sx = sx.clone();
            async move { hold(&sx, req).await }
        })
        .description(SESSIONS_HOLD_DESC)
        .metadata(json!({ "internal": true, "title": "Take control of a tab" })),
    );
}

pub(super) fn register_handoff_extend(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    let sx = sessions.clone();
    iii.register_function(
        HANDOFF_EXTEND_ID,
        RegisterFunction::new_async(move |req: handoff::HandoffExtendInput| {
            let sx = sx.clone();
            async move {
                for_people(&sx, &Asking::now(), "more time for a handoff").await?;
                let extended = sx.extend_handoff(&req.handoff_id);
                if let Some(tab) = extended.as_ref().and_then(|(id, _)| sx.tab(id)) {
                    sx.tell_after(&tab, Duration::ZERO);
                }
                Ok::<_, Error>(handoff::HandoffExtendOutput {
                    ok: extended.is_some(),
                    until_ms: extended.map(|(_, until_ms)| until_ms),
                })
            }
        })
        .description(HANDOFF_EXTEND_DESC)
        .metadata(json!({ "internal": true, "title": "Give a person more time" })),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_a_person_had_recorded_stays_out_when_nobody_was_asked() {
        // Nobody listens there.
        let nobody = iii_sdk::register_worker("ws://127.0.0.1:9", iii_sdk::InitOptions::default());
        let person = Asking::now();
        assert!(may_see_held(&nobody, &person, true).await);
        assert!(!may_see_held(&nobody, &person, false).await);
        let agent = crate::caller::as_agent(async { Asking::now() }).await;
        assert!(!may_see_held(&nobody, &agent, true).await);
    }

    #[test]
    fn a_click_or_a_key_takes_control_and_a_look_around_does_not() {
        let act = |action: &str| {
            serde_json::from_value::<act::ActInput>(json!({"session_id": "b1", "action": action}))
                .unwrap()
        };
        for hand in ["click", "type", "press", "drag", "select"] {
            assert!(act(hand).takes(), "{hand}");
        }
        for look in ["hover", "scroll"] {
            assert!(!act(look).takes(), "{look}");
        }
    }
}
