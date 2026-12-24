//! The way of one call: the policy, the pre-call chain, the function, the
//! post-call chain, and the release of a held one.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures_util::FutureExt as _;
use iii_helpers::observability::opentelemetry::Context;
use iii_helpers::observability::opentelemetry::trace::FutureExt as _;
use iii_sdk::protocol::CallRequest;
use serde_json::{Value, json};

use super::Answer;
use super::chat::Chat;
use super::store::{self, Row, Step, failed};
use crate::call::{self, ResultData};
use crate::clients::engine::resolve_namespace;
use crate::deps::Deps;
use crate::error::HarnessError;
use crate::filesystem_scope as scope;
use crate::functions::function_resolve::{FunctionResolveRequest, FunctionResolveResponse};
use crate::functions::observe;
use crate::hooks::APPROVAL_GATE_ID;
use crate::hooks::runner::{PostCallOutcome, PreCallOutcome};
use crate::locks::LockGuard;
use crate::types::content::ContentBlock;
use crate::types::message::AgentMessage;

/// Where a call runs, and where it would without `namespace`.
fn namespaces(row: &Row) -> (String, String) {
    (
        resolve_namespace(&row.function_id, row.namespace.as_deref()),
        resolve_namespace(&row.function_id, None),
    )
}

/// Between a hook's hold and the row that says so, the person may already
/// answer: [`resolve`] waits for this. Never held while a person decides or
/// the function runs, and never taken by a turn's end.
async fn step_lock(deps: &Deps, row: &Row) -> LockGuard {
    let key = format!("chat-call:{}/{}", row.session_id, row.call_id);
    deps.locks.guard(&key).await
}

/// Run `work` on its own, so that neither the request that started it nor
/// its timeout ends it. One that fails leaves an answer, not a silence.
fn detach(
    deps: &Deps,
    row: &Row,
    work: impl Future<Output = Result<(), HarnessError>> + Send + 'static,
) -> tokio::task::JoinHandle<()> {
    let (deps, row) = (deps.clone(), row.clone());
    let work = async move {
        let problem = match AssertUnwindSafe(work).catch_unwind().await {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(_) => "the harness failed".to_string(),
        };
        tracing::warn!(session_id = %row.session_id, call_id = %row.call_id, %problem, "a chat's call failed in the harness");
        give_up(&deps, &row).await;
    };
    let work = iii_sdk::scope(iii_sdk::current_invocation(), work);
    tokio::spawn(work.with_context(Context::current()))
}

/// A call that could not be written for sure: answer it if it was.
pub(super) fn abandon(deps: &Deps, row: Row) {
    let deps = deps.clone();
    tokio::spawn(async move { give_up(&deps, &row).await });
}

/// How long after the last try each next one comes, while the state worker
/// does not answer.
const GIVE_UP_AFTER_SECS: [u64; 5] = [0, 1, 5, 15, 60];

/// Hold a call again whose release failed, if it was `taken` all the same. The
/// caller has its step lock, so a second release waits for this.
async fn give_back(deps: &Deps, held: &Row, taken: &Row) {
    for wait in [0, 1, 4] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        let now = store::get(deps, &held.session_id, &held.call_id).await;
        let was_taken = matches!(now, Ok(Some(now)) if now == *taken);
        if was_taken
            && store::swap(deps, taken, &held.at(held.step.clone()))
                .await
                .is_ok()
        {
            return;
        }
    }
}

/// Answer a call that nobody works on any more.
async fn give_up(deps: &Deps, row: &Row) {
    for wait in GIVE_UP_AFTER_SECS {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        match try_give_up(deps, row).await {
            Ok(()) => return,
            Err(error) => {
                tracing::warn!(session_id = %row.session_id, call_id = %row.call_id, %error, "a chat's call has no answer yet")
            }
        }
    }
}

async fn try_give_up(deps: &Deps, row: &Row) -> Result<(), HarnessError> {
    let now = store::get(deps, &row.session_id, &row.call_id).await?;
    // One that another request made or released is that one's to answer.
    let Some(now) = now.filter(|now| now.request == row.request) else {
        return Ok(());
    };
    let answer = match &now.step {
        Step::Checking { .. } => Answer::Denied {
            reason: "The harness could not check this call, so it was not run. Try again with a \
                     new call_id."
                .into(),
        },
        Step::Running => failed(
            "The harness lost this call while it ran: it ran at most once, and its result is \
             unknown.",
        ),
        _ => return Ok(()),
    };
    // It may have its answer, and only the row could not say so.
    let answer = store::answer_of(deps, &now).unwrap_or(answer);
    settle(deps, &now, answer).await
}

