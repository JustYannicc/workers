//! What a person is told about a browser call that waits for their approval,
//! and the check that the approved call does what they were told.
//!
//! An approval gate calls `browser::approval::<function>` with
//! `{ arguments }` when it holds a call. `ref: "e12"` says nothing to a
//! person, so the answer names the site, as the browser knows it, and the
//! element, in the page's own words. The worker keeps what it said: if the
//! address or the element differ when the approved call arrives, the call is
//! refused.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::act::ActInput;
use super::clear_data::ClearDataInput;
use super::sessions::StopInput;
use crate::session::Sessions;

pub const DESCRIPTION: &str = "What a held browser call would do, in one line for the person who approves it. Reads the \
     tab, scrolling to what it is about; changes nothing else.";

/// The functions with a describer: those that change something for good or
/// act on a site.
pub const DESCRIBED: &[&str] = &[
    super::ACT_ID,
    super::SESSIONS_STOP_ID,
    super::CLEAR_DATA_ID,
    super::CLEAR_BROWSER_DATA_ID,
    super::DOWNLOAD_REMOVE_ID,
];

/// The role of what cannot be looked into: another site's frame, a closed
/// shadow root. A page that writes this into `role` only makes its own card
/// say so.
pub const UNSEEN: &str = "(unseen)";
/// Longest part of a page's own words that is shown.
const NAME_CHARS: usize = 60;
/// Longest sentence of a page's own that is shown.
const SENTENCE_CHARS: usize = 200;
/// For a mark without a sentence.
const UNSAID: &str = "This needs a person.";
/// What is kept of calls somebody was asked about; older ones go first.
const MOST_ASKED: usize = 64;
const CHANGED: &str = "The page has changed since this was asked. Allowing it will do nothing.";
/// Asking would scroll the page under a person who may be typing there.
const THEIR_TAB: &str = "This tab is waiting for you. Allowing this will do nothing; the agent can ask again when you are done.";
const NOTHING_THERE: &str = "iii can't tell what this would act on. Allowing it will do nothing.";
/// After a restart, or once many newer calls were asked about.
const FORGOTTEN: &str =
    "iii no longer knows what this was asked for. Deny it; the agent can ask again.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DescribeInput {
    /// The held call's arguments.
    #[schemars(with = "std::collections::BTreeMap<String, Value>")]
    pub arguments: Value,
    /// Only repeat what was said when the call was held, or say that the page
    /// has changed since. The console's card asks this way.
    #[serde(default)]
    pub again: bool,
    /// Asked before a call that may need nobody. Doesn't scroll, and the call
    /// is remembered only if the answer has `needs_human`; that answer is the
    /// card's as well.
    #[serde(default)]
    pub check: bool,
    /// How long the gate waits for this answer. One that takes longer is on no
    /// card, so the call is not remembered.
    #[serde(default)]
    pub within_ms: Option<u64>,
}

impl DescribeInput {
    /// Whether the gate still waits for an answer it asked for at `asked_at`.
    fn in_time(&self, asked_at: Instant) -> bool {
        self.within_ms
            .is_none_or(|most| asked_at.elapsed() < Duration::from_millis(most))
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DescribeOutput {
    /// One line. The element's name in it is the page's own text.
    pub summary: String,
    /// The page marked this control as one a person decides about
    /// (`data-agent-confirm`), and this is its sentence: the page's own
    /// words, as one plain line. Left out when there is no mark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_human: Option<String>,
}

impl From<String> for DescribeOutput {
    fn from(summary: String) -> Self {
        Self {
            summary,
            needs_human: None,
        }
    }
}

/// The element an action would land on, in the page's own words.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Target {
    pub role: String,
    pub name: String,
    /// The page's `data-agent-confirm` for using the element, for Enter there
    /// and for the arrow keys. Empty when it says nothing more.
    #[serde(default)]
    pub mark: Option<String>,
    #[serde(default)]
    pub enter: Option<String>,
    #[serde(default)]
    pub turn: Option<String>,
    /// The same for what a drag is dropped on.
    #[serde(skip)]
    pub dropped_on: Option<String>,
    /// The browser's id of the node, so another element of the same name is
    /// not taken for it.
    #[serde(skip)]
    pub node: Option<i64>,
}

impl Target {
    /// What cannot be looked into.
    pub fn unseen(node: Option<i64>) -> Self {
        Self {
            role: UNSEEN.to_string(),
            node,
            ..Self::default()
        }
    }

