//! Plain-language summaries for browser calls held by an approval gate.
//!
//! This function is called by the gate with `{ arguments }`. It only reads
//! stored tab metadata and, for a referenced `browser::act` target, the
//! existing ref map and CDP accessibility tree. It never wakes a tab or
//! invokes a browser action.

use std::sync::{Arc, OnceLock};

use chromiumoxide::cdp::browser_protocol::{accessibility as cdp_ax, dom as cdp_dom};
use iii_sdk::{Error, IIIClient, RegisterFunction};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::session::{Session, Sessions};

pub const DESCRIPTION: &str = "Describe a browser call for its approval card without performing it or exposing typed secrets.";

/// Every browser function an agent can call. Internal UI functions, events,
/// and these describers are deliberately absent.
pub const AGENT_FUNCTION_IDS: &[&str] = &[
    "browser::sessions::start",
    "browser::sessions::list",
    "browser::sessions::stop",
    "browser::sessions::attach",
    "browser::tabs::list",
    "browser::navigate",
    "browser::snapshot",
    "browser::elements",
    "browser::screenshot",
    "browser::act",
    "browser::run",
    "browser::evaluate",
    "browser::execute",
    "browser::handoff",
    "browser::handoff::confirm",
    "browser::doctor",
    "browser::chromium::status",
    "browser::chromium::install",
    "browser::obscura::install",
    "browser::console::read",
    "browser::network::read",
    "browser::history",
    "browser::dom::read",
    "browser::styles::read",
    "browser::styles::write",
    "browser::recording::start",
    "browser::recording::stop",
    "browser::find-in-page",
    "browser::zoom",
    "browser::pdf",
    "browser::history::list",
    "browser::clear-data",
    "browser::clear-browser-data",
    "browser::downloads::list",
    "browser::download",
    "browser::download::remove",
    "browser::upload",
    "browser::resize",
    "browser::cookies::list",
    "browser::cookies::set",
    "browser::cookies::clear",
    "browser::fetch",
    "browser::stealthy-fetch",
    "browser::dynamic-fetch",
    "browser::screenshot-url",
    "browser::extract",
    "browser::css",
    "browser::xpath",
    "browser::regex",
    "browser::find-similar",
    "browser::find",
    "browser::find-by-text",
    "browser::find-by-regex",
    "browser::describe",
    "browser::to-markdown",
    "browser::session-open",
    "browser::session-fetch",
    "browser::session-close",
    "browser::session-list",
    "browser::crawl",
    "browser::crawl::items",
];

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DescribeInput {
    /// The exact input to the browser function whose approval is pending.
    pub arguments: Value,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DescribeOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct PageContext {
    tab_id: Option<String>,
    url: Option<String>,
    title: Option<String>,
    incognito: Option<bool>,
}

impl PageContext {
    fn host(&self) -> Option<String> {
        self.url.as_deref().and_then(safe_host)
    }

    fn tab(&self) -> &str {
        self.tab_id.as_deref().unwrap_or("unknown tab")
    }

    /// Where a card's action happens, inside its sentence. For a tab the site and the profile are
    /// the card's suffix instead (`profile_suffix`), which the length limit never cuts.
    fn location(&self) -> String {
        match (self.tab_id.as_deref(), self.host()) {
            (Some(_), _) => String::new(),
            (None, Some(host)) => format!("on {host}"),
            (None, None) => "in the browser".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
struct Target {
    role: String,
    name: String,
    sensitive: bool,
}

/// The hidden sibling function that describes this browser function.
pub fn describer_id(function_id: &str) -> Option<String> {
    if !AGENT_FUNCTION_IDS.contains(&function_id) {
        return None;
    }
    let leaf = function_id.strip_prefix("browser::")?;
    Some(format!(
        "browser::approval::describe::{}",
        leaf.replace("::", "-")
    ))
}

/// Metadata attached to one agent-facing browser function.
pub fn function_metadata(function_id: &str) -> Option<Value> {
    Some(json!({ "approval_describe": describer_id(function_id)? }))
}

pub fn register_all(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    for function_id in AGENT_FUNCTION_IDS {
        let Some(describer_id) = describer_id(function_id) else {
            continue;
        };
        let function_id = (*function_id).to_string();
        let sessions = Arc::clone(sessions);
        iii.register_function(
            describer_id,
            RegisterFunction::new_async(move |input: DescribeInput| {
                let function_id = function_id.clone();
                let sessions = Arc::clone(&sessions);
                async move {
                    let arguments = &input.arguments;
                    let page = page_context(&sessions, arguments);
                    let block_networks = sessions
                        .config
                        .load()
                        .block_networks
                        .iter()
                        .filter_map(|entry| entry.parse::<ipnet::IpNet>().ok())
                        .collect::<Vec<_>>();
                    let target = if function_id == "browser::act" {
                        match (
                            arguments.get("session_id").and_then(Value::as_str),
                            arguments.get("ref").and_then(Value::as_str),
                        ) {
                            (Some(session_id), Some(reference)) => match sessions.get(session_id) {
                                Some(session)
                                    if session.tab.host_exception.is_none()
                                        && session
                                            .check_isolation(&sessions.config.load())
                                            .is_ok() =>
                                {
                                    resolve_target(&session, reference).await
                                }
                                _ => None,
                            },
                            _ => None,
                        }
                    } else {
                        None
                    };
                    Ok::<_, Error>(DescribeOutput {
                        summary: summarize_with_block_networks(
                            &function_id,
                            arguments,
                            &page,
                            target.as_ref(),
                            &block_networks,
                        ),
                    })
                }
            })
            .description(DESCRIPTION)
            .metadata(json!({ "internal": true })),
        );
    }
}

fn page_context(sessions: &Sessions, arguments: &Value) -> PageContext {
    let Some(session_id) = arguments.get("session_id").and_then(Value::as_str) else {
        return PageContext::default();
    };
    let Some(tab) = sessions.tab(session_id) else {
        return PageContext {
            tab_id: Some(short_id(session_id)),
            ..PageContext::default()
        };
    };
    let url = tab.url();
    let title = tab.title();
    PageContext {
        tab_id: Some(short_id(session_id)),
        url: (!url.is_empty()).then_some(url),
        title: (tab.host_exception.is_none() && !title.trim().is_empty()).then_some(title),
        incognito: Some(tab.incognito),
    }
}

/// Resolve the same ref used by `browser::act`, without activating the tab or
/// changing its ref table. The AX lookup reports only role and accessible name;
/// DOM attributes are used only to decide whether typed text must be hidden.
async fn resolve_target(session: &Session, reference: &str) -> Option<Target> {
    if let Some(id) = super::elements::registry_id(reference) {
        return resolve_element_target(session, id).await;
    }
    let backend_id = session.resolve_ref(reference)?;
    let backend_node_id = cdp_dom::BackendNodeId::new(backend_id);
    let (described, accessibility) = futures::join!(
        session.page.execute(
            cdp_dom::DescribeNodeParams::builder()
                .backend_node_id(backend_node_id)
                .build(),
        ),
        session.page.execute(
            cdp_ax::GetPartialAxTreeParams::builder()
                .backend_node_id(cdp_dom::BackendNodeId::new(backend_id))
                .fetch_relatives(false)
                .build(),
        ),
    );
    let described = described.ok();
    let accessibility = accessibility.ok()?;
    let node = accessibility
        .nodes
        .iter()
        .find(|node| {
            node.backend_dom_node_id
                .as_ref()
                .is_some_and(|id| *id.inner() == backend_id)
        })
        .or_else(|| accessibility.nodes.first())?;
    let role = ax_value(&node.role)?;
    let name = ax_value(&node.name).unwrap_or_default();
    let attributes = described
        .as_ref()
        .and_then(|node| node.node.attributes.as_deref())
        .unwrap_or_default();
    Some(Target {
        sensitive: sensitive_target(&role, &name, attributes),
        role,
        name,
    })
}

/// Read an `n` ref from the same DOM-node map `browser::act` uses. The
/// expression only reads attributes and text; unlike `browser::elements`, it
/// does not allocate a ref, update the map, focus, scroll, or dispatch input.
async fn resolve_element_target(session: &Session, id: u64) -> Option<Target> {
    let expression = format!(
        r#"(() => {{
          const e = window.__iiiElements?.nodes.get({id});
          if (!e) return null;
          const name = (node, seen = new Set()) => {{
            if (!node || seen.has(node)) return '';
            seen.add(node);
            const refs = (node.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean);
            const labelled = refs.map((key) => name(document.getElementById(key), seen)).filter(Boolean).join(' ');
            return labelled || node.getAttribute('aria-label') ||
              [...(node.labels || [])].map((label) => name(label, seen)).filter(Boolean).join(' ') ||
              (['button', 'submit', 'reset'].includes(node.type) ? node.value : '') ||
              node.getAttribute('alt') ||
              (['INPUT', 'SELECT', 'TEXTAREA'].includes(node.tagName) ? '' :
                [...node.childNodes].map((child) => child.nodeType === 3 ? child.textContent :
                  child.nodeType === 1 && child.getAttribute('aria-hidden') !== 'true' ? name(child, seen) : '').join(' ').trim()) ||
              node.getAttribute('title') || node.getAttribute('placeholder') || '';
          }};
          const roles = ['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'menuitem',
            'menuitemcheckbox', 'menuitemradio', 'option', 'gridcell', 'combobox', 'textbox',
            'searchbox', 'spinbutton', 'slider'];
          const explicit = e.getAttribute('role');
          const role = roles.includes(explicit) ? explicit :
            e.tagName === 'BUTTON' || e.tagName === 'SUMMARY' ? 'button' :
            e.tagName === 'A' ? 'link' : e.tagName === 'SELECT' ? 'combobox' :
            e.tagName === 'TEXTAREA' || e.isContentEditable ? 'textbox' :
            e.tagName === 'INPUT' && ['checkbox', 'radio'].includes(e.type) ? e.type :
            e.tagName === 'INPUT' && ['button', 'submit', 'reset', 'image'].includes(e.type) ? 'button' :
            e.tagName === 'INPUT' && e.type === 'search' ? 'searchbox' :
            e.tagName === 'INPUT' && e.type === 'number' ? 'spinbutton' :
            e.tagName === 'INPUT' && ['text', 'email', 'url', 'tel', 'password'].includes(e.type) ? 'textbox' : null;
          const label = String(name(e) || role || '').replace(/\s+/g, ' ').trim().slice(0, 120);
          const hints = [role, label, e.type, e.name, e.id, e.autocomplete,
            e.getAttribute('aria-label'), e.getAttribute('placeholder')].join(' ').toLowerCase();
          const sensitive = /password|passwd|passcode|one-time-code|otp|secret|token|credential|authorization|cookie|api[_-]?key|\bpin\b/.test(hints);
          return {{ role, name: label, sensitive }};
        }})()"#
    );
    let result: Value = session
        .page
        .evaluate(expression)
        .await
        .ok()?
        .into_value()
        .ok()?;
    let role = result.get("role")?.as_str()?.to_string();
    let name = result.get("name")?.as_str()?.to_string();
    Some(Target {
        sensitive: result
            .get("sensitive")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        role,
        name,
    })
}

fn ax_value(value: &Option<cdp_ax::AxValue>) -> Option<String> {
    value.as_ref()?.value.as_ref().map(|value| match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    })
}

