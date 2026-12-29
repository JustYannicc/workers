//! `browser::handoff` and `browser::handoff::confirm` — pause a session for
//! a step only a human can do (CAPTCHA, 2FA, payment). The handoff call
//! parks until it is answered or the timeout elapses. A headless tab is
//! seen only through a viewer, which shows the request beside the page and
//! answers with a confirm call. A tab with a window of its own also gets an
//! in-page banner, whose button reports itself through a CDP binding
//! (`Runtime.addBinding` + `Runtime.bindingCalled`), so the parked call wakes
//! on the click instead of re-reading the page.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::session::now_ms;

/// The page-global function (`Runtime.addBinding`) the continue control
/// calls with its handoff id; each call arrives as `Runtime.bindingCalled`.
pub const BINDING: &str = "__iiiHandoffDone";

/// The words on the confirm button when the caller names none.
pub const DEFAULT_CONFIRM_LABEL: &str = "Continue";

/// How long a person has when the caller names no time, and what "more time"
/// gives them, counted from then: both as long as the caller waits at all.
pub const WAIT_MS: u64 = 10 * 60 * 1000;
/// How long the harness waits for a call when it doesn't say.
const HARNESS_WAITS_MS: u64 = 300_000;
/// Where the harness says how long it waits, on the call itself.
const WAITS_STAMP: &str = "__harness_timeout_ms";
/// The handoff ends this long before its caller gives up, who hears the answer.
const ANSWERS_BEFORE_MS: u64 = 30_000;

/// How long the harness waits for the call being served, less the time the
/// answer needs. Read it in the handler's own task.
pub fn caller_waits_ms() -> u64 {
    let said = iii_sdk::current_invocation()
        .and_then(|call| call.metadata?.get(WAITS_STAMP)?.as_u64())
        .unwrap_or(HARNESS_WAITS_MS);
    said.saturating_sub(ANSWERS_BEFORE_MS)
}

/// How long a handoff waits at first, and at most: nobody is asked for a caller
/// that has gone. An agent's waits as long as its harness does (`harness_waits`).
/// Nobody knows how long anybody else waits, so theirs is what they say, or the
/// configured default, and can't be prolonged. `config`: that default, and the
/// longest a caller may ask for.
pub fn waits(asked: Option<u64>, harness_waits: Option<u64>, config: (u64, u64)) -> (u64, u64) {
    match harness_waits {
        Some(most) => (asked.unwrap_or(WAIT_MS).min(most), most),
        None => {
            let wait = asked.unwrap_or(config.0).min(config.1.max(WAIT_MS));
            (wait, wait)
        }
    }
}

/// When a handoff gives up, and how far the person can move that.
pub struct Patience {
    until: watch::Sender<Instant>,
    last: Instant,
}

impl Patience {
    pub fn new(wait_ms: u64, most_ms: u64) -> Self {
        let now = Instant::now();
        Self {
            until: watch::Sender::new(now + Duration::from_millis(wait_ms)),
            last: now + Duration::from_millis(most_ms),
        }
    }

    /// [`WAIT_MS`] from now, or as long as the caller waits. One that has
    /// longer anyway keeps that. By a clock nobody sets.
    pub fn more(&self) {
        let until = (Instant::now() + Duration::from_millis(WAIT_MS)).min(self.last);
        self.until.send_if_modified(|at| {
            let longer = until > *at;
            if longer {
                *at = until;
            }
            longer
        });
    }

    /// When it gives up, and when it does at the latest, by the clock people see.
    pub fn told(&self) -> (i64, i64) {
        let (clock, now) = (now_ms(), Instant::now());
        let ms = |at: Instant| clock + at.saturating_duration_since(now).as_millis() as i64;
        (ms(*self.until.borrow()), ms(self.last))
    }

    pub fn until(&self) -> watch::Receiver<Instant> {
        self.until.subscribe()
    }
}

/// Returns once the time in `until` is over, however often it was moved.
pub async fn over(mut until: watch::Receiver<Instant>) {
    loop {
        let at = *until.borrow_and_update();
        tokio::select! {
            _ = tokio::time::sleep_until(at) => return,
            moved = until.changed() => {
                if moved.is_err() {
                    return tokio::time::sleep_until(at).await;
                }
            }
        }
    }
}

