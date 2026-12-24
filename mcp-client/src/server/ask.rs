//! Tool calls that wait for a person: the call that opens a form, and the
//! one repeat that carries its answer.
use std::sync::atomic::{AtomicU64, Ordering};

use rmcp::model::{CallToolResponse, InputRequiredResult, InputResponses};

use super::{
    Arc, BlockCtx, CallFailure, Conn, Manager, Server, ServiceError, failure_text, function_id,
    read_id, scrub, timeout, tool_result, wire,
};
use crate::forms::{
    AnswerRequest, AnswerResponse, FormAction, FormOutcome, FormsList, MAX_ROUNDS, Question,
    parts_of,
};

/// Never the same twice, so no form outlives a server entry that is removed
/// and added again.
pub(super) fn next_identity() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Server {
    pub(super) fn identity(&self) -> u64 {
        self.identity.load(Ordering::SeqCst)
    }

    /// The entry, its credentials or its sign-in changed: what was asked
    /// before is not answered as whoever comes now.
    pub(super) fn new_identity(&self) -> u64 {
        let new = next_identity();
        self.identity.store(new, Ordering::SeqCst);
        self.forms.forget(|_, asked| asked.server == self.name);
        new
    }

    /// Opens the form `asked` holds for `question`'s call.
    fn open_form(&self, asked: InputRequiredResult, mut question: Question) -> Result<(), String> {
        if question.identity != self.identity() {
            return Err(format!(
                "the entry or the sign-in of `{}` changed during the call",
                self.name
            ));
        }
        if question.round > MAX_ROUNDS {
            return Err(format!(
                "`{}` asked for more than {MAX_ROUNDS} forms for one call",
                self.name
            ));
        }
        question.parts = parts_of(&asked, |text| scrub(text, &self.secrets.values()))?;
        question.request_state = asked.request_state;
        self.forms.ask(question)
    }

    /// What a call answered `input_required` returns: always an error, since
    /// the tool has not run.
    pub(super) fn wait_for_person(&self, asked: InputRequiredResult, question: Question) -> String {
        let id = function_id(&self.name, &question.params.name);
        match self.open_form(asked, question) {
            Ok(()) => format!(
                "waiting_for_person: nothing was done yet. `{}` wants a person to approve or complete this call, and its form is open on the MCP client page. Ask them to answer it there; the call then goes on by itself. Do not call `{id}` again for this",
                self.name
            ),
            Err(why) => format!("nothing was done: {why}"),
        }
    }

    /// Sends the answered call once, on `conn`, and never again.
    async fn repeat(
        &self,
        conn: &Conn,
        question: Question,
        responses: InputResponses,
        action: FormAction,
    ) -> AnswerResponse {
        let mut params = question.params.clone();
        params.input_responses = Some(responses);
        params.request_state.clone_from(&question.request_state);
        let limit = self.timings.call;
        let answer = |outcome, message: Option<String>, result| AnswerResponse {
            outcome,
            message: message.map(|m| scrub(&m, &self.secrets.values())),
            result,
        };
        let failed = |message| answer(FormOutcome::Failed, Some(message), None);
        let unknown = |message| answer(FormOutcome::Unknown, Some(message), None);
        match timeout(limit, conn.peer.call_tool_once(params)).await {
            Ok(Ok(CallToolResponse::Complete(result))) => {
                let ctx = BlockCtx {
                    server: &self.name,
                    read_registered: self.registry.target(&read_id(&self.name)).await.is_some(),
                    asked_uri: None,
                    many: false,
                };
                match tool_result(&wire(result), &ctx, question.keep) {
                    Ok(result) => answer(FormOutcome::Done, None, Some(result)),
                    Err(message) => failed(message),
                }
            }
            Ok(Ok(CallToolResponse::InputRequired(_))) if action != FormAction::Accept => failed(
                "nothing was done: the server asked again after the form was declined".into(),
            ),
            Ok(Ok(CallToolResponse::InputRequired(asked))) => {
                let round = question.round + 1;
                match self.open_form(asked, Question { round, ..question }) {
                    Ok(()) => answer(FormOutcome::AskedAgain, None, None),
                    Err(why) => failed(format!("the call did not finish: {why}")),
                }
            }
            Ok(Ok(_) | Err(ServiceError::UnexpectedResponse)) => unknown(self.unread()),
            Ok(Err(e)) => {
                let failure = self.request_failed(self.classify(&e));
                let text = failure_text(&self.name, &failure);
                match failure {
                    CallFailure::Transport(_) => unknown(format!(
                        "{text}. outcome unknown: check before retrying a write"
                    )),
                    _ => failed(text),
                }
            }
            Err(_) => {
                let secs = limit.as_secs();
                unknown(failure_text(&self.name, &CallFailure::Timeout { secs }))
            }
        }
    }

    /// An answer that is no tool result and no form this client can read.
    pub(super) fn unread(&self) -> String {
        format!(
            "`{}` answered with something this client cannot read, such as a form of a kind it does not support. outcome unknown: check before retrying a write",
            self.name
        )
    }
}