fn sensitive_target(role: &str, name: &str, attributes: &[String]) -> bool {
    let mut hints = format!("{role} {name}");
    for pair in attributes.chunks(2) {
        if let [key, value] = pair
            && matches!(
                key.to_ascii_lowercase().as_str(),
                "type" | "name" | "id" | "autocomplete" | "aria-label" | "placeholder"
            )
        {
            hints.push(' ');
            hints.push_str(value);
        }
    }
    contains_sensitive_hint(&hints)
}

fn contains_sensitive_hint(text: &str) -> bool {
    let folded = text.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "passcode",
        "one-time-code",
        "otp",
        "secret",
        "token",
        "credential",
        "authorization",
        "cookie",
        "api-key",
        "api_key",
        "pin",
    ]
    .iter()
    .any(|hint| folded.contains(hint))
}

#[cfg(test)]
fn summarize(
    function_id: &str,
    arguments: &Value,
    page: &PageContext,
    target: Option<&Target>,
) -> Option<String> {
    summarize_with_block_networks(function_id, arguments, page, target, &[])
}

fn summarize_with_block_networks(
    function_id: &str,
    arguments: &Value,
    page: &PageContext,
    target: Option<&Target>,
    block_networks: &[ipnet::IpNet],
) -> Option<String> {
    let tab = page.tab();
    let line = match function_id {
        "browser::sessions::start" => {
            let requested_url = string(arguments, "url");
            let url = requested_url.and_then(safe_url);
            let private = arguments.get("incognito").and_then(Value::as_bool) == Some(true);
            let mut line = match (private, url) {
                (true, Some(url)) => format!("Open a new incognito tab at {url}"),
                (false, Some(url)) => format!("Open a new tab at {url}"),
                (true, None) => "Open a new incognito blank tab".to_string(),
                (false, None) => "Open a new blank tab".to_string(),
            };
            if let Some(note) =
                requested_url.and_then(|url| address_note_with_networks(url, block_networks))
            {
                line.push_str(&format!(" ({note})"));
            }
            if let Some(proxy_host) = string(arguments, "proxy").and_then(safe_proxy_host) {
                line.push_str(&format!(" through proxy {proxy_host}"));
            }
            line
        }
        "browser::sessions::stop" => format!("Close tab {tab}"),
        "browser::sessions::list" => "List every open browser tab, yours included".to_string(),
        "browser::sessions::attach" => match string(arguments, "url_contains").and_then(safe_url) {
            Some(url) => format!("Attach to a browser tab matching {url}"),
            None => "Attach to a tab in the running browser".to_string(),
        },
        "browser::tabs::list" => {
            "List every tab in the running browser, yours included".to_string()
        }
        "browser::navigate" => {
            let url = string(arguments, "url").and_then(safe_url)?;
            let current = page
                .title
                .as_deref()
                .map(safe_text)
                .filter(|title| !title.is_empty())
                .or_else(|| page.url.as_deref().and_then(safe_url));
            let mut line = match current {
                Some(current) => format!("Go to {url} in tab {tab} (currently {current})"),
                None => format!("Go to {url} in tab {tab}"),
            };
            if let Some(note) = string(arguments, "url")
                .and_then(|url| address_note_with_networks(url, block_networks))
            {
                line.push_str(&format!(" ({note})"));
            }
            line
        }
        "browser::act" => act_summary(arguments, page, target)?,
        "browser::run" => {
            let goal = string(arguments, "goal").map(safe_text).unwrap_or_default();
            let names = arguments
                .get("inputs")
                .and_then(Value::as_object)
                .map(|inputs| {
                    let mut names: Vec<&str> = inputs.keys().map(String::as_str).collect();
                    names.sort_unstable();
                    names.join(", ")
                })
                .filter(|names| !names.is_empty());
            match names {
                Some(names) if !goal.is_empty() => {
                    format!("Run in tab {tab}: {goal} (inputs: {names})")
                }
                Some(names) => format!("Run in tab {tab} (inputs: {names})"),
                None if !goal.is_empty() => format!("Run in tab {tab}: {goal}"),
                None => format!("Run in tab {tab}"),
            }
        }
        "browser::evaluate" | "browser::execute" => {
            let script = if function_id == "browser::evaluate" {
                string(arguments, "expression")
            } else {
                string(arguments, "script")
            };
            let script = script.map(safe_script_prefix).unwrap_or_default();
            if script.is_empty() {
                format!("Run a script in tab {tab} {}", page.location())
            } else {
                format!("Run a script in tab {tab} {}: {script}", page.location())
            }
        }
        "browser::upload" => format!("Upload files in tab {tab} {}", page.location()),
        "browser::download" => format!("Read a downloaded file from tab {tab} {}", page.location()),
        "browser::download::remove" => format!("Delete a downloaded file from tab {tab}"),
        "browser::styles::write" => {
            let property = string(arguments, "property")
                .map(safe_text)
                .filter(|property| !property.is_empty())
                .unwrap_or_else(|| "a style".to_string());
            format!(
                "Change {property} on an element in tab {tab} {}",
                page.location()
            )
        }
        "browser::clear-data" => format!(
            "Clear this site's browser data for tab {tab} {}",
            page.location()
        ),
        "browser::clear-browser-data" => "Clear all browser data and close every tab".to_string(),
        "browser::fetch" => fetch_summary("Fetch", arguments)?,
        "browser::dynamic-fetch" => fetch_summary("Fetch a rendered page from", arguments)?,
        "browser::stealthy-fetch" => fetch_summary("Fetch a page discreetly from", arguments)?,
        "browser::session-fetch" => {
            let url = first_url(arguments)?;
            format!(
                "Fetch {url} in scraping session {}",
                short_arg(arguments, "session_id")
            )
        }
        "browser::screenshot-url" => {
            let url = first_url(arguments)?;
            format!("Capture a screenshot of {url}")
        }
        "browser::crawl" => {
            let start = arguments
                .get("start_urls")
                .and_then(Value::as_array)
                .and_then(|urls| urls.first())
                .and_then(Value::as_str)
                .and_then(safe_url)?;
            let more = arguments
                .get("start_urls")
                .and_then(Value::as_array)
                .map(|urls| urls.len().saturating_sub(1))
                .unwrap_or_default();
            if more == 0 {
                format!("Crawl pages starting at {start}")
            } else {
                format!("Crawl pages starting at {start} and {} more URLs", more)
            }
        }
        "browser::session-open" => match first_url(arguments) {
            Some(url) => format!("Open a scraping session for {url}"),
            None => "Open a scraping session".to_string(),
        },
        "browser::session-close" => format!(
            "Close scraping session {}",
            short_arg(arguments, "session_id")
        ),
        "browser::session-list" => "List scraping sessions".to_string(),
        "browser::crawl::items" => format!(
            "Read retained items from crawl {}",
            short_arg(arguments, "crawl_id")
        ),
        "browser::extract"
        | "browser::css"
        | "browser::xpath"
        | "browser::regex"
        | "browser::find-similar"
        | "browser::find"
        | "browser::find-by-text"
        | "browser::find-by-regex"
        | "browser::describe"
        | "browser::to-markdown" => "Read or extract from the supplied HTML".to_string(),
        "browser::snapshot" | "browser::elements" | "browser::screenshot" => {
            format!("Read the page in tab {tab} {}", page.location())
        }
        "browser::console::read" => {
            format!("Read console entries for tab {tab} {}", page.location())
        }
        "browser::network::read" => {
            format!("Read network requests for tab {tab} {}", page.location())
        }
        "browser::dom::read" => format!("Read the page DOM in tab {tab} {}", page.location()),
        "browser::styles::read" => {
            format!("Read styles from the page in tab {tab} {}", page.location())
        }
        "browser::cookies::list" => {
            format!("Read cookies for tab {tab} {}", page.location())
        }
        "browser::downloads::list" => {
            format!("List downloads for tab {tab} {}", page.location())
        }
        "browser::history::list" => {
            format!("List browsing history for tab {tab} {}", page.location())
        }
        "browser::doctor" => "Read browser environment status".to_string(),
        "browser::chromium::status" => "Read Chromium installation status".to_string(),
        "browser::chromium::install" => "Download and install Chromium".to_string(),
        "browser::obscura::install" => "Download and install Obscura".to_string(),
        "browser::handoff" => format!("Pause tab {tab} for a human step"),
        "browser::handoff::confirm" => format!("Confirm a human handoff for tab {tab}"),
        "browser::history" => match string(arguments, "action") {
            Some("back") => format!("Go back in tab {tab} {}", page.location()),
            Some("forward") => format!("Go forward in tab {tab} {}", page.location()),
            Some("reload") => format!("Reload tab {tab} {}", page.location()),
            _ => return None,
        },
        "browser::cookies::set" => format!("Set cookies for tab {tab} {}", page.location()),
        "browser::cookies::clear" => format!("Delete cookies for tab {tab} {}", page.location()),
        "browser::find-in-page" => format!("Find text in tab {tab} {}", page.location()),
        "browser::zoom" => match arguments.get("level").and_then(Value::as_f64) {
            Some(level) => format!("Set zoom to {}% in tab {tab}", level.round() as i32),
            None => format!("Change zoom in tab {tab}"),
        },
        "browser::pdf" => format!("Save tab {tab} {} as a PDF", page.location()),
        "browser::resize" => match (
            arguments.get("width").and_then(Value::as_u64),
            arguments.get("height").and_then(Value::as_u64),
        ) {
            (Some(width), Some(height)) => {
                format!("Resize tab {tab} to {width} by {height} pixels")
            }
            _ => format!("Resize tab {tab}"),
        },
        "browser::recording::start" => format!("Start recording the viewport of tab {tab}"),
        "browser::recording::stop" => format!("Stop recording the viewport of tab {tab}"),
        _ => return None,
    };
    Some(finish(line, &profile_suffix(function_id, arguments, page)))
}

