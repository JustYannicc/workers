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
     tab; changes nothing.";

/// The functions with a describer: those that change something for good or
/// act on a site.
pub const DESCRIBED: &[&str] = &[
    super::ACT_ID,
    super::SESSIONS_STOP_ID,
    super::CLEAR_DATA_ID,
    super::CLEAR_BROWSER_DATA_ID,
    super::DOWNLOAD_REMOVE_ID,
];

/// Longest part of a page's own words that is shown.
const NAME_CHARS: usize = 60;
/// What is kept of calls somebody was asked about; older ones go first.
const MOST_ASKED: usize = 64;
const CHANGED: &str = "The page has changed since this was asked. Allowing it will do nothing.";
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
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DescribeOutput {
    /// One line. The element's name in it is the page's own text.
    pub summary: String,
}

/// The element an action would land on, in the page's own words.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Target {
    pub role: String,
    pub name: String,
    /// The browser's id of the node, so another element of the same name is
    /// not taken for it.
    #[serde(skip)]
    pub node: Option<i64>,
}

/// What a person was told about one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub url: String,
    pub target: Option<Target>,
}

/// The calls somebody was asked about and that have not run, oldest first.
#[derive(Debug, Default)]
pub struct AskedCalls(Vec<(String, Asked)>);

impl AskedCalls {
    /// The same call can be held twice at once, and each approval is checked:
    /// both questions are kept.
    fn put(&mut self, call: String, asked: Asked) {
        if self.0.len() >= MOST_ASKED {
            self.0.remove(0);
        }
        self.0.push((call, asked));
    }

    fn get(&self, call: &str) -> Option<&Asked> {
        self.0
            .iter()
            .rev()
            .find_map(|(known, asked)| (known == call).then_some(asked))
    }