/// What the chat a call came from hears about its end. Only this worker's own
/// words: the harness stores what a worker sends like a message the person
/// wrote, so nothing the server said goes in it.
fn chat_text(id: &str, action: FormAction, outcome: FormOutcome) -> Option<String> {
    let ended = match (outcome, action) {
        (FormOutcome::AskedAgain, _) => return None,
        (_, FormAction::Decline | FormAction::Cancel) => {
            "was declined. Do not call it again unless the person asks"
        }
        (FormOutcome::Done, _) => {
            "was answered and the call finished. Its result went to the person who answered"
        }
        // A refusal picked as one of the form's own choices ends here too.
        (FormOutcome::Failed, _) => {
            "was answered, and the server refused the call or it failed. The person who answered was told why. Do not call it again unless the person asks"
        }
        (FormOutcome::Unknown, _) => {
            "was answered, but the server's answer never came: the outcome is unknown. Check before calling it again"
        }
    };
    Some(format!(
        "[notification] mcp-client: the form of `{id}` {ended}."
    ))
}

impl Manager {
    pub fn forms(&self) -> FormsList {
        self.forms.list()
    }

    /// Answers one open form. A value the form does not take, or a server
    /// that is not connected, leaves it open.
    pub async fn answer_form(&self, request: AnswerRequest) -> Result<AnswerResponse, String> {
        let name = self.forms.server_of(&request.id)?;
        let server = self.servers.lock().await.get(&name).cloned();
        let ready = server.and_then(|s| {
            let conn: Arc<Conn> = s.peer.read().unwrap().clone()?;
            s.ready_on(&conn).then_some((s, conn))
        });
        let Some((server, conn)) = ready else {
            if request.action == FormAction::Accept {
                return Err(format!(
                    "`{name}` is not connected, so the answer was not sent. The form stays open"
                ));
            }
            let (question, _) = self.forms.take(&request)?;
            self.tell_chat(&question, request.action, FormOutcome::Failed);
            return Ok(AnswerResponse {
                outcome: FormOutcome::Failed,
                message: Some(format!(
                    "Declined. `{name}` is not connected and was not told."
                )),
                result: None,
            });
        };
        let (question, responses) = self.forms.take(&request)?;
        // Taken for another entry or sign-in: dropped, never sent.
        if question.identity != conn.identity || question.identity != server.identity() {
            return Err(crate::forms::GONE.into());
        }
        let answered = server
            .repeat(&conn, question.clone(), responses, request.action)
            .await;
        self.tell_chat(&question, request.action, answered.outcome);
        Ok(answered)
    }

    fn tell_chat(&self, question: &Question, action: FormAction, outcome: FormOutcome) {
        let id = function_id(&question.server, &question.params.name);
        if let Some(session) = &question.session
            && let Some(text) = chat_text(&id, action, outcome)
        {
            self.host.tell_chat(session, text);
        }
    }
}