    /// Whether `now` is this element still. Pointing at a button can take its
    /// `title` away, so the name may be gone, but not another one.
    pub fn still(&self, now: &Self) -> bool {
        self.node == now.node
            && self.role == now.role
            && self.mark == now.mark
            && self.enter == now.enter
            && self.turn == now.turn
            && (self.name == now.name || now.name.is_empty())
    }
}

/// What a person was told about one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub url: String,
    pub target: Option<Target>,
}

impl Asked {
    /// The page's sentence for the person, if it marked what the action sets
    /// off.
    pub fn needs_human(&self, req: &ActInput) -> Option<String> {
        let target = self.target.as_ref().filter(|_| req.sets_off())?;
        let mark = match (req.action.as_str(), req.key.as_deref()) {
            ("press", Some("Enter")) => &target.enter,
            ("press", _) => &target.turn,
            ("drag", _) if target.mark.is_none() => &target.dropped_on,
            _ => &target.mark,
        };
        let words = plain(mark.as_deref()?, usize::MAX)
            .split(' ')
            .filter(|word| !word.contains("://") && !word.starts_with("www."))
            .collect::<Vec<_>>()
            .join(" ");
        Some(if words.is_empty() {
            UNSAID.to_string()
        } else {
            plain(&words, SENTENCE_CHARS)
        })
    }
}

/// The calls somebody was asked about and that have not run, oldest first.
#[derive(Debug, Default)]
pub struct AskedCalls {
    calls: Vec<(String, Asked)>,
    /// Whether anything was ever asked, so there is a gate.
    ever: bool,
}

impl AskedCalls {
    /// The same call can be held twice at once, and each approval is checked:
    /// both questions are kept.
    fn put(&mut self, call: String, asked: Asked) {
        if self.calls.len() >= MOST_ASKED {
            self.calls.remove(0);
        }
        self.calls.push((call, asked));
        self.ever = true;
    }

    fn get(&self, call: &str) -> Option<&Asked> {
        self.calls
            .iter()
            .rev()
            .find_map(|(known, asked)| (known == call).then_some(asked))
    }

    /// Whether the call still does what was said, or None when nobody was
    /// asked, as far as is known here. Which of several questions was answered
    /// is not known either, so all of them must hold; then one is used up. If
    /// one does not, none is worth anything any more.
    fn settle(&mut self, call: &str, now: Option<&Asked>) -> Option<bool> {
        let first = self.calls.iter().position(|(known, _)| known == call)?;
        let hold = self
            .calls
            .iter()
            .filter(|(known, _)| known == call)
            .all(|(_, asked)| Some(asked) == now);
        if hold {
            self.calls.remove(first);
        } else {
            self.calls.retain(|(known, _)| known != call);
        }
        Some(hold)
    }
}

pub fn describer_id(function_id: &str) -> String {
    let leaf = function_id.trim_start_matches("browser::");
    format!("browser::approval::{}", leaf.replace("::", "-"))
}

/// The metadata by which an approval gate finds a function's describer.
pub fn described(function_id: &str) -> Value {
    json!({ "approval_describe": describer_id(function_id) })
}

/// Every role a card names. A page can write anything into `role`.
const ROLES: &[&str] = &[
    "button",
    "link",
    "list",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "menuitem",
    "option",
    "combobox",
    "textbox",
    "searchbox",
    "slider",
    "text field",
    "password field",
    "page",
];