/// The end of every card about a tab, from the tab's own metadata: the site it is on and whose
/// browser it acts in (a private tab, or his signed-in one), so an approval is given knowing it
/// acts as him. A new regular tab opens in his signed-in profile and says so. Empty for a call
/// that names no tab.
fn profile_suffix(function_id: &str, arguments: &Value, page: &PageContext) -> String {
    if function_id == "browser::sessions::start" {
        let private = arguments.get("incognito").and_then(Value::as_bool) == Some(true);
        return if private {
            String::new()
        } else {
            ", in your signed-in browser".to_string()
        };
    }
    if page.tab_id.is_none() || NOT_ON_A_TAB.contains(&function_id) {
        return String::new();
    }
    let place = page
        .host()
        .map(|host| format!(" on {}", shown_host(&host)))
        .unwrap_or_default();
    match page.incognito {
        Some(true) => format!("{place}, in a private tab"),
        Some(false) => format!("{place}, in your signed-in browser"),
        None => place,
    }
}

fn act_summary(arguments: &Value, page: &PageContext, target: Option<&Target>) -> Option<String> {
    let action = string(arguments, "action")?.to_ascii_lowercase();
    let tab = page.tab();
    let location = page.location();
    let target_name = target
        .filter(|target| !target.name.trim().is_empty())
        .map(|target| format!("the {} {}", role_label(&target.role), target_label(target)))
        .or_else(|| {
            target
                .map(|target| role_label(&target.role))
                .filter(|role| !role.is_empty())
                .map(|role| format!("the {role}"))
        });
    // Only echo typed text when the target was resolved and the field was
    // positively identified as non-sensitive. Unknown refs fail closed.
    let sensitive = target.is_none_or(|target| target.sensitive);
    let summary = match action.as_str() {
        "click" => match target_name {
            Some(name) => format!("Click {name} {location}"),
            None => format!("Click an element in tab {tab} {location}"),
        },
        "type" => {
            let value = string(arguments, "text");
            let value = if sensitive {
                None
            } else {
                value.and_then(echoable_text)
            };
            let target = target_name
                .map(|name| format!("into {name}"))
                .unwrap_or_else(|| format!("in tab {tab}"));
            match value {
                Some(value) => format!("Type '{}' {target} {location}", quote(&value)),
                None => format!("Type a value {target} {location}"),
            }
        }
        "select" => {
            let value = string(arguments, "option");
            let value = if sensitive {
                None
            } else {
                value.and_then(echoable_text)
            };
            let target = target_name.unwrap_or_else(|| format!("a control in tab {tab}"));
            match value {
                Some(value) => format!("Select '{}' in {target} {location}", quote(&value)),
                None => format!("Select a value in {target} {location}"),
            }
        }
        "hover" => match target_name {
            Some(name) => format!("Move over {name} {location}"),
            None => format!("Move over an element in tab {tab} {location}"),
        },
        "press" => format!(
            "Press {} in tab {tab} {location}",
            string(arguments, "key")?
        ),
        "scroll" => format!("Scroll the page in tab {tab} {location}"),
        "drag" => format!("Drag in tab {tab} {location}"),
        _ => return None,
    };
    Some(summary)
}