    /// Whether the call still does what was said, or None when nobody was
    /// asked, as far as is known here. Which of several questions was answered
    /// is not known either, so all of them must hold; then one is used up. If
    /// one does not, none is worth anything any more.
    fn settle(&mut self, call: &str, now: Option<&Asked>) -> Option<bool> {
        let first = self.0.iter().position(|(known, _)| known == call)?;
        let hold = self
            .0
            .iter()
            .filter(|(known, _)| known == call)
            .all(|(_, asked)| Some(asked) == now);
        if hold {
            self.0.remove(first);
        } else {
            self.0.retain(|(known, _)| known != call);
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
    "frame",
];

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
            let name = plain(&target.name, NAME_CHARS);
            if *role == "frame" {
                "something inside a frame, which can't be checked,".to_string()
            } else if name.is_empty() {
                format!("a {role} without a name")
            } else {
                format!("“{name}” ({role})")
            }
        }
        None => "something the page doesn't name".to_string(),
    };
    let what = match req.action.as_str() {
        "click" => format!("Click {element}"),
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
async fn now(sessions: &Sessions, req: &ActInput) -> Option<Asked> {
    let url = address(sessions, &req.session_id).await?;
    let target = match sessions.get(&req.session_id) {
        Some(session) => super::act_target(&session, req).await,
        None => None,
    };
    let still = address(sessions, &req.session_id).await?;
    (url == still).then_some(Asked { url, target })
}

/// Say what a call would do now and keep it, or, asked `again`, say it only
/// while it still holds.
fn say(
    sessions: &Sessions,
    again: bool,
    call: String,
    current: Option<Asked>,
    line: impl Fn(&Asked) -> String,
) -> String {
    let Some(current) = current else {
        return "Nothing to act on: this tab is closed or still loading.".to_string();
    };
    let mut asked = sessions.asked.lock().unwrap_or_else(|p| p.into_inner());
    if again {
        return match asked.get(&call) {
            Some(before) if *before == current => line(&current),
            Some(_) => CHANGED.to_string(),
            None => FORGOTTEN.to_string(),
        };
    }
    let said = line(&current);
    asked.put(call, current);
    said
}

async fn describe(
    sessions: &Sessions,
    function_id: &str,
    input: DescribeInput,
) -> Result<String, String> {
    let (again, arguments) = (input.again, &input.arguments);
    Ok(match function_id {
        super::ACT_ID => {
            let req: ActInput = read(arguments)?;
            let current = now(sessions, &req).await;
            say(sessions, again, key(function_id, &req), current, |asked| {
                act_summary(&req, asked)
            })
        }
        super::SESSIONS_STOP_ID => {
            let req: StopInput = read(arguments)?;
            let current = whole_tab(sessions, &req.session_id).await;
            say(sessions, again, key(function_id, &req), current, |asked| {
                format!("Close the tab on {}", site(&asked.url))
            })
        }
        super::CLEAR_DATA_ID => {
            let req: ClearDataInput = read(arguments)?;
            let current = whole_tab(sessions, &req.session_id).await;
            say(sessions, again, key(function_id, &req), current, |asked| {
                format!("Sign out of {} and delete what it stored", site(&asked.url))
            })
        }
        super::CLEAR_BROWSER_DATA_ID => {
            "Sign out of every site in iii's browser and delete everything stored there".to_string()
        }
        _ => downloaded_file(sessions, arguments),
    })
}

/// An agent's action does what the person who approved it was told, or
/// nothing. Everybody else acts for themselves.
pub async fn act_as_asked(sessions: &Sessions, req: &ActInput) -> Result<(), String> {
    if !super::from_an_agent() {
        return Ok(());
    }
    let current = now(sessions, req).await;
    as_asked(sessions, super::ACT_ID, req, current).await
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
    as_asked(sessions, function_id, req, current).await
}

async fn as_asked(
    sessions: &Sessions,
    function_id: &str,
    req: &impl Serialize,
    current: Option<Asked>,
) -> Result<(), String> {
    let settled = sessions
        .asked
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .settle(&key(function_id, req), current.as_ref());
    match settled {
        Some(true) => Ok(()),
        Some(false) => Err(
            "nothing was done: the page is no longer the one the person was asked about. Re-read \
             it (browser::elements or browser::snapshot) and ask again."
                .to_string(),
        ),
        // Nobody had to be asked, or what they were told is lost (a restart,
        // too many questions): only the gate can tell.
        None => nobody_had_to_be_asked(&sessions.iii, function_id, req).await,
    }
}

/// Ask the approval gate whether this call goes on without a person: its
/// rules allow it, or they chose "Approve always". Without a gate nobody is
/// ever asked.
async fn nobody_had_to_be_asked(
    iii: &IIIClient,
    function_id: &str,
    req: &impl Serialize,
) -> Result<(), String> {
    let chat = iii_sdk::current_invocation()
        .and_then(|call| call.metadata)
        .and_then(|metadata| Some(metadata.get("__harness_session")?.as_str()?.to_string()))
        .unwrap_or_else(|| "browser-without-a-chat".to_string());
    let namespace = std::env::var("III_NAMESPACE")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_string());
    let answer = iii
        .call(CallRequest {
            function_id: "approval::evaluate".to_string(),
            payload: json!({
                "session_id": chat,
                "function_id": function_id,
                "namespace": namespace,
                "implicit_namespace": namespace,
                "arguments": req,
            }),
            action: None,
            timeout_ms: Some(5_000),
        })
        .await;
    match answer {
        Ok(answer) if answer.get("verdict").and_then(Value::as_str) == Some("allow") => Ok(()),
        Err(Error::Remote { code, .. }) if code == "function_not_found" => Ok(()),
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
                    let summary = describe(&sx, function_id, input)
                        .await
                        .map_err(Error::Handler)?;
                    Ok::<_, Error>(DescribeOutput { summary })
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
        assert_eq!(calls.0.len(), MOST_ASKED);
        assert!(calls.get("99").is_some() && calls.get("0").is_none());
    }

    #[test]
    fn what_cannot_be_checked_is_said() {
        let mut card = asked("blob:https://shop.example/1-2", "Pay ＂now❞ on bank");
        assert_eq!(
            act_summary(&click(), &card),
            "Click “Pay 'now' on bank” (button) on shop.example"
        );
        card.target.as_mut().unwrap().role = "frame".into();
        assert!(act_summary(&click(), &card).contains("can't be checked"));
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
