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
    unread: HashSet<String>,
    pub(crate) rebuilt: bool,
    pub(crate) gate_ready: bool,
}

impl Cards {
    pub(crate) fn note(
        &mut self,
        id: &str,
        entry: Option<&Entry>,
        unresolved: bool,
    ) -> bool {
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
            let mut row = match item.kind {
                ItemKind::RelayFailed => continue,
                ItemKind::Approval => {
                    let id = format!("{}.{}", item.id, item.since_ms);
                    let mut row = ChatItem::new(root, id, Kind::Approval, item.since_ms);
                    row.at.function_call_id = item.reference.function_call_id.clone();
                    row.label = Some("Approval requested".into());
                    row
                }
                _ => {
                    let Some(q) = self.questions.get(&item.id) else {
                        continue;
                    };
                    let mut row =
                        ChatItem::new(root, item.id.clone(), Kind::Question, item.since_ms);
                    row.at = q.at.clone();
                    row.card_kind = Some(q.kind.into());
                    row.question = Some(q.text.clone());
                    row.why = q.why.clone();
                    row.more = q.more;
                    row
                }
            };
            row.session_id.clone_from(&item.session_id);
            view.items.push(row);
        }
        view
    }
}
