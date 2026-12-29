//! A fixed sequence of actions on one page, without a judge.

use schemars::JsonSchema;
use serde::de::Error as _;
use serde::{Deserialize, Serialize, de};

use super::act::Action;
use super::elements::ElementsOutput;
use super::*;

#[derive(Deserialize, JsonSchema)]
pub struct StepsInput {
    pub session_id: String,
    /// Actions in order. All use this tab and the refs from the last page read.
    #[serde(deserialize_with = "actions")]
    #[schemars(length(min = 1, max = 25))]
    pub steps: Vec<Action>,
}

fn actions<'de, D: de::Deserializer<'de>>(d: D) -> Result<Vec<Action>, D::Error> {
    let steps = Vec::deserialize(d).map_err(|_| D::Error::custom("invalid browser action"))?;
    if !(1..=25).contains(&steps.len()) {
        return Err(D::Error::custom("expected 1 to 25 actions"));
    }
    Ok(steps)
}

#[derive(Serialize, JsonSchema)]
pub struct StepsOutput {
    pub ok: bool,
    /// What each completed action did, in order. Earlier actions are not undone.
    pub completed: Vec<String>,
    /// The first action that failed or could not start, counting from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_step: Option<u32>,
    /// Why the sequence stopped or the page could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The final page, including on action failure, when it is still safe to read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<ElementsOutput>,
}

pub(super) fn register(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    let sx = sessions.clone();
    iii.register_function(
        STEPS_ID,
        gated(move |req: StepsInput| {
            let sx = sx.clone();
            async move {
                let session = get_session(&sx, &req.session_id).await?;
                ensure_writable(&session, STEPS_ID)?;
                session.touch();
                let _navigation = turn(&session.navigation_lock).await?;
                let result = execute(&sx, &session, &req.steps).await;
                session.touch();
                Ok::<_, Error>(result)
            }
        })
        .on(sessions, STEPS_ID)
        .observable(false)
        .description(STEPS_DESC),
    );
}

async fn address(sessions: &Sessions, session: &Session, by: &Asking) -> Result<String, Error> {
    go_on()?;
    guard_closed(sessions, by, &session.id).await?;
    let url = session
        .page
        .url()
        .await
        .ok()
        .flatten()
        .ok_or_else(|| handler_err("the tab has no address yet"))?;
    go_on()?;
    if let Some(denied) = session.take_navigation_error() {
        return Err(handler_err(denied));
    }
    ensure_origin_permission(&sessions.config.load(), &url, OriginPermission::Access)?;
    Ok(url)
}

fn same_site(first: &str, current: &str) -> bool {
    first == current
        || matches!((origin_of(first), origin_of(current)), (Some(a), Some(b)) if a == b)
}

async fn execute(sessions: &Sessions, session: &Session, steps: &[Action]) -> StepsOutput {
    let by = Asking::now();
    let redact = Redact::new(steps);
    let mut out = StepsOutput {
        ok: false,
        completed: Vec::new(),
        failed_step: None,
        error: None,
        page: None,
    };
    session.clear_navigation_error();
    let mut first: Option<String> = None;
    let mut busy = false;
    for (index, action) in steps.iter().enumerate() {
        let url = match address(sessions, session, &by).await {
            Ok(url) => url,
            Err(error) => {
                out.failed_step = Some(index as u32 + 1);
                out.error = Some(redact.error(error));
                return out;
            }
        };
        let started = now_ms();
        let done = if !same_site(first.get_or_insert_with(|| url.clone()), &url) {
            Err(handler_err(
                "the tab left the site. Read the new page before acting",
            ))
        } else if busy {
            Err(handler_err(
                "the page is still loading. Read it before continuing",
            ))
        } else if let Err(error) = go_on() {
            Err(error)
        } else {
            perform(session, action).await
        };
        match done {
            // Only select reports text supplied by the page.
            Ok(detail) if action.action == "select" => out.completed.push(redact.clean(&detail)),
            Ok(detail) => out.completed.push(detail),
            Err(error) => {
                out.failed_step = Some(index as u32 + 1);
                out.error = Some(redact.error(error));
                break;
            }
        }
        // A submit can leave the document in place until a request returns.
        let deadline = std::time::Instant::now() + Duration::from_millis(NETWORK_SETTLE_MAX_MS);
        busy = tokio::select! {
            biased;
            _ = step::until_overtaken() => true,
            settled = settle_network(session, started, deadline) => !settled,
        };
    }

    let read = async {
        address(sessions, session, &by).await?;
        let mut page = observe_settled(session).await?;
        address(sessions, session, &by).await?;
        ensure_origin_permission(&sessions.config.load(), &page.url, OriginPermission::Access)?;
        page.busy |= busy;
        let page = redact.page(page);
        go_on_or(TAKEN_MEANWHILE)?;
        Ok::<_, Error>(page)
    };
    let result = tokio::select! {
        biased;
        _ = step::until_overtaken() => Err(handler_err(TAKEN_MEANWHILE)),
        result = read => result,
    };
    match result {
        Ok(page) => out.page = Some(page),
        Err(error) => {
            out.error.get_or_insert_with(|| redact.error(error));
        }
    }
    out.ok = out.error.is_none();
    out
}

// A field, a validation message, the title or a redirect can echo input.
struct Redact(Vec<String>);