/// Decide on a new call, and run it when nothing holds or denies it.
pub(super) fn start(deps: &Deps, row: Row, arguments: Value) {
    let (task, call) = (deps.clone(), row.clone());
    detach(deps, &row, async move {
        // Read after the row was written: see `store::create`.
        let Some(chat) = Chat::running(&task, &call.session_id, &call.turn_id).await? else {
            store::withdraw(&task, &call.session_id, &call.turn_id).await;
            return Ok(());
        };
        if let Some(reason) = refused(&task, &chat, &call, &arguments).await {
            return settle(&task, &call, Answer::Denied { reason }).await;
        }
        let lock = step_lock(&task, &call).await;
        let arguments = stamp(&task, &chat, &call, arguments, &[], None).await?;
        check(&task, &chat, &call, arguments, None, &[], lock).await
    });
}

fn text_of(data: ResultData) -> String {
    ContentBlock::join_text(&data.content)
}

/// What is decided before any hook: the ids closed to agents, the policy,
/// a gate too old for the call, a function that is not there.
async fn refused(deps: &Deps, chat: &Chat, row: &Row, arguments: &Value) -> Option<String> {
    let id = &row.function_id;
    if let Some(reason) = chat.refusal(id, arguments) {
        return Some(reason);
    }
    let (namespace, implicit) = namespaces(row);
    if !chat.policy().allows_in(&namespace, id) {
        let functions = deps.functions().await;
        return Some(text_of(call::denied_result_with_hint(
            id,
            chat.turn().options.keeps_to_folder(),
            call::closest_permitted(&namespace, id, chat.policy(), &functions).as_deref(),
            &call::permitted_namespaces(id, chat.policy(), &functions),
        )));
    }
    if let Some(data) = old_gate(deps, id, &namespace, &implicit).await {
        return Some(text_of(data));
    }
    let engine = deps.engine().await;
    crate::turn_loop::unregistered_refusal(deps, &engine, chat.policy(), id, &namespace)
        .await
        .map(text_of)
}

/// A bound gate too old to show where the call runs could let it pass unseen.
async fn old_gate(deps: &Deps, id: &str, namespace: &str, implicit: &str) -> Option<ResultData> {
    let gate = if namespace != implicit && deps.hooks.approval_gate_bound() {
        Some(deps.engine().await.approval_gate_calls_namespaces().await)
    } else {
        None
    };
    call::old_gate_refusal(id, namespace, implicit, gate)
}

/// The chat's folder on a shell or file call, in place of any it brought.
/// `held`: the arguments a hook reviewed, whose narrower boundary stays.
async fn stamp(
    deps: &Deps,
    chat: &Chat,
    row: &Row,
    arguments: Value,
    once: &[String],
    held: Option<&Value>,
) -> Result<Value, HarnessError> {
    let (namespace, implicit) = namespaces(row);
    let timeout = deps.cfg().await.session_timeout_ms;
    let session = crate::filesystem_grants::roots(&deps.iii, &row.session_id, timeout).await?;
    let mut roots = scope::session_grants_in(&namespace, &implicit, &session).to_vec();
    roots.extend(once.iter().cloned());
    roots.sort();
    roots.dedup();
    let options = &chat.turn().options;
    let boundary = deps
        .filesystem_boundary(&row.function_id, Some(options))
        .await;
    Ok(scope::inject(
        &row.function_id,
        arguments,
        options.filesystem_root(),
        &roots,
        scope::release_boundary(held, boundary),
    ))
}

fn done(data: ResultData) -> Answer {
    Answer::Done {
        content: data.content,
        is_error: data.is_error,
        details: data.details,
    }
}

async fn settle(deps: &Deps, row: &Row, answer: Answer) -> Result<(), HarnessError> {
    store::settle(deps, row, answer).await?;
    Ok(())
}

/// The refusal of a call whose agent relies on the approval gate
/// ([`crate::chat_key::RegisterResponse::gated`]) while none is bound: nobody
/// would ask the person.
fn gate_gone(deps: &Deps, row: &Row) -> Option<Answer> {
    (row.gated && !deps.hooks.approval_gate_bound()).then(|| Answer::Denied {
        reason: "The approval gate, which asks the person about this chat's calls, is not \
                 running, so this call was not let through. Tell the person."
            .into(),
    })
}

