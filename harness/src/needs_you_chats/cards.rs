use super::*;
use crate::ask_store::{AskState, Entry, RelayState};
use crate::needs_you::{Item, ItemKind};

/// The only card fields retained beyond the existing index. Never copy
/// summary, options, delivery details, quick actions or the answer.
#[derive(PartialEq, Eq)]
struct Question {
    kind: &'static str,
    text: String,
    why: Option<String>,
    more: Option<u32>,
    at: At,
}

impl Question {
    fn read(entry: &Entry) -> Option<Self> {
        // A blocking expiry notice also uses Answering, without an answer.
        if !(entry.is_open() || (entry.state == AskState::Answering && entry.outcome.is_none()))
            || entry
                .relay
                .as_ref()
                .is_some_and(|relay| relay.state == RelayState::Failed)
        {
            return None;
        }
        let card = &entry.card;
        let sensitive = if card.form.is_some()
            || entry.deliver_to.as_deref() == Some(crate::private_form::DELIVER_TO)
        {
            Some(("form", "Private form"))
        } else if card.permission.is_some() {
            Some(("permission", "Permission requested"))
        } else if card.trust.is_some() {
            Some(("trust", "Folder trust requested"))
        } else if card.held_message.is_some() {
            Some(("message", "Message held for review"))
        } else if card.terminal.is_some() {
            Some(("terminal", "Input needed in the terminal"))
        } else {
            None
        };
        let mut at = At {
            question_id: Some(entry.question_id.clone()),
            ..At::default()
        };
        // A native ask is the result of the call bearing the question id.
        // Worker cards have no such transcript entry.
        if entry.deliver_to.is_none() && card.is_empty() {
            at.function_call_id = Some(entry.question_id.clone());
            at.entry_id = Some(crate::ids::function_result_entry_id(
                &entry.turn_id,
                &entry.question_id,
            ));
        }
        let (kind, text, why, more) = match sensitive {
            Some((kind, label)) => (kind, label.to_owned(), None, None),
            None => {
                let (first, rest) = entry.questions.split_first()?;
                (
                    "question",
                    first.question.clone(),
                    entry.about.why.clone(),
                    (!rest.is_empty()).then_some(rest.len() as u32),
                )
            }
        };
        Some(Self {
            kind,
            text,
            why,
            more,
            at,
        })
    }
}

#[derive(Default)]
pub(crate) struct Cards {
    questions: HashMap<String, Question>,
    leaving: HashMap<String, i64>,
    unread: HashSet<String>,
    pub(crate) rebuilt: bool,
    pub(crate) gate_ready: bool,
}

impl Cards {
    // A reservation can change without a visible question or a change to the index item.
    pub(crate) fn note_reservation(&mut self, id: &str, since_ms: Option<i64>) -> bool {
        match since_ms {
            Some(since) => self.leaving.insert(id.to_owned(), since) != Some(since),
            None => self.leaving.remove(id).is_some(),
        }
    }

    pub(crate) fn note(&mut self, id: &str, entry: Option<&Entry>, unresolved: bool) -> bool {
        let next = entry.and_then(Question::read);
        let changed = self.questions.get(id) != next.as_ref();
        if changed {
            if let Some(question) = next {
                self.questions.insert(id.to_owned(), question);
            } else {
                self.questions.remove(id);
            }
        }
        let availability = if unresolved {
            self.unread.insert(id.to_owned())
        } else {
            self.unread.remove(id)
        };
        changed || availability
    }

    pub(crate) fn view<'a>(
        &self,
        sessions: Option<&Sessions>,
        items: impl Iterator<Item = &'a Item>,
    ) -> View {
        let mut view = View {
            items: Vec::new(),
            leaving: self
                .leaving
                .iter()
                .map(|(id, since)| format!("{id}.{since}"))
                .collect(),
            waiting: HashSet::new(),
            questions_known: self.rebuilt && self.unread.is_empty() && sessions.is_some(),
            approvals_known: self.gate_ready && sessions.is_some(),
            turns_known: false,
        };
        let Some(sessions) = sessions else {
            return view;
        };
        for item in items {
            let Some(root) = sessions.get(&item.root_session_id) else {
                continue;
            };
            if !sessions.contains_key(&item.session_id) {
                continue;
            }
            view.waiting.insert(root.session_id.clone());
            let row = match item.kind {
                ItemKind::RelayFailed => continue,
                ItemKind::Approval => {
                    let id = format!("{}.{}", item.id, item.since_ms);
                    let mut row = ChatItem::new(root, id, Kind::Approval, item.since_ms);
                    row.session_id.clone_from(&item.session_id);
                    row.at.function_call_id = item.reference.function_call_id.clone();
                    row.label = Some("Approval requested".into());
                    row
                }
                kind => {
                    let wire = json!(kind);
                    let name = wire.as_str().unwrap_or("unknown");
                    let Some(row) = self.question_row(root, item, name) else {
                        continue;
                    };
                    row
                }
            };
            view.items.push(row);
        }
        view
    }

    fn question_row(&self, root: &SessionSummary, item: &Item, kind: &str) -> Option<ChatItem> {
        let mut row = ChatItem::new(root, item.id.clone(), Kind::Question, item.since_ms);
        row.session_id.clone_from(&item.session_id);
        match kind {
            // A known ask with no projection has been reserved or closed.
            // Never bring it back as a generic wait.
            "permission" | "question" | "trust" | "terminal" | "message" | "form" => {
                let q = self.questions.get(&item.id)?;
                row.at = q.at.clone();
                row.card_kind = Some(q.kind.into());
                row.question = Some(q.text.clone());
                row.why = q.why.clone();
                row.more = q.more;
            }
            other => {
                row.card_kind = Some(other.into());
                row.question = Some("Needs you".into());
                row.at.question_id.clone_from(&item.reference.question_id);
                row.at
                    .function_call_id
                    .clone_from(&item.reference.function_call_id);
            }
        }
        Some(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::needs_you::{Tree, approval_draft, finish};

    #[test]
    fn an_unfamiliar_kind_keeps_only_its_name_and_navigation() {
        let root = SessionSummary {
            session_id: "root".into(),
            ..Default::default()
        };
        let draft = approval_draft(&json!({
            "session_id":"child", "function_call_id":"call", "pending_at":12,
            "function_id":"marker function", "session_title":"marker title", "ordinary":true
        }))
        .unwrap();
        let item = finish(
            draft,
            &Tree {
                root_session_id: "root".into(),
                ..Default::default()
            },
        );
        let cards = Cards::default();
        let row = cards.question_row(&root, &item, "action").unwrap();
        assert_eq!(row.kind, Kind::Question);
        assert_eq!(row.card_kind.as_deref(), Some("action"));
        assert_eq!(row.question.as_deref(), Some("Needs you"));
        assert_eq!(row.at.function_call_id.as_deref(), Some("call"));
        assert_eq!(row.id, item.id);
        assert_eq!(row.session_id, "child");
        assert_eq!(row.root_session_id, "root");
        assert_eq!(row.since_ms, 12);
        assert!(!json!(row).to_string().contains("marker"));
        for kind in [
            "question",
            "permission",
            "trust",
            "message",
            "terminal",
            "form",
        ] {
            assert!(cards.question_row(&root, &item, kind).is_none());
        }
    }
}
