//! The probe action of INT-070 ([`crate::fixtures::ACP_SIDE_CHAT_ACTION`]).

use anyhow::{Context, ensure};
use serde_json::{Value, json};

use super::completion::wait_until_terminal;
use crate::acp_agent::{HARNESS, answer};
use crate::deadline::Deadline;
use crate::discovery;
use crate::runtime::{RunError, RunErrorKind, RunPhase};
use crate::services::RunServices;

pub(super) async fn run(
    services: &RunServices,
    payload: &Value,
    deadline: Deadline,
) -> Result<(), RunError> {
    let message = payload["message"].as_str().unwrap_or_default();
    let side_message = payload["side_message"].as_str().unwrap_or_default();
    side_chat(services, message, side_message, deadline)
        .await
        .map_err(|error| {
            RunError::with_source(
                RunPhase::Await,
                RunErrorKind::Contract,
                "a side chat with the ACP agent",
                error,
            )
        })
}

async fn side_chat(
    services: &RunServices,
    message: &str,
    side_message: &str,
    deadline: Deadline,
) -> anyhow::Result<()> {
    let call = async |function: &str, payload: Value| {
        let answer = services
            .client()
            .call_until_deadline(function, payload, deadline)
            .await;
        answer.map_err(|error| anyhow::anyhow!("{function}: {error}"))
    };
    let turn = |suffix: &str| format!("{HARNESS}::harness::{suffix}");
    let (fork, set, get) = (turn("fork"), turn("options::set"), turn("options::get"));
    discovery::wait_for_functions(services.client(), &[&fork, &set, &get], deadline).await?;

    let send = json!({ "harness": HARNESS, "message": message });
    let main = id_of(&call("harness::send", send).await?)?;
    let done = wait_until_terminal(services, &main, deadline).await;
    ended(done)?;
    let before = texts(&call("session::messages", json!({ "session_id": main })).await?);
    let reply = before.last().cloned().unwrap_or_default();
    ensure!(
        reply.starts_with(&answer("default", "")) && reply.contains(message),
        "the agent got something else in the conversation: {before:?}"
    );

    let pick = json!({ "session_id": main, "id": "mode", "value": "auto" });
    call(&set, pick).await?;
    let opened = call("harness::side-chat::open", json!({ "session_id": main })).await?;
    let side = id_of(&opened)?;
    ensure!(
        opened["meta"]["harness"] == HARNESS
            && opened["meta"]["metadata"]["side_chat_of"] == main.as_str(),
        "not a side chat in the same agent: {opened}"
    );
    let options = call(&get, json!({ "session_id": side })).await?;
    ensure!(
        options["options"][0]["value"] == "auto",
        "the side chat did not take the mode along: {options}"
    );

    let send = json!({ "session_id": side, "message": side_message });
    call("harness::send", send).await?;
    let done = wait_until_terminal(services, &side, deadline).await;
    ended(done)?;
    let after = texts(&call("session::messages", json!({ "session_id": side })).await?);
    let got = after.last().cloned().unwrap_or_default();
    ensure!(
        got.starts_with(&answer("auto", "")),
        "the agent ran the side chat in another mode: {got}"
    );
    // Its own process: all it knows of the conversation is in this prompt.
    for part in [message, &reply, side_message] {
        ensure!(got.contains(part), "the agent never got {part:?}: {got}");
    }
    let unchanged = texts(&call("session::messages", json!({ "session_id": main })).await?);
    ensure!(
        unchanged == before,
        "the side chat wrote into the conversation: {unchanged:?}"
    );
    Ok(())
}

fn id_of(answer: &Value) -> anyhow::Result<String> {
    let id = answer["session_id"].as_str().map(str::to_string);
    id.with_context(|| format!("no session_id: {answer}"))
}

fn ended(status: Result<Value, String>) -> anyhow::Result<()> {
    let status = status.map_err(anyhow::Error::msg)?;
    ensure!(
        status["status"] == "completed",
        "the turn did not complete: {status}"
    );
    Ok(())
}

/// What the person and the agent said, in order.
fn texts(messages: &Value) -> Vec<String> {
    let entries = messages["messages"].as_array().into_iter().flatten();
    entries
        .filter(|entry| {
            matches!(
                entry["message"]["role"].as_str(),
                Some("user" | "assistant")
            )
        })
        .map(|entry| crate::evidence_data::message_text(&entry["message"]))
        .collect()
}