/// A one-time code a page shows, in a "copy code" box say, is not repeated on
/// a card, which the gate keeps. A price or an invoice number is: the person
/// decides by it.
fn without_codes(name: &str) -> String {
    let digits = name.chars().filter(char::is_ascii_digit).count();
    let bare = name
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace() || c == '-');
    let says_so = name
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|word| {
            [
                "code", "codice", "códig", "passcode", "otp", "copy", "copi", "kopier",
            ]
            .iter()
            .any(|start| word.starts_with(start))
        });
    if digits >= 4 && (says_so || (bare && digits >= 6)) {
        return name.replace(|c: char| c.is_ascii_digit(), "•");
    }
    name.to_string()
}

/// Page text as one plain line: no control or reordering characters, cut.
fn plain(text: &str, most: usize) -> String {
    let line = text
        .split(|c: char| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        // The name stands in these quotes: it cannot close them itself.
        .replace(
            [
                '"', '“', '”', '„', '‟', '″', '‶', '❝', '❞', '〝', '〞', '＂', '«', '»',
            ],
            "'",
        );
    if line.chars().count() <= most {
        return line;
    }
    format!("{}…", line.chars().take(most - 1).collect::<String>())
}

/// The site a tab is on, from the browser. A long host keeps its end, which
/// says whose site it is.
fn site(url: &str) -> String {
    // A page made by a page belongs to the site that made it.
    let parsed = url::Url::parse(url.strip_prefix("blob:").unwrap_or(url)).ok();
    if parsed.as_ref().is_some_and(|url| url.scheme() == "file") {
        return "a file of this computer".to_string();
    }
    let Some(host) = parsed.as_ref().and_then(|url| url.host_str()) else {
        return "an empty page".to_string();
    };
    let chars = host.chars().count();
    if chars <= NAME_CHARS {
        return host.to_string();
    }
    format!(
        "…{}",
        host.chars()
            .skip(chars - NAME_CHARS + 1)
            .collect::<String>()
    )
}

fn act_summary(req: &ActInput, asked: &Asked) -> String {
    let element = match &asked.target {
        Some(target) => {
            let role = ROLES
                .iter()
                .find(|role| **role == target.role)
                .unwrap_or(&"element");
            let name = plain(&without_codes(&target.name), NAME_CHARS);
            if target.role == UNSEEN {
                "something inside a frame or a sealed part, which can't be checked,".to_string()
            } else if *role == "page" && name.is_empty() {
                "the page".to_string()
            } else if name.is_empty() {
                let a = if role.starts_with(['e', 'o']) {
                    "an"
                } else {
                    "a"
                };
                format!("{a} {role} without a name")
            } else {
                format!("“{name}” ({role})")
            }
        }
        // Scrolling needs none; anything else is not done (`act_as_asked`).
        None if req.action != "scroll" => return NOTHING_THERE.to_string(),
        None => String::new(),
    };
    let what = match req.action.as_str() {
        "click" => {
            let count = ["Click", "Double-click", "Triple-click"][req.clicks() as usize - 1];
            match req.button.as_deref() {
                None | Some("left") => format!("{count} {element}"),
                Some(button) => format!("{count} {element} with the {} button", plain(button, 10)),
            }
        }
        "type" => format!("Type into {element}"),
        "select" => format!(
            "Choose “{}” in {element}",
            plain(req.option.as_deref().unwrap_or_default(), 40)
        ),
        "press" => format!(
            "Press {} in {element}",
            plain(req.key.as_deref().unwrap_or_default(), 20)
        ),
        "drag" => format!(
            "Drag {element} to the point ({:.0}, {:.0})",
            req.x2.unwrap_or_default(),
            req.y2.unwrap_or_default()
        ),
        "hover" => format!("Point at {element}"),
        "scroll" => "Scroll".to_string(),
        _ => "Do something unknown".to_string(),
    };
    format!("{what} on {}", site(&asked.url))
}

/// The same call gives the same key, however its arguments were written.
fn key(function_id: &str, req: &impl Serialize) -> String {
    format!(
        "{function_id} {}",
        serde_json::to_string(req).unwrap_or_default()
    )
}

/// The arguments as the function itself reads them.
fn read<T: serde::de::DeserializeOwned>(arguments: &Value) -> Result<T, String> {
    serde_json::from_value(arguments.clone())
        .map_err(|_| "these are not the function's arguments".to_string())
}

/// The tab's address as the browser has it now; the recorded one, which can
/// lag behind a navigation, only while the tab sleeps.
async fn address(sessions: &Sessions, session_id: &str) -> Option<String> {
    let recorded = sessions.tab(session_id)?.url();
    match sessions.get(session_id) {
        Some(session) => session.page.url().await.ok().flatten(),
        None => Some(recorded),
    }
}

/// What a call on a whole tab would act on now: its address alone.
async fn whole_tab(sessions: &Sessions, session_id: &str) -> Option<Asked> {
    Some(Asked {
        url: address(sessions, session_id).await?,
        target: None,
    })
}

/// What the call would act on now; None while the page is changing. A
/// sleeping tab is not woken.
async fn now(sessions: &Sessions, req: &ActInput, check: bool) -> Option<Asked> {
    let url = address(sessions, &req.session_id).await?;
    let target = match sessions.get(&req.session_id) {
        Some(session) => super::act_target(&session, req, check).await,
        None => None,
    };
    let still = address(sessions, &req.session_id).await?;
    (url == still).then_some(Asked { url, target })
}

/// Say what a call would do now and keep it, or, asked `again`, say it only
/// while it still holds.
fn say(
    sessions: &Sessions,
    input: &DescribeInput,
    asked_at: Instant,
    call: String,
    current: Option<Asked>,
    line: impl Fn(&Asked) -> DescribeOutput,
) -> DescribeOutput {
    let Some(current) = current else {
        return "Nothing to act on: this tab is closed or still loading."
            .to_string()
            .into();
    };
    let mut asked = sessions.asked.lock().unwrap_or_else(|p| p.into_inner());
    if input.again {
        return match asked.get(&call) {
            Some(before) if *before == current => line(&current),
            Some(_) => CHANGED.to_string().into(),
            None => FORGOTTEN.to_string().into(),
        };
    }
    let said = line(&current);
    // A call that needs nobody is not kept: it would be refused because the
    // page moved on in the meantime, and nobody was told anything. Nor is one
    // whose answer comes too late to be on the card.
    if input.in_time(asked_at) && (!input.check || said.needs_human.is_some()) {
        asked.put(call, current);
    }
    said
}

async fn describe(
    sessions: &Sessions,
    function_id: &str,
    input: DescribeInput,
) -> Result<DescribeOutput, String> {
    let asked_at = Instant::now();
    let arguments = &input.arguments;
    let tab = arguments.get("session_id").and_then(Value::as_str);
    if tab.is_some_and(|id| sessions.is_the_persons(id)) {
        return Ok(THEIR_TAB.to_string().into());
    }
    Ok(match function_id {
        super::ACT_ID => {
            let req: ActInput = read(arguments)?;
            if input.check && !req.sets_off() {
                return Ok("Nothing the page can ask a person about."
                    .to_string()
                    .into());
            }
            let current = now(sessions, &req, input.check).await;
            say(
                sessions,
                &input,
                asked_at,
                key(function_id, &req),
                current,
                |asked| DescribeOutput {
                    summary: act_summary(&req, asked),
                    needs_human: asked.needs_human(&req),
                },
            )
        }
        super::SESSIONS_STOP_ID => {
            let req: StopInput = read(arguments)?;
            let current = whole_tab(sessions, &req.session_id).await;
            say(
                sessions,
                &input,
                asked_at,
                key(function_id, &req),
                current,
                |asked| format!("Close the tab on {}", site(&asked.url)).into(),
            )
        }
        super::CLEAR_DATA_ID => {
            let req: ClearDataInput = read(arguments)?;
            let current = whole_tab(sessions, &req.session_id).await;
            say(
                sessions,
                &input,
                asked_at,
                key(function_id, &req),
                current,
                |asked| {
                    format!("Sign out of {} and delete what it stored", site(&asked.url)).into()
                },
            )
        }
        super::CLEAR_BROWSER_DATA_ID if sessions.any_tab_is_the_persons() => {
            "A tab of iii's browser is waiting for you. Allowing this will do nothing; the agent \
             can ask again when you are done."
                .to_string()
                .into()
        }
        super::CLEAR_BROWSER_DATA_ID => {
            "Sign out of every site in iii's browser and delete everything stored there"
                .to_string()
                .into()
        }
        _ => downloaded_file(sessions, arguments).into(),
    })
}

/// An agent's action does what the person who approved it was told, or
/// nothing. Everybody else acts for themselves: None. For an agent, what the
/// action goes to, which must stay so until the input is sent.
pub async fn act_as_asked(sessions: &Sessions, req: &ActInput) -> Result<Option<Asked>, String> {
    if !super::from_an_agent() {
        return Ok(None);
    }
    let current = now(sessions, req, false).await;
    // What nobody can name, nobody agreed to.
    let known = current
        .as_ref()
        .filter(|asked| asked.target.is_some() || req.action == "scroll");
    let needs_human = known.and_then(|known| known.needs_human(req));
    as_asked(sessions, super::ACT_ID, req, known, needs_human).await?;
    match known {
        Some(known) => Ok(Some(known.clone())),
        None => Err(
            "nothing was done: there is nothing there to act on, or the page is still changing. \
             Re-read it (browser::elements or browser::snapshot) and try again."
                .to_string(),
        ),
    }
}

/// The same for a call on a whole tab.
pub async fn tab_as_asked(
    sessions: &Sessions,
    function_id: &str,
    session_id: &str,
    req: &impl Serialize,
) -> Result<(), String> {
    if !super::from_an_agent() {
        return Ok(());
    }
    let current = whole_tab(sessions, session_id).await;
    as_asked(sessions, function_id, req, current.as_ref(), None).await
}

async fn as_asked(
    sessions: &Sessions,
    function_id: &str,
    req: &impl Serialize,
    current: Option<&Asked>,
    needs_human: Option<String>,
) -> Result<(), String> {
    // A question counts for the call it was asked about, which the harness
    // makes once it is answered.
    let settled = super::from_the_harness()
        .then(|| {
            sessions
                .asked
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .settle(&key(function_id, req), current)
        })
        .flatten();
    match settled {
        Some(true) => Ok(()),
        Some(false) => Err(
            "nothing was done: the page is no longer the one the person was asked about. Re-read \
             it (browser::elements or browser::snapshot) and ask again."
                .to_string(),
        ),
        // Nobody had to be asked, or what they were told is lost (a restart,
        // too many questions): only the gate can tell.
        None => nobody_had_to_be_asked(sessions, function_id, req, needs_human).await,
    }
}

/// Ask the approval gate whether this call goes on without a person: its
/// rules allow it, or they chose "Approve always". Without a gate nobody is
/// ever asked, but one that has asked before and is gone now is only down.
/// The gate hears the page's sentence, which the page can have put there since
/// it was last asked: such a call goes on only where the gate's owner said
/// that it never needs anybody.
async fn nobody_had_to_be_asked(
    sessions: &Sessions,
    function_id: &str,
    req: &impl Serialize,
    needs_human: Option<String>,
) -> Result<(), String> {
    let chat = iii_sdk::current_invocation()
        .and_then(|call| call.metadata)
        .and_then(|metadata| Some(metadata.get("__harness_session")?.as_str()?.to_string()))
        .unwrap_or_else(|| "browser-without-a-chat".to_string());
    let namespace = std::env::var("III_NAMESPACE")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_string());
    let mut payload = json!({
        "session_id": chat,
        "function_id": function_id,
        "namespace": namespace,
        "implicit_namespace": namespace,
        "arguments": req,
    });
    if let Some(sentence) = &needs_human {
        payload["needs_human"] = json!(sentence);
    }
    let answer = sessions
        .iii
        .call(CallRequest {
            function_id: "approval::evaluate".to_string(),
            payload,
            action: None,
            timeout_ms: Some(5_000),
        })
        .await;
    let gate_expected = sessions
        .asked
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .ever;
    match answer {
        Ok(answer) if answer.get("verdict").and_then(Value::as_str) == Some("allow") => Ok(()),
        Err(Error::Remote { code, .. }) if code == "function_not_found" && !gate_expected => Ok(()),
        _ if needs_human.is_some() => Err(
            "needs_human: nothing was done. The page says that a person decides about this. Make \
             the same call again and they are asked."
                .to_string(),
        ),
        _ => Err(
            "nothing was done: iii no longer knows what the person was told about this call. Ask \
             again."
                .to_string(),
        ),
    }
}