fn role_label(role: &str) -> String {
    match role.to_ascii_lowercase().as_str() {
        "textbox" => "text box".to_string(),
        "searchbox" => "search box".to_string(),
        "combobox" => "drop-down".to_string(),
        "rootwebarea" | "webarea" => "page".to_string(),
        "generic" | "none" => "element".to_string(),
        other => other.replace('_', " "),
    }
}

fn target_label(target: &Target) -> String {
    format!("'{}'", quote(&safe_text(&target.name)))
}

fn fetch_summary(verb: &str, arguments: &Value) -> Option<String> {
    let url = first_url(arguments)?;
    Some(format!("{verb} {url}"))
}

fn first_url(arguments: &Value) -> Option<String> {
    string(arguments, "url")
        .or_else(|| {
            arguments
                .get("urls")
                .and_then(Value::as_array)
                .and_then(|urls| urls.first())
                .and_then(Value::as_str)
        })
        .and_then(safe_url)
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn short_arg(arguments: &Value, key: &str) -> String {
    string(arguments, key)
        .map(short_id)
        .unwrap_or_else(|| "unknown".to_string())
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

fn safe_url(raw: &str) -> Option<String> {
    let mut url = url::Url::parse(raw).ok()?;
    let _ = url.set_username("");
    let _ = url.set_password(None);
    if let Some(query) = url.query().map(str::to_string) {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(key, value)| {
                let value = if sensitive_parameter(&key) {
                    "[redacted]".to_string()
                } else {
                    value.into_owned()
                };
                (key.into_owned(), value)
            })
            .collect();
        if !pairs.is_empty() {
            url.query_pairs_mut().clear().extend_pairs(pairs);
        } else if !query.is_empty() {
            url.set_query(None);
        }
    }
    // Fragments often carry OAuth tokens or one-time credentials.
    url.set_fragment(None);
    Some(scrub_sensitive_assignments(url.as_ref()))
}

fn safe_host(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    let (host, ipv6) = match url.host()? {
        url::Host::Domain(host) => (host.to_string(), false),
        url::Host::Ipv4(host) => (host.to_string(), false),
        url::Host::Ipv6(host) => (host.to_string(), true),
    };
    let host = if ipv6 { format!("[{host}]") } else { host };
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

fn safe_proxy_host(raw: &str) -> Option<String> {
    safe_host(raw)
}

/// Local boundary for the browser's address classification.
#[cfg(test)]
fn address_note(raw_url: &str) -> Option<&'static str> {
    address_note_with_networks(raw_url, &[])
}

fn address_note_with_networks(
    raw_url: &str,
    block_networks: &[ipnet::IpNet],
) -> Option<&'static str> {
    let url = url::Url::parse(raw_url).ok()?;
    if matches!(url.host(), Some(url::Host::Domain(_))) {
        return Some("checked when connecting");
    }
    match crate::network_filter::address_class_with_networks(raw_url, block_networks) {
        crate::network_filter::AddressClass::Host => Some("this machine"),
        crate::network_filter::AddressClass::Private => Some("a protected network address"),
        crate::network_filter::AddressClass::Unavailable => {
            Some("the destination's network could not be checked")
        }
        crate::network_filter::AddressClass::Public => None,
    }
}