/// The words for the confirm button: the caller's, or the default for none.
pub fn confirm_label(asked: Option<&str>) -> &str {
    match asked.map(str::trim) {
        Some(label) if !label.is_empty() => label,
        _ => DEFAULT_CONFIRM_LABEL,
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HandoffInput {
    pub session_id: String,
    /// What the human must do before the call continues. Shown beside the
    /// live view, and in the page of a tab that has its own window.
    pub instructions: String,
    /// The words on the button that confirms, e.g. `I'm signed in`. Defaults
    /// to `Continue`.
    #[serde(default)]
    pub confirm_label: Option<String>,
    /// Give up after this many ms and return `via: "timeout"`. An agent leaves
    /// it out: the human has ten minutes then, or as long as the harness waits
    /// for the call, and can ask for more. Without a harness it defaults to
    /// `default_timeout_ms`, and the call itself needs a longer limit.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HandoffOutput {
    /// True when it was answered: by a confirm call, which no agent in a chat can
    /// make, by the button in the page, or with the tab that was given back. No
    /// proof that a person did it, or what was asked. False when the time was
    /// over or the wait was cancelled.
    pub confirmed: bool,
    pub handoff_id: String,
    /// How the wait ended: `in_page`, `confirm_call`, `given_back` (whoever had
    /// control of the tab gave it back), `timeout`, or `cancelled`.
    pub via: String,
    /// The page URL when the wait ended, so the caller can verify the step
    /// actually landed (human acknowledgment is not proof). Empty while a person
    /// has control of the tab.
    pub url: String,
}

/// A handoff still waiting for its human, as `browser::sessions::list` shows
/// it: a viewer that opens after the request reads it here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct WaitingHandoff {
    /// Pass this to `browser::handoff::confirm`.
    pub handoff_id: String,
    /// What the human must do.
    pub instructions: String,
    /// The words on the button that confirms.
    pub confirm_label: String,
    /// When it was requested.
    pub timestamp: i64,
    /// When it gives up, unless the person asks for more time
    /// (`browser::handoff::extend`).
    pub until_ms: i64,
    /// The latest it can give up, however much time the person asks for: its
    /// caller waits no longer.
    pub last_ms: i64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HandoffExtendInput {
    pub handoff_id: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HandoffExtendOutput {
    /// False when nothing waits under this id any more.
    pub ok: bool,
    /// When it gives up now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HandoffConfirmInput {
    /// Answer a specific handoff by id. Omit to answer the oldest
    /// pending handoff of `session_id`.
    #[serde(default)]
    pub handoff_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HandoffConfirmOutput {
    /// True when a pending handoff matched and was resolved.
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handoff_id: Option<String>,
}

/// JS that mounts the in-page banner; its button reports the click through
/// the [`BINDING`] function. Idempotent per handoff id. `{:?}` renders the
/// id, the binding name, and the texts as valid double-quoted JS string
/// literals, so no manual escaping is needed and injection through a text is
/// not possible.
pub fn banner_script(handoff_id: &str, instructions: &str, confirm_label: &str) -> String {
    format!(
        r#"(() => {{
  const id = {handoff_id:?};
  if (document.getElementById('iii-handoff-' + id)) return;
  const bar = document.createElement('div');
  bar.id = 'iii-handoff-' + id;
  bar.setAttribute('role', 'dialog');
  bar.setAttribute('aria-label', 'Action needed');
  bar.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;'
    + 'background:#1f2937;color:#f9fafb;font:14px system-ui,sans-serif;'
    + 'padding:12px 16px;display:flex;gap:12px;align-items:center;'
    + 'box-shadow:0 2px 8px rgba(0,0,0,.3)';
  const msg = document.createElement('span');
  msg.style.flex = '1';
  msg.textContent = 'Action needed: ' + {instructions:?};
  const btn = document.createElement('button');
  btn.textContent = {confirm_label:?};
  btn.style.cssText = 'background:#10b981;color:#04231a;border:0;border-radius:6px;'
    + 'padding:8px 16px;font-weight:600;cursor:pointer';
  btn.addEventListener('click', () => {{
    const done = window[{BINDING:?}];
    if (typeof done === 'function') done(id);
    bar.remove();
  }});
  bar.appendChild(msg);
  bar.appendChild(btn);
  (document.body || document.documentElement).appendChild(bar);
}})()"#
    )
}

/// Whether a `Runtime.bindingCalled` event is the banner's click for this
/// handoff (another handoff on the same page carries another id).
pub fn is_in_page_confirm(binding: &str, payload: &str, handoff_id: &str) -> bool {
    binding == BINDING && payload == handoff_id
}

/// JS that removes the banner for a handoff id (on confirm-call or timeout).
pub fn remove_script(handoff_id: &str) -> String {
    format!(
        "(() => {{ const el = document.getElementById('iii-handoff-' + {handoff_id:?}); if (el) el.remove(); return true; }})()"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_renders_instructions_as_a_quoted_literal() {
        let js = banner_script("h1", "click \"here\" now", "I'm \"in\"");
        // {:?} escapes the embedded quotes so the JS literal stays valid.
        assert!(js.contains(r#"\"here\""#), "{js}");
        assert!(js.contains(r#"btn.textContent = "I'm \"in\"";"#), "{js}");
        assert!(js.contains("iii-handoff-"));
        // The click reports itself through the binding, with the handoff id.
        assert!(js.contains(&format!("window[{BINDING:?}]")), "{js}");
        assert!(js.contains("done(id)"), "{js}");
    }

    #[test]
    fn a_button_always_has_words() {
        assert_eq!(confirm_label(Some(" I'm signed in ")), "I'm signed in");
        assert_eq!(confirm_label(Some("  ")), DEFAULT_CONFIRM_LABEL);
        assert_eq!(confirm_label(None), DEFAULT_CONFIRM_LABEL);
    }

    #[test]
    fn a_person_is_asked_only_as_long_as_somebody_hears_the_answer() {
        let config = (30_000, 120_000);
        // A harness that waits a quarter of an hour, and one that says nothing.
        assert_eq!(waits(None, Some(870_000), config), (WAIT_MS, 870_000));
        assert_eq!(waits(None, Some(270_000), config), (270_000, 270_000));
        assert_eq!(waits(Some(u64::MAX), Some(870_000), config).0, 870_000);
        assert_eq!(waits(Some(5_000), Some(870_000), config), (5_000, 870_000));
        // A script.
        assert_eq!(waits(None, None, config), (30_000, 30_000));
        assert_eq!(waits(Some(200_000), None, config), (200_000, 200_000));
        assert_eq!(waits(Some(u64::MAX), None, config).1, WAIT_MS);
        // Outside of a call nobody said anything.
        assert_eq!(caller_waits_ms(), 270_000);
    }

    #[tokio::test(start_paused = true)]
    async fn a_person_who_asks_for_more_time_gets_what_there_is() {
        let begun = Instant::now();
        let patience = Patience::new(10_000, WAIT_MS + 5_000);
        let waits = tokio::spawn(over(patience.until()));
        tokio::time::advance(Duration::from_secs(4)).await;
        patience.more();
        let (until, last) = patience.told();
        assert_eq!(last - until, 1_000);
        tokio::time::advance(Duration::from_secs(30)).await;
        // No further than the caller waits.
        patience.more();
        waits.await.unwrap();
        let waited = begun.elapsed().as_millis() as u64;
        assert!(
            (WAIT_MS + 5_000..WAIT_MS + 5_100).contains(&waited),
            "{waited}"
        );
    }

    #[test]
    fn only_this_handoffs_click_confirms_it() {
        assert!(is_in_page_confirm(BINDING, "h7", "h7"));
        assert!(!is_in_page_confirm(BINDING, "h8", "h7"));
        assert!(!is_in_page_confirm("somethingElse", "h7", "h7"));
    }

    #[test]
    fn remove_references_the_id() {
        assert!(remove_script("h7").contains("\"h7\""));
    }
}