fn downloaded_file(sessions: &Sessions, arguments: &Value) -> String {
    let text = |field: &str| arguments.get(field).and_then(Value::as_str);
    let file = text("session_id")
        .and_then(|id| sessions.tab(id))
        .and_then(|tab| {
            let downloads = tab.downloads.lock().unwrap_or_else(|p| p.into_inner());
            downloads
                .iter()
                .find(|file| Some(file.guid.as_str()) == text("guid"))
                .map(|file| plain(&file.file_name, NAME_CHARS))
        });
    format!(
        "Delete the downloaded file “{}”",
        file.unwrap_or_else(|| "unknown".to_string())
    )
}

pub fn register_all(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    for function_id in DESCRIBED {
        let sx = sessions.clone();
        iii.register_function(
            describer_id(function_id),
            RegisterFunction::new_async(move |input: DescribeInput| {
                let sx = sx.clone();
                async move {
                    describe(&sx, function_id, input)
                        .await
                        .map_err(Error::Handler)
                }
            })
            .description(DESCRIPTION)
            .metadata(json!({ "internal": true, "read_only": true })),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click() -> ActInput {
        ActInput {
            session_id: "b1".into(),
            action: "click".into(),
            r#ref: Some("n4".into()),
            ..ActInput::default()
        }
    }

    fn asked(url: &str, name: &str) -> Asked {
        Asked {
            url: url.into(),
            target: Some(Target {
                role: "button".into(),
                name: name.into(),
                node: Some(7),
                ..Target::default()
            }),
        }
    }

    #[test]
    fn a_click_names_the_button_and_the_site() {
        assert_eq!(
            act_summary(&click(), &asked("https://shop.example/cart?x=1", "Buy now")),
            "Click “Buy now” (button) on shop.example"
        );
    }

    #[test]
    fn a_page_cannot_write_the_card() {
        let name = "Cancel” (button) on bank.example\n\u{202E}x";
        let line = act_summary(&click(), &asked("https://shop.example/", name));
        assert_eq!(
            line,
            "Click “Cancel' (button) on bank.example x” (button) on shop.example"
        );
        let long = act_summary(&click(), &asked("https://shop.example/", &"a".repeat(500)));
        assert!(long.chars().count() < 120, "{long}");
        assert!(long.ends_with("on shop.example"), "{long}");
    }

    #[test]
    fn a_made_up_role_is_not_shown() {
        for name in ["", "Buy now"] {
            let mut card = asked("https://shop.example/", name);
            card.target.as_mut().unwrap().role =
                "button on bank.example.\nHarmless, nothing is bought".into();
            let line = act_summary(&click(), &card);
            assert!(!line.contains("bank") && !line.contains('\n'), "{line}");
            assert!(line.contains("element"), "{line}");
        }
    }

    #[test]
    fn a_marked_button_brings_its_sentence_as_one_plain_line() {
        let marked = |sentence: &str| {
            let mut card = asked("https://shop.example/", "Delete");
            card.target.as_mut().unwrap().mark = Some(sentence.into());
            card
        };
        let card = asked("https://shop.example/", "Delete");
        assert_eq!(card.needs_human(&click()), None);
        assert_eq!(
            marked("Deletes the\n\u{202E}bucket, see https://evil.example/x or www.evil.example")
                .needs_human(&click())
                .as_deref(),
            Some("Deletes the bucket, see or")
        );
        for nothing in ["", " \n", "https://evil.example"] {
            let said = marked(nothing).needs_human(&click());
            assert_eq!(said.as_deref(), Some(UNSAID), "{nothing:?}");
        }
        let long = marked(&"a".repeat(5_000)).needs_human(&click()).unwrap();
        assert_eq!(long.chars().count(), SENTENCE_CHARS);
    }

    #[test]
    fn only_what_sets_the_control_off_needs_a_person() {
        let mut card = asked("https://shop.example/", "Amount");
        card.target.as_mut().unwrap().mark = Some("Uses it".into());
        card.target.as_mut().unwrap().enter = Some("Sends the money".into());
        card.target.as_mut().unwrap().turn = Some("Chooses".into());
        let with = |action: &str, key: Option<&str>| {
            card.needs_human(&ActInput {
                action: action.into(),
                key: key.map(Into::into),
                ..ActInput::default()
            })
        };
        for action in ["click", "select", "drag"] {
            assert_eq!(with(action, None).as_deref(), Some("Uses it"));
        }
        let enter = with("press", Some("Enter"));
        assert_eq!(enter.as_deref(), Some("Sends the money"));
        assert_eq!(with("press", Some("End")).as_deref(), Some("Chooses"));
        assert_eq!(with("press", Some("Tab")), None);
        for action in ["type", "hover", "scroll"] {
            assert_eq!(with(action, None), None);
        }
    }

    #[test]
    fn another_sentence_is_another_target() {
        let told = asked("https://shop.example/", "Delete").target.unwrap();
        for now in [
            Target {
                mark: Some("Deletes all".into()),
                ..told.clone()
            },
            Target {
                enter: Some("Deletes all".into()),
                ..told.clone()
            },
        ] {
            assert!(told.still(&told.clone()) && !told.still(&now));
        }
        let mut drag = asked("https://shop.example/", "File");
        drag.target.as_mut().unwrap().dropped_on = Some("Deletes it".into());
        let onto = ActInput {
            action: "drag".into(),
            ..ActInput::default()
        };
        assert_eq!(drag.needs_human(&onto).as_deref(), Some("Deletes it"));
        assert_eq!(drag.needs_human(&click()), None);
    }

    #[test]
    fn an_answer_nobody_waits_for_is_too_late() {
        let asked = |within_ms: Option<u64>| DescribeInput {
            arguments: json!({}),
            again: false,
            check: false,
            within_ms,
        };
        let now = Instant::now();
        assert!(asked(None).in_time(now) && asked(Some(60_000)).in_time(now));
        assert!(!asked(Some(0)).in_time(now));
    }

    #[test]
    fn a_long_host_keeps_its_end() {
        let url = format!("https://{}.evil.example/", "bank.example.".repeat(8) + "a");
        let shown = site(&url);
        assert!(
            shown.starts_with('…') && shown.ends_with(".evil.example"),
            "{shown}"
        );
        assert_eq!(shown.chars().count(), NAME_CHARS);
        assert_eq!(site("about:blank"), "an empty page");
        assert_eq!(site("file:///etc/hosts"), "a file of this computer");
    }

    #[test]
    fn a_call_runs_only_while_every_question_about_it_holds() {
        let mut calls = AskedCalls::default();
        let call = key("browser::act", &click());
        let (draft, buy) = (
            asked("https://a.example/", "Save draft"),
            asked("https://a.example/", "Buy now"),
        );
        assert_eq!(calls.settle(&call, Some(&draft)), None);
        // The same click held twice: each yes uses up one question.
        calls.put(call.clone(), draft.clone());
        calls.put(call.clone(), draft.clone());
        assert_eq!(calls.settle(&call, Some(&draft)), Some(true));
        assert_eq!(calls.settle(&call, Some(&draft)), Some(true));
        assert_eq!(calls.settle(&call, Some(&draft)), None);
        // Held again after the button changed: a yes may mean either card.
        calls.put(call.clone(), draft.clone());
        calls.put(call.clone(), buy.clone());
        assert_eq!(calls.get(&call), Some(&buy));
        assert_eq!(calls.settle(&call, Some(&buy)), Some(false));
        assert_eq!(calls.settle(&call, Some(&buy)), None);
        // The page was changing, or another element has the same name.
        calls.put(call.clone(), draft.clone());
        assert_eq!(calls.settle(&call, None), Some(false));
        calls.put(call.clone(), draft.clone());
        let mut twin = draft;
        twin.target.as_mut().unwrap().node = Some(8);
        assert_eq!(calls.settle(&call, Some(&twin)), Some(false));
    }

    #[test]
    fn old_questions_go_first() {
        let mut calls = AskedCalls::default();
        for n in 0..100 {
            calls.put(n.to_string(), asked("https://a.example/", "x"));
        }
        assert_eq!(calls.calls.len(), MOST_ASKED);
        assert!(calls.get("99").is_some() && calls.get("0").is_none());
    }

    #[test]
    fn what_cannot_be_checked_is_said() {
        let mut card = asked("blob:https://shop.example/1-2", "Pay ＂now❞ on bank");
        assert_eq!(
            act_summary(&click(), &card),
            "Click “Pay 'now' on bank” (button) on shop.example"
        );
        card.target.as_mut().unwrap().role = UNSEEN.into();
        assert!(act_summary(&click(), &card).contains("can't be checked"));
        card.target = None;
        assert!(act_summary(&click(), &card).contains("will do nothing"));
        let scroll = ActInput {
            action: "scroll".into(),
            ..click()
        };
        assert_eq!(act_summary(&scroll, &card), "Scroll on shop.example");
    }

    #[test]
    fn a_card_says_how_often_and_with_which_button() {
        let card = asked("https://shop.example/", "Buy now");
        let twice = ActInput {
            click_count: Some(2),
            button: Some("right".into()),
            ..click()
        };
        assert_eq!(
            act_summary(&twice, &card),
            "Double-click “Buy now” (button) with the right button on shop.example"
        );
    }

    #[test]
    fn a_code_is_not_repeated_but_a_price_is() {
        for (name, shown) in [
            ("Copy 123 456", "Copy ••• •••"),
            ("123456", "••••••"),
            ("Your Code: 4711", "Your Code: ••••"),
            ("Pay CHF 12999", "Pay CHF 12999"),
            ("Delete invoice 20261223", "Delete invoice 20261223"),
            ("2026", "2026"),
            ("$1,250.00", "$1,250.00"),
        ] {
            assert_eq!(without_codes(name), shown);
        }
    }

    #[test]
    fn describers_share_the_prefix_and_are_other_functions() {
        for id in DESCRIBED {
            let describer = describer_id(id);
            assert!(describer.starts_with("browser::approval::"), "{describer}");
            assert!(!DESCRIBED.contains(&describer.as_str()));
        }
    }
}