fn sensitive_parameter(key: &str) -> bool {
    contains_sensitive_hint(key)
        || matches!(
            key.to_ascii_lowercase().as_str(),
            "auth" | "code" | "key" | "sid" | "sessionid"
        )
}

fn safe_script_prefix(script: &str) -> String {
    let redacted = scrub_sensitive_assignments(script);
    let redacted = redact_query_values(&redacted);
    safe_text(&redacted).chars().take(80).collect()
}

fn echoable_text(text: &str) -> Option<String> {
    if text.to_ascii_lowercase().contains("secret://") {
        return None;
    }
    let clean = safe_text(text);
    let lower = clean.to_ascii_lowercase();
    if clean.is_empty()
        || clean.chars().count() > 64
        || lower.contains("password=")
        || lower.contains("token=")
        || lower.contains("cookie=")
    {
        None
    } else {
        Some(clean)
    }
}

fn quote(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "\\'")
}

fn safe_text(text: &str) -> String {
    scrub_sensitive_assignments(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn scrub_sensitive_assignments(text: &str) -> String {
    static SENSITIVE_ASSIGNMENT: OnceLock<Regex> = OnceLock::new();
    let pattern = SENSITIVE_ASSIGNMENT.get_or_init(|| {
        Regex::new(
            r#"(?i)(\b[\w-]*(?:password|passwd|pwd|passcode|secret|token|authorization|cookie|credential|api[_-]?key)[\w-]*\b)(\s*[:=]\s*)("[^"\r\n]*"|'[^'\r\n]*'|[^\s,;&]+)"#,
        )
        .expect("valid sensitive assignment pattern")
    });
    let redacted = pattern.replace_all(text, "$1$2[redacted]");
    redact_query_values(&redacted)
}

fn redact_query_values(text: &str) -> String {
    static QUERY_SECRET: OnceLock<Regex> = OnceLock::new();
    let pattern = QUERY_SECRET.get_or_init(|| {
        Regex::new(
            r#"(?i)([?&](?:password|passwd|pwd|secret|token|authorization|cookie|credential|api[_-]?key|auth|code|key|sid|sessionid)=)[^&#\s"']+"#,
        )
        .expect("valid query secret pattern")
    });
    pattern.replace_all(text, "$1[redacted]").into_owned()
}

/// The agent functions that do not act in a tab: they list, install, or fetch on their own.
const NOT_ON_A_TAB: &[&str] = &[
    "browser::clear-browser-data",
    "browser::sessions::list",
    "browser::sessions::attach",
    "browser::tabs::list",
    "browser::doctor",
    "browser::chromium::status",
    "browser::chromium::install",
    "browser::obscura::install",
    "browser::fetch",
    "browser::stealthy-fetch",
    "browser::dynamic-fetch",
    "browser::screenshot-url",
    "browser::extract",
    "browser::css",
    "browser::xpath",
    "browser::regex",
    "browser::find-similar",
    "browser::find",
    "browser::find-by-text",
    "browser::find-by-regex",
    "browser::describe",
    "browser::to-markdown",
    "browser::session-open",
    "browser::session-fetch",
    "browser::session-close",
    "browser::session-list",
    "browser::crawl",
    "browser::crawl::items",
];

/// The longest card line.
const MAX_SUMMARY: usize = 190;

/// The longest host a card's suffix shows, so the action always keeps most of the line.
const MAX_SHOWN_HOST: usize = 60;

/// The room a card's action always keeps, whatever its suffix.
const MIN_ACTION: usize = MAX_SUMMARY - 100;

/// A host as a card's suffix shows it: whole when short, otherwise its end (the registrable domain
/// and the port, which say where it is) after a visible "…".
fn shown_host(host: &str) -> String {
    let count = host.chars().count();
    if count <= MAX_SHOWN_HOST {
        return host.to_string();
    }
    let end: String = host.chars().skip(count - (MAX_SHOWN_HOST - 1)).collect();
    format!("…{end}")
}

/// One clean line within `MAX_SUMMARY`: the sentence is cut, never the suffix naming the site and
/// the profile.
fn finish(summary: String, suffix: &str) -> String {
    // The suffix is built from fixed words and a host `safe_host` already cleaned.
    let body = safe_text(&summary)
        .replace(" :", ":")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // The suffix is bounded (MAX_SHOWN_HOST), and the action keeps at least MIN_ACTION; the
    // suffix is cut only if both would not fit, which a bounded host never reaches.
    let suffix: String = suffix.chars().take(MAX_SUMMARY - MIN_ACTION).collect();
    let suffix = suffix.as_str();
    let room = MAX_SUMMARY.saturating_sub(suffix.chars().count());
    let body: String = body.chars().take(room).collect();
    format!("{}{suffix}", body.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page() -> PageContext {
        PageContext {
            tab_id: Some("12345678".to_string()),
            url: Some("https://www.example.com/cart".to_string()),
            title: Some("Shopping cart".to_string()),
            incognito: None,
        }
    }

    fn target(role: &str, name: &str, sensitive: bool) -> Target {
        Target {
            role: role.to_string(),
            name: name.to_string(),
            sensitive,
        }
    }

    fn summary(function_id: &str, arguments: Value, target: Option<&Target>) -> String {
        summarize(function_id, &arguments, &page(), target).expect("summary")
    }

    #[test]
    fn describes_start_and_redacts_proxy_credentials() {
        assert_eq!(
            summarize(
                "browser::sessions::start",
                &json!({
                    "url": "https://person:url-password@example.com/login?token=do-not-show",
                    "incognito": true,
                    "proxy": "http://user:proxy-password@proxy.example:8080"
                }),
                &PageContext::default(),
                None,
            )
            .unwrap(),
            "Open a new incognito tab at https://example.com/login?token=[redacted] (checked when connecting) through proxy proxy.example:8080"
        );
        assert_eq!(
            summarize(
                "browser::sessions::start",
                &json!({}),
                &PageContext::default(),
                None,
            )
            .unwrap(),
            "Open a new blank tab, in your signed-in browser"
        );
    }

    #[test]
    fn marks_private_destinations_for_start_and_navigation() {
        assert_eq!(
            safe_host("http://[fd12::1]:8080"),
            Some("[fd12::1]:8080".into())
        );
        for url in [
            "http://10.0.0.1/",
            "http://172.31.255.254/",
            "http://192.168.1.1/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://[fc00::1]/",
            "http://[fd12::1]/",
        ] {
            assert_eq!(
                address_note(url),
                Some("a protected network address"),
                "{url}"
            );
            let start = summarize(
                "browser::sessions::start",
                &json!({ "url": url }),
                &PageContext::default(),
                None,
            )
            .unwrap();
            assert!(start.contains(" (a protected network address)"), "{start}");
            let navigation = summarize(
                "browser::navigate",
                &json!({ "session_id": "12345678", "url": url }),
                &page(),
                None,
            )
            .unwrap();
            assert!(
                navigation.contains(" (a protected network address)"),
                "{navigation}"
            );
        }
        for url in [
            "http://203.0.113.4/",
            "http://100.63.255.254/",
            "http://100.128.0.1/",
        ] {
            assert_eq!(address_note(url), None, "{url}");
        }
        assert_eq!(
            address_note("http://printer.local.example/"),
            Some("checked when connecting")
        );
    }

    #[test]
    fn approval_cards_mark_loopback_and_link_local_destinations() {
        for (url, note) in [
            ("http://127.0.0.1:43123/", "this machine"),
            ("http://[::1]:43123/", "this machine"),
            ("http://169.254.169.254/", "a protected network address"),
            ("http://[fe80::1]/", "a protected network address"),
        ] {
            assert_eq!(address_note(url), Some(note), "{url}");
            let summary = summarize(
                "browser::sessions::start",
                &json!({ "url": url }),
                &PageContext::default(),
                None,
            )
            .unwrap();
            assert!(summary.contains(&format!(" ({note})")), "{summary}");
        }
        assert_eq!(address_note("http://203.0.113.4/"), None);
    }

    #[test]
    fn approval_cards_leave_hostname_address_checks_to_connection_time() {
        for url in [
            "http://localhost:43123/",
            "http://console.localhost/",
            "http://example.com/",
        ] {
            assert_eq!(address_note(url), Some("checked when connecting"), "{url}");
            let summary = summarize(
                "browser::sessions::start",
                &json!({ "url": url }),
                &PageContext::default(),
                None,
            )
            .unwrap();
            assert!(summary.contains(" (checked when connecting)"), "{summary}");
            assert!(!summary.contains("Public"), "{summary}");
            let navigation = summarize(
                "browser::navigate",
                &json!({ "session_id": "12345678", "url": url }),
                &page(),
                None,
            )
            .unwrap();
            assert!(
                navigation.contains(" (checked when connecting)"),
                "{navigation}"
            );
        }
    }

    #[test]
    fn navigate_uses_the_known_title_and_works_for_an_unknown_session() {
        assert_eq!(
            summarize(
                "browser::navigate",
                &json!({ "session_id": "12345678-abcd", "url": "https://example.org/orders" }),
                &page(),
                None,
            )
            .unwrap(),
            "Go to https://example.org/orders in tab 12345678 (currently Shopping cart) (checked when connecting) on www.example.com"
        );
        let unknown = PageContext {
            tab_id: Some("missing-".to_string()),
            ..PageContext::default()
        };
        let line = summarize(
            "browser::navigate",
            &json!({ "session_id": "missing-session", "url": "https://example.org/" }),
            &unknown,
            None,
        )
        .unwrap();
        assert_eq!(
            line,
            "Go to https://example.org/ in tab missing- (checked when connecting)"
        );
        assert!(!line.contains("currently"));

        let no_title = PageContext {
            title: None,
            ..page()
        };
        assert_eq!(
            summarize(
                "browser::navigate",
                &json!({ "session_id": "12345678", "url": "https://example.org/orders" }),
                &no_title,
                None,
            )
            .unwrap(),
            "Go to https://example.org/orders in tab 12345678 (currently https://www.example.com/cart) (checked when connecting) on www.example.com"
        );
    }

    #[test]
    fn describes_click_and_type_by_accessible_role_and_name() {
        assert_eq!(
            summary(
                "browser::act",
                json!({ "action": "click", "session_id": "12345678", "ref": "e3" }),
                Some(&target("button", "Place order", false)),
            ),
            "Click the button 'Place order' on www.example.com"
        );
        assert_eq!(
            summary(
                "browser::act",
                json!({ "action": "type", "session_id": "12345678", "ref": "n4", "text": "hello" }),
                Some(&target("textbox", "Search", false)),
            ),
            "Type 'hello' into the text box 'Search' on www.example.com"
        );
    }

    #[test]
    fn page_approval_names_the_profile_kind() {
        let signed_in = PageContext {
            incognito: Some(false),
            ..page()
        };
        assert_eq!(
            summarize(
                "browser::snapshot",
                &json!({ "session_id": "12345678" }),
                &signed_in,
                None,
            )
            .unwrap(),
            "Read the page in tab 12345678 on www.example.com, in your signed-in browser"
        );
        assert_eq!(
            summarize(
                "browser::act",
                &json!({ "action": "click", "session_id": "12345678", "ref": "e3" }),
                &signed_in,
                Some(&target("button", "Send", false)),
            )
            .unwrap(),
            "Click the button 'Send' on www.example.com, in your signed-in browser"
        );

        let private = PageContext {
            incognito: Some(true),
            ..page()
        };
        let line = summarize(
            "browser::snapshot",
            &json!({ "session_id": "12345678" }),
            &private,
            None,
        )
        .unwrap();
        assert!(
            line.ends_with("on www.example.com, in a private tab"),
            "{line}"
        );
    }

    /// Arguments that let every tab card render: each function reads only the keys it needs.
    fn tab_arguments() -> Value {
        json!({
            "session_id": "12345678",
            "url": "https://shop.example.org/cart",
            "action": "click",
            "ref": "e3",
            "goal": "check the cart",
            "key": "Enter",
            "direction": "back",
            "level": 1.5,
            "width": 800,
            "height": 600,
            "expression": "document.title",
            "script": "return 1",
            "query": "total",
            "path": "/tmp/report.pdf",
            "files": ["/tmp/a.txt"],
            "download_id": "d1",
            "selector": "#total",
            "text": "Send"
        })
    }

    #[test]
    fn every_tab_card_names_the_site_and_the_profile() {
        for (profile, incognito, ending) in [
            (
                "signed-in",
                false,
                " on www.example.com, in your signed-in browser",
            ),
            ("private", true, " on www.example.com, in a private tab"),
        ] {
            let page = PageContext {
                incognito: Some(incognito),
                ..page()
            };
            let mut rendered = 0;
            for function_id in AGENT_FUNCTION_IDS {
                if *function_id == "browser::sessions::start" {
                    continue;
                }
                let Some(line) = summarize(function_id, &tab_arguments(), &page, None) else {
                    continue;
                };
                if NOT_ON_A_TAB.contains(function_id) {
                    assert!(
                        !line.contains(ending),
                        "{function_id} acts on no tab: {line}"
                    );
                    continue;
                }
                assert!(line.ends_with(ending), "{profile} {function_id}: {line}");
                assert!(line.chars().count() <= MAX_SUMMARY, "{function_id}: {line}");
                rendered += 1;
            }
            assert!(
                rendered >= 25,
                "{profile}: only {rendered} tab cards rendered"
            );
        }
        let opened = summarize(
            "browser::sessions::start",
            &json!({ "url": "https://www.example.com/" }),
            &PageContext::default(),
            None,
        )
        .unwrap();
        assert!(opened.ends_with(", in your signed-in browser"), "{opened}");
        let private_open = summarize(
            "browser::sessions::start",
            &json!({ "url": "https://www.example.com/", "incognito": true }),
            &PageContext::default(),
            None,
        )
        .unwrap();
        assert!(!private_open.contains("signed-in"), "{private_open}");
    }

    #[test]
    fn a_long_host_is_shortened_and_the_action_still_shows() {
        let label = "a".repeat(60);
        let host = format!("{label}.{label}.{label}.{label}.shop.example.com");
        for (incognito, profile) in [
            (false, ", in your signed-in browser"),
            (true, ", in a private tab"),
        ] {
            let page = PageContext {
                incognito: Some(incognito),
                url: Some(format!("https://{host}:8443/cart")),
                title: Some("Cart".to_string()),
                ..page()
            };
            for (function_id, arguments, verb) in [
                (
                    "browser::navigate",
                    json!({ "session_id": "12345678", "url": "https://shop.example.org/orders" }),
                    "Go to https://shop.example.org/orders",
                ),
                (
                    "browser::snapshot",
                    json!({ "session_id": "12345678" }),
                    "Read the page",
                ),
            ] {
                let line = summarize(function_id, &arguments, &page, None).unwrap();
                assert!(line.starts_with(verb), "{function_id}: {line}");
                assert!(line.ends_with(profile), "{function_id}: {line}");
                assert!(line.contains("…"), "{function_id}: {line}");
                assert!(line.contains("example.com:8443"), "{function_id}: {line}");
                assert!(
                    line.chars().count() <= MAX_SUMMARY,
                    "{function_id}: {} {line}",
                    line.chars().count()
                );
            }
        }
    }

    #[test]
    fn a_long_card_is_cut_before_its_site_and_profile_never_after() {
        let long = "x".repeat(400);
        for (incognito, ending) in [
            (false, " on www.example.com, in your signed-in browser"),
            (true, " on www.example.com, in a private tab"),
        ] {
            let page = PageContext {
                incognito: Some(incognito),
                title: Some(format!("A very long page title {long}")),
                ..page()
            };
            for (function_id, arguments, target) in [
                (
                    "browser::navigate",
                    json!({ "session_id": "12345678", "url": format!("https://shop.example.org/{long}") }),
                    None,
                ),
                (
                    "browser::run",
                    json!({ "session_id": "12345678", "goal": format!("check {long}") }),
                    None,
                ),
                (
                    "browser::act",
                    json!({ "session_id": "12345678", "action": "click", "ref": "e3" }),
                    Some(target("button", &format!("Send {long}"), false)),
                ),
            ] {
                let line = summarize(function_id, &arguments, &page, target.as_ref()).unwrap();
                assert!(line.ends_with(ending), "{function_id}: {line}");
                assert!(
                    line.chars().count() <= MAX_SUMMARY,
                    "{function_id}: {}",
                    line.chars().count()
                );
            }
        }
    }

    #[test]
    fn sensitive_typed_values_never_appear() {
        let line = summary(
            "browser::act",
            json!({
                "action": "type",
                "session_id": "12345678",
                "ref": "n4",
                "text": "correct horse battery staple"
            }),
            Some(&target("textbox", "Password", true)),
        );
        assert_eq!(
            line,
            "Type a value into the text box 'Password' on www.example.com"
        );
        assert!(!line.contains("correct horse battery staple"));

        let referenced = summary(
            "browser::act",
            json!({
                "action": "type",
                "session_id": "12345678",
                "ref": "n4",
                "text": "secret://LOGIN_PASSWORD"
            }),
            Some(&target("textbox", "Search", false)),
        );
        assert_eq!(
            referenced,
            "Type a value into the text box 'Search' on www.example.com"
        );
        assert!(!referenced.contains("LOGIN_PASSWORD"));
    }

    #[test]
    fn run_names_inputs_without_values() {
        let line = summary(
            "browser::run",
            json!({
                "session_id": "12345678",
                "goal": "Sign in and show the dashboard",
                "inputs": { "username": "person@example.com", "password": "do-not-show" }
            }),
            None,
        );
        assert_eq!(
            line,
            "Run in tab 12345678: Sign in and show the dashboard (inputs: password, username) on www.example.com"
        );
        assert!(!line.contains("person@example.com"));
        assert!(!line.contains("do-not-show"));
    }

    #[test]
    fn scripts_show_a_short_prefix_and_redact_known_credentials() {
        assert_eq!(
            summary(
                "browser::evaluate",
                json!({ "session_id": "12345678", "expression": "document.title.slice(0, 80)" }),
                None,
            ),
            "Run a script in tab 12345678: document.title.slice(0, 80) on www.example.com"
        );
        let line = summary(
            "browser::execute",
            json!({
                "session_id": "12345678",
                "script": "document.cookie = 'session=private-cookie'; return document.title"
            }),
            None,
        );
        assert!(!line.contains("private-cookie"));
        assert!(line.contains("[redacted]"));
    }

    #[test]
    fn covers_fetch_clear_read_and_unknown_calls() {
        assert_eq!(
            summary(
                "browser::dynamic-fetch",
                json!({ "url": "https://example.com/search?password=private" }),
                None,
            ),
            "Fetch a rendered page from https://example.com/search?password=[redacted]"
        );
        assert_eq!(
            summarize(
                "browser::clear-data",
                &json!({ "session_id": "12345678" }),
                &page(),
                None,
            )
            .unwrap(),
            "Clear this site's browser data for tab 12345678 on www.example.com"
        );
        assert_eq!(
            summarize(
                "browser::cookies::list",
                &json!({ "session_id": "12345678" }),
                &page(),
                None,
            )
            .unwrap(),
            "Read cookies for tab 12345678 on www.example.com"
        );
        assert_eq!(
            summarize("browser::not-a-function", &json!({}), &page(), None),
            None
        );
    }

    #[test]
    fn every_summary_is_one_line_and_clipped() {
        let long = summary(
            "browser::run",
            json!({ "session_id": "12345678", "goal": "x".repeat(300) }),
            None,
        );
        assert!(long.chars().count() <= 190);
        assert!(!long.contains(['\n', '\r']));
    }

    #[test]
    fn describer_ids_are_unique_scoped_and_excluded_from_agent_surface() {
        let mut ids = std::collections::HashSet::new();
        for function_id in AGENT_FUNCTION_IDS {
            let id = describer_id(function_id).expect(function_id);
            assert!(id.starts_with("browser::approval::describe::"), "{id}");
            assert!(ids.insert(id), "duplicate describer for {function_id}");
            assert!(function_metadata(function_id).is_some());
        }
        for id in [
            "browser::approval::describe::act",
            "browser::pick::start",
            "browser::screencast::start",
            "browser::frame",
            "browser::on-crawl-item",
            "browser::on-session-started",
        ] {
            assert_eq!(function_metadata(id), None, "{id}");
            assert_eq!(describer_id(id), None, "{id}");
        }
    }

    #[test]
    fn describes_the_other_requested_actions_and_scraping_calls() {
        let cases = [
            (
                "browser::sessions::stop",
                json!({ "session_id": "12345678" }),
                "Close tab 12345678 on www.example.com",
            ),
            (
                "browser::upload",
                json!({ "session_id": "12345678", "files": ["secret-name.txt"] }),
                "Upload files in tab 12345678 on www.example.com",
            ),
            (
                "browser::download",
                json!({ "session_id": "12345678", "guid": "download-id" }),
                "Read a downloaded file from tab 12345678 on www.example.com",
            ),
            (
                "browser::styles::write",
                json!({ "session_id": "12345678", "property": "color", "value": "red" }),
                "Change color on an element in tab 12345678 on www.example.com",
            ),
            (
                "browser::clear-browser-data",
                json!({}),
                "Clear all browser data and close every tab",
            ),
            (
                "browser::fetch",
                json!({ "url": "https://example.com/article" }),
                "Fetch https://example.com/article",
            ),
            (
                "browser::stealthy-fetch",
                json!({ "url": "https://example.com/article" }),
                "Fetch a page discreetly from https://example.com/article",
            ),
            (
                "browser::session-fetch",
                json!({ "session_id": "scrape-session", "url": "https://example.com/article" }),
                "Fetch https://example.com/article in scraping session scrape-s",
            ),
            (
                "browser::screenshot-url",
                json!({ "url": "https://example.com/article" }),
                "Capture a screenshot of https://example.com/article",
            ),
            (
                "browser::crawl",
                json!({ "start_urls": ["https://example.com/start", "https://other.example/hidden"] }),
                "Crawl pages starting at https://example.com/start and 1 more URLs",
            ),
        ];
        for (function_id, arguments, expected) in cases {
            assert_eq!(
                summary(function_id, arguments, None),
                expected,
                "{function_id}"
            );
        }
    }

    #[test]
    fn read_only_calls_have_short_summaries_without_cookie_values() {
        for function_id in [
            "browser::snapshot",
            "browser::elements",
            "browser::screenshot",
            "browser::console::read",
            "browser::network::read",
            "browser::dom::read",
            "browser::styles::read",
            "browser::cookies::list",
            "browser::downloads::list",
            "browser::history::list",
        ] {
            assert_eq!(
                summary(
                    function_id,
                    json!({ "session_id": "12345678", "cookie": "private-cookie" }),
                    None,
                ),
                match function_id {
                    "browser::console::read" => {
                        "Read console entries for tab 12345678 on www.example.com"
                    }
                    "browser::network::read" => {
                        "Read network requests for tab 12345678 on www.example.com"
                    }
                    "browser::dom::read" => {
                        "Read the page DOM in tab 12345678 on www.example.com"
                    }
                    "browser::styles::read" => {
                        "Read styles from the page in tab 12345678 on www.example.com"
                    }
                    "browser::cookies::list" => {
                        "Read cookies for tab 12345678 on www.example.com"
                    }
                    "browser::downloads::list" => {
                        "List downloads for tab 12345678 on www.example.com"
                    }
                    "browser::history::list" => {
                        "List browsing history for tab 12345678 on www.example.com"
                    }
                    _ => "Read the page in tab 12345678 on www.example.com",
                },
                "{function_id}"
            );
        }
        assert_eq!(
            summary("browser::sessions::list", json!({}), None),
            "List every open browser tab, yours included"
        );
        assert_eq!(
            summary("browser::tabs::list", json!({}), None),
            "List every tab in the running browser, yours included"
        );
        assert_eq!(
            summary("browser::session-list", json!({}), None),
            "List scraping sessions"
        );
    }
}