/// The pre-call chain, from its start or after the hook that held the call
/// (`after`), then the function. `row` is `checking`, `lock` its step lock.
async fn check(
    deps: &Deps,
    chat: &Chat,
    row: &Row,
    arguments: Value,
    after: Option<&str>,
    once: &[String],
    lock: LockGuard,
) -> Result<(), HarnessError> {
    if let Some(answer) = gate_gone(deps, row) {
        return settle(deps, row, answer).await;
    }
    let (namespace, _) = namespaces(row);
    let (outcome, holder_missing) = deps
        .hooks
        .resume_pre_call(
            chat.turn(),
            0,
            &row.call_id,
            &row.function_id,
            &namespace,
            &arguments,
            Some(&row.description),
            after,
        )
        .await;
    // Without the hook that held it nobody knows which hooks were still to
    // come, and the gate may be one of them. After the gate itself a person
    // allowed it, and a call that ran was let through before.
    let asked = after == Some(APPROVAL_GATE_ID) || row.step == Step::Checking { ran: true };
    if holder_missing && !asked {
        let reason = format!(
            "{}, which held this call, no longer checks it, so the hooks after it could not be \
             asked. The call did not run: try again with a new call_id.",
            after.unwrap_or_default()
        );
        return settle(deps, row, Answer::Denied { reason }).await;
    }
    match outcome {
        PreCallOutcome::Deny(reason) => settle(deps, row, Answer::Denied { reason }).await,
        PreCallOutcome::Hold {
            held_by, arguments, ..
        } => hold(deps, row, held_by, arguments).await,
        PreCallOutcome::Continue {
            arguments: checked, ..
        } => {
            // Gone meanwhile, so maybe not asked.
            if let Some(answer) = gate_gone(deps, row) {
                return settle(deps, row, answer).await;
            }
            // Stamped again: no hook widens the chat's folder.
            let checked = stamp(deps, chat, row, checked, once, Some(&arguments)).await?;
            drop(lock);
            run(deps, chat, row, checked).await
        }
    }
}

async fn hold(deps: &Deps, row: &Row, by: String, arguments: Value) -> Result<(), HarnessError> {
    let from_gate = by.starts_with("approval::");
    let ran = row.step == Step::Running;
    let arguments = arguments.to_string();
    let held = row.at(Step::Held { by, arguments, ran });
    if !store::swap(deps, row, &held).await? && from_gate {
        // Withdrawn while the gate wrote its card, maybe after it cleared
        // the turn's: nobody would ever take that card away.
        clear_cards(deps, &row.turn_id).await;
    }
    Ok(())
}

const GATE_TURN_COMPLETED: &str = "approval::on-turn-completed";

/// Tell the gate again that a turn is over. Read as an observer's envelope by
/// today's gate, as the bare event by an older one.
async fn clear_cards(deps: &Deps, turn_id: &str) {
    let id = format!("harness-withdrawn-{turn_id}");
    let request = CallRequest {
        function_id: GATE_TURN_COMPLETED.into(),
        payload: json!({
            "observer_id": "harness::chat-tools",
            "activation_id": id,
            "function_id": crate::events::ON_TURN_COMPLETED_FN,
            "invocation_id": id,
            "status": "success",
            "started_at_ms": AgentMessage::now_ms().max(0),
            "duration_ms": 0.0,
            "output": { "turn_id": turn_id },
            "turn_id": turn_id,
        }),
        action: None,
        timeout_ms: Some(deps.cfg().await.session_timeout_ms),
    };
    if let Err(error) = deps.iii.call(request).await {
        tracing::warn!(turn_id, %error, "could not clear the card of a withdrawn call");
    }
}

/// Call the function. Whoever writes `running` over the row's present step
/// is the only one to get past the first line.
async fn run(deps: &Deps, chat: &Chat, row: &Row, arguments: Value) -> Result<(), HarnessError> {
    let running = row.at(Step::Running);
    if !store::swap(deps, row, &running).await? {
        return Ok(());
    }
    let (namespace, implicit) = namespaces(row);
    let raw = if row.function_id == crate::description::SET_DESCRIPTION_ID && namespace == implicit
    {
        let session = deps.session().await;
        crate::turn_loop::set_description_result(&session, &row.session_id, &arguments).await
    } else {
        observe::invoke(
            deps,
            &deps.engine().await,
            chat.policy(),
            &row.function_id,
            row.namespace.as_deref(),
            &arguments,
            &row.session_id,
            false,
            Some(chat.caller()),
        )
        .await
    };
    let _lock = step_lock(deps, row).await;
    let outcome = deps
        .hooks
        .run_post_call(
            chat.turn(),
            0,
            &row.call_id,
            &row.function_id,
            &namespace,
            &arguments,
            raw,
        )
        .await;
    match outcome {
        PostCallOutcome::Hold { held_by, .. } => hold(deps, &running, held_by, arguments).await,
        PostCallOutcome::Result {
            mut result,
            fs_scope_root,
            ..
        } => {
            if let Some(root) = fs_scope_root {
                // iii's own turn moves along; another harness's agent stays
                // in the folder its process runs in.
                result.content.push(ContentBlock::text(format!(
                    "This chat stays in its folder: name files in {root} by their full path."
                )));
            }
            let limit = deps.cfg().await.max_result_bytes;
            settle(deps, &running, done(call::cap_result(result, limit))).await
        }
    }
}