impl Redact {
    fn new(steps: &[Action]) -> Self {
        let mut hide = Vec::new();
        for text in steps.iter().filter_map(|s| s.text.as_deref()) {
            // Replacing a short entry like "5" across the page would also
            // erase it from unrelated prices, dates and addresses.
            if text.chars().count() < 4 {
                continue;
            }
            hide.push(text.to_owned());
            hide.push(text.split_whitespace().collect::<Vec<_>>().join(" "));
            let encoded: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
            hide.push(encoded.replace('+', "%20"));
            hide.push(encoded);
        }
        hide.retain(|s| s.chars().count() >= 4);
        hide.sort_by_key(|s| std::cmp::Reverse(s.len()));
        hide.dedup();
        Self(hide)
    }

    fn error(&self, error: Error) -> String {
        match error {
            Error::Handler(why) => self.clean(&why),
            other => self.clean(&other.to_string()),
        }
    }

    fn clean(&self, text: &str) -> String {
        let mut clean = text.to_owned();
        for secret in &self.0 {
            if clean.contains(secret) {
                clean = clean.replace(secret, "…");
            }
        }
        clean
    }

    fn page(&self, mut page: ElementsOutput) -> ElementsOutput {
        page.title = self.clean(&page.title).chars().take(512).collect();
        page.url = self.clean(&page.url).chars().take(2048).collect();
        page.text = self.clean(&page.text).chars().take(6000).collect();
        // Keep whole rows so every ref that is shown is usable.
        let mut left = 14_000usize;
        let mut keep = 0;
        for row in &mut page.elements {
            // elements.js already masks passwords. It also clips long field
            // values, so they might no longer match the original text.
            if let Some(value) = &mut row.value
                && (row.input_type.as_deref() == Some("password")
                    || (!self.0.is_empty()
                        && row.operations.iter().any(|op| op == "type")
                        && value.chars().count() >= 4))
            {
                *value = "(set)".into();
            }
            row.label = self.clean(&row.label);
            row.role = self.clean(&row.role);
            for field in [
                &mut row.value,
                &mut row.checked,
                &mut row.selected,
                &mut row.expanded,
                &mut row.input_type,
                &mut row.name,
                &mut row.autocomplete,
            ]
            .into_iter()
            .flatten()
            .chain(&mut row.options)
            {
                *field = self.clean(field);
            }
            let size = serde_json::to_vec(row).expect("element serializes").len();
            let Some(rest) = left.checked_sub(size + 1) else {
                break;
            };
            left = rest;
            keep += 1;
        }
        page.omitted = page
            .omitted
            .saturating_add((page.elements.len() - keep) as u32);
        page.elements.truncate(keep);
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(body: serde_json::Value) -> Result<StepsInput, serde_json::Error> {
        let mut body = body;
        body["session_id"] = json!("b1");
        serde_json::from_value(body)
    }

    #[test]
    fn one_to_twenty_five_steps_share_one_tab() {
        let click = json!({"action":"click", "ref":"n1"});
        assert!(input(click.clone()).is_err());
        for n in [0, 1, 25, 26] {
            assert_eq!(
                input(json!({"steps": vec![&click; n]})).is_ok(),
                (1..=25).contains(&n)
            );
        }
        for bad in [
            json!({}),
            json!({"steps":[{"action":"click","steps":[click]}]}),
            json!({"steps":[{"session_id":"b2","action":"scroll"}]}),
            json!({"steps":[{"holder":"desk","action":"scroll"}]}),
            json!({"steps":[{"steps":[click]}]}),
            json!({"steps":[click, {}]}),
        ] {
            assert!(input(bad).is_err());
        }
    }

    #[test]
    fn short_entries_stay_readable_but_passwords_are_always_hidden() {
        let req = input(json!({"steps":[
            {"action":"type","text":"5"},
            {"action":"type","text":"café"},
            {"action":"type","text":"été"}
        ]}))
        .unwrap();
        let page = serde_json::from_value(json!({
            "url":"https://example.org/5", "title":"5", "text":"5 été café",
            "can_scroll_down":false, "can_scroll_up":false, "omitted":0,
            "elements":[
                {"ref":"n1","role":"textbox","label":"Season","operations":["type"],"value":"été"},
                {"ref":"n2","role":"textbox","label":"PIN","operations":["type"],
                 "input_type":"password","value":"5"}
            ]
        }))
        .unwrap();
        let page = Redact::new(&req.steps).page(page);
        assert_eq!(page.text, "5 été …");
        assert_eq!(page.url, "https://example.org/5");
        assert_eq!(page.elements[0].value.as_deref(), Some("été"));
        assert_eq!(page.elements[1].value.as_deref(), Some("(set)"));
    }

    #[test]
    fn the_page_keeps_whole_rows_and_no_echo_of_typed_input() {
        let req = input(json!({"steps":[{"action":"type","text":"hidden word"}]})).unwrap();
        let redact = Redact::new(&req.steps);
        let row = json!({"ref":"n1", "role":"textbox", "label":"hidden word",
                         "value":"hidden word", "operations":["type"]});
        let page = serde_json::from_value(json!({
            "url":"https://example.org/?q=hidden+word", "title":"hidden word",
            "text":"hidden word", "can_scroll_down":false, "can_scroll_up":false,
            "elements":vec![row; 250], "omitted":3
        }))
        .unwrap();
        let page = redact.page(page);
        assert!(!json!(page).to_string().contains("hidden"));
        assert!(page.omitted > 3);
        assert_eq!(page.omitted as usize + page.elements.len(), 253);
        assert_eq!(page.elements[0].r#ref, "n1");
        assert!(!redact.clean("error: hidden word").contains("hidden"));
    }
}
