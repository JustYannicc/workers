//! INT-067 — a fork is merged back into its chat, twice.
//!
//! After the chat's turn the probe forks it at the reply (`session::fork`),
//! writes a message into the fork and merges it back (`harness::merge-fork`),
//! writes another and merges again, and merges once more with nothing new.
//! Each merge leaves one `fork-merged` notice with what came since the one
//! before, the last one is refused, and the chat's next turn reads both
//! notices before its new message.

use serde_json::{Value, json};

use super::ScenarioDriver;
use super::dsl::{Generation, Message, Model, Request, Response, Scenario, Send};
use crate::evidence_data::message_text;
use crate::fixtures::{MERGE_FORK_ACTION, ScenarioFixture};

const ID: &str = "INT-067";
const FIRST_MESSAGE: &str = "Which cookie flags does the login need?";
const FIRST_TEXT: &str = "HttpOnly and Secure.";
const ADDED: [&str; 2] = [
    "Safari also wants SameSite set to Lax.",
    "The admin login needs SameSite set to Strict.",
];
const SECOND_MESSAGE: &str = "So what do we set?";
const SECOND_TEXT: &str = "Lax for the login and Strict for the admin login.";

pub(super) fn scenario() -> ScenarioFixture {
    let model = Model::scripted("fixture-model");

    Scenario::new(
        ID,
        "merge-fork",
        "A fork merged back twice leaves two notices in its source, each with what the fork added \
         since the last merge; a third merge is refused, and the source's next turn reads both.",
        ScenarioDriver::Direct,
        model.clone(),
    )
    .send(
        Send::message(FIRST_MESSAGE)
            .idempotency_key("{{run_id}}:integration-067")
            .without_functions(),
    )
    .terminal_turns(2)
    // A merge starts no turn.
    .expect_traces(2)
    .probe_after_matching(
        1,
        MERGE_FORK_ACTION,
        json!({ "added": ADDED }),
        json!([
            { "messages": 1, "omitted": 0 },
            { "messages": 1, "omitted": 0 },
            { "refused": "nothing_new" },
        ]),
    )
    .probe_after(
        1,
        "harness::send",
        json!({
            "session_id": "{{session_id}}",
            "message": SECOND_MESSAGE,
            "idempotency_key": "{{run_id}}:integration-067-b"
        }),
    )
    .generation(
        Generation::new(1)
            .expect(
                Request::new()
                    .turn_request_step(0)
                    .system_prompt_sha256("{{system_prompt_sha256}}")
                    .messages_exact([Message::user(FIRST_MESSAGE)])
                    .without_tools(),
            )
            .respond(Response::text(FIRST_TEXT, 12, 4)),
    )
    .generation(
        Generation::new(2)
            .expect(
                Request::new()
                    .turn_request_step(0)
                    .system_prompt_sha256("{{system_prompt_sha256}}")
                    .messages_subset([Message::user(FIRST_MESSAGE), json!({ "role": "assistant" })])
                    .without_tools(),
            )
            .respond(Response::text(SECOND_TEXT, 60, 12)),
    )
    .verify(|run| {
        run.expect_assistant_texts([FIRST_TEXT, SECOND_TEXT])?;
        run.expect_message_counts(2, 2, 0)?;
        let notices: Vec<&Value> = run
            .transcript
            .iter()
            .map(|item| &item["custom"]["data"])
            .filter(|data| data["kind"] == "fork-merged")
            .collect();
        anyhow::ensure!(
            notices.len() == 2,
            "the source holds {} merged forks, expected 2: {notices:?}",
            notices.len()
        );
        for (at, notice) in notices.iter().enumerate() {
            let text = notice["text"].as_str().unwrap_or_default();
            anyhow::ensure!(
                text.contains(ADDED[at])
                    && !text.contains(ADDED[1 - at])
                    && !text.contains(FIRST_MESSAGE),
                "merge {at} does not hold just what was new: {text}"
            );
        }
        anyhow::ensure!(
            notices[0]["fork"]["session_id"] == notices[1]["fork"]["session_id"]
                && notices[0]["through_entry_id"] != notices[1]["through_entry_id"],
            "the merges are not two steps of one fork: {notices:?}"
        );
        let request = run.router_evidence["calls"]
            .as_array()
            .and_then(|calls| calls.last())
            .map(|call| &call["request"]["messages"])
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow::anyhow!("no router request for the second turn"))?;
        let read = request
            .iter()
            .map(message_text)
            .collect::<Vec<_>>()
            .join("\n");
        let places: Vec<Option<usize>> = [FIRST_TEXT, ADDED[0], ADDED[1], SECOND_MESSAGE]
            .iter()
            .map(|text| read.find(text))
            .collect();
        anyhow::ensure!(
            places.iter().all(Option::is_some) && places.is_sorted(),
            "the second turn does not read both merges before its message: {read}"
        );
        run.expect_no_duplicate_messages()
    })
    .build()
}