/// How long [`resolve`] waits for a released call: the gate gives it 30 s,
/// and would show the card again after that. It waits at all because a
/// function that ends in another hold replaces the gate's record, which the
/// gate looks for once this has answered.
const RELEASE_WAIT: Duration = Duration::from_secs(20);

/// `harness::function::resolve` for a call held here; `None` when it is none.
pub(crate) async fn resolve(
    deps: &Deps,
    req: &FunctionResolveRequest,
) -> Result<Option<FunctionResolveResponse>, HarnessError> {
    let resolved = |resolved| {
        Ok(Some(FunctionResolveResponse {
            resolved,
            turn_resumed: false,
        }))
    };
    let Some(row) = store::get(deps, &req.session_id, &req.function_call_id).await? else {
        return Ok(None);
    };
    // The first thing after a restart may be the person's answer.
    store::load(deps).await?;
    let lock = step_lock(deps, &row).await;
    let Some(row) = store::get(deps, &req.session_id, &req.function_call_id).await? else {
        return Ok(None);
    };
    let Step::Held { by, arguments, ran } = row.step.clone() else {
        return resolved(false);
    };
    if row.turn_id != req.turn_id {
        return resolved(false);
    }
    match req.action.as_deref().unwrap_or("deliver") {
        "deliver" => {
            let limit = deps.cfg().await.max_result_bytes;
            let answer = delivered(req, limit);
            resolved(store::settle(deps, &row, answer).await?)
        }
        "execute" => {
            let Some(chat) = Chat::running(deps, &row.session_id, &row.turn_id).await? else {
                store::withdraw(deps, &row.session_id, &row.turn_id).await;
                return resolved(false);
            };
            let arguments: Value = serde_json::from_str(&arguments)
                .map_err(|_| HarnessError::State("malformed arguments of a held call".into()))?;
            let once = req.fs_scope.as_ref().map(|s| s.grants.clone());
            let once = once.unwrap_or_default();
            let (tell, taken) = tokio::sync::oneshot::channel();
            // Taken: a second release finds nothing held.
            let call = row.released(ran);
            let (task, held) = (deps.clone(), row.clone());
            // From the first write on: whatever happens to this request, the
            // call then goes on or gets an answer.
            let released = detach(deps, &call.clone(), async move {
                let took = store::swap(&task, &held, &call).await;
                let _ = tell.send(took.clone());
                match took {
                    Ok(true) => {}
                    Ok(false) => return Ok(()),
                    Err(error) => {
                        // The person is asked again, and then finds it held.
                        give_back(&task, &held, &call).await;
                        return Err(error);
                    }
                }
                // Again: what was allowed when it was asked may not be now.
                if let Some(reason) = refused(&task, &chat, &call, &arguments).await {
                    return settle(&task, &call, Answer::Denied { reason }).await;
                }
                check(&task, &chat, &call, arguments, Some(&by), &once, lock).await
            });
            let lost = |_| HarnessError::Internal("the release of a held call was lost".into());
            if !taken.await.map_err(lost)?? {
                return resolved(false);
            }
            let _ = tokio::time::timeout(RELEASE_WAIT, released).await;
            resolved(true)
        }
        other => Err(HarnessError::InvalidRequest(format!(
            "unknown resolve action `{other}`"
        ))),
    }
}

/// What a resolver answers in the function's place: a denial, or a result.
fn delivered(req: &FunctionResolveRequest, limit: usize) -> Answer {
    let data = ResultData {
        content: req.content.clone().unwrap_or_default(),
        is_error: req.is_error.unwrap_or(false),
        details: req.details.clone().unwrap_or(Value::Null),
    };
    // Read before the cap, which would take the status away.
    if data.details["status"] == "denied" {
        let reason = text_of(data);
        return Answer::Denied { reason };
    }
    done(call::cap_result(data, limit))
}
