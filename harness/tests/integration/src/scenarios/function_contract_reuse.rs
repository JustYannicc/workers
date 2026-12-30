//! INT-025 — unchanged function contracts reuse a retained full result.

use serde_json::{Value, json};

use super::ScenarioDriver;
use super::dsl::{
    ControlledFunction, Generation, Message, Model, Request, Response, Scenario, Send, TODO,
};
use crate::evidence_data::message_text;
use crate::fixtures::ScenarioFixture;

const INFO: &str = "engine::functions::info";
const DESCRIPTION: &str = "Record one integration fixture value.";

fn request_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "value": { "type": "string" } },
        "required": ["value"]
    })
}

pub(super) fn scenario() -> ScenarioFixture {
    const ID: &str = "INT-025";
    const MESSAGE: &str = "Fetch the recorder contract twice.";

    let model = Model::scripted("fixture-model");
    let record = ControlledFunction::new("{{run_id}}::record", DESCRIPTION)
        .request_schema(request_schema())
        .returns_text("recorded");
    let info_arguments = json!({ "function_id": "{{run_id}}::record" });

    Scenario::new(
        ID,
        "function-contract-reuse",
        "A repeated contract lookup still invokes the engine and retains details, but sends the model an unchanged marker while the exact first result remains in context.",
        ScenarioDriver::Direct,
        model.clone(),
    )
    .send(
        Send::message(MESSAGE)
            .allow_function(&record)
            .allow_id(INFO),
    )
    .function(record.clone())
    .generation(
        Generation::new(1)
            .expect(
                Request::new()
                    .turn_request_step(0)
                    .system_prompt_sha256("{{system_prompt_sha256}}")
                    .messages_exact([Message::user(MESSAGE)])
                    .tools_exact_after_controls([TODO], [record.tool()]),
            )
            .respond(Response::function_call_raw(
                "call-info-1",
                INFO,
                info_arguments.clone(),
                8,
                4,
            )),
    )
    .generation(
        Generation::new(2)
            .expect(
                Request::new()
                    .turn_request_step(1)
                    .system_prompt_sha256("{{system_prompt_sha256}}")
                    .messages_subset([
                        json!({ "role": "user" }),
                        json!({ "role": "assistant", "content": [{
                            "type": "function_call", "id": "call-info-1", "function_id": INFO
                        }] }),
                        json!({
                            "role": "function_result",
                            "function_call_id": "call-info-1",
                            "function_id": INFO,
                            "is_error": false,
                            "content": [{ "type": "text" }],
                            "details": {
                                "function_id": "{{run_id}}::record",
                                "response_schema": {}
                            }
                        }),
                    ])
                    .tools_exact_after_controls([TODO], [record.tool()]),
            )
            .respond(Response::function_call_raw(
                "call-info-2",
                INFO,
                info_arguments,
                8,
                4,
            )),
    )
    .generation(
        Generation::new(3)
            .expect(
                Request::new()
                    .turn_request_step(2)
                    .system_prompt_sha256("{{system_prompt_sha256}}")
                    .messages_subset([
                        json!({ "role": "user" }),
                        json!({ "role": "assistant" }),
                        json!({
                            "role": "function_result",
                            "function_call_id": "call-info-1",
                            "details": { "function_id": "{{run_id}}::record" }
                        }),
                        json!({ "role": "assistant", "content": [{
                            "type": "function_call", "id": "call-info-2", "function_id": INFO
                        }] }),
                        json!({
                            "role": "function_result",
                            "function_call_id": "call-info-2",
                            "function_id": INFO,
                            "is_error": false,
                            "content": [{
                                "type": "text",
                                "text": "{\"contract_status\":\"unchanged_in_context\",\"function_id\":\"{{run_id}}::record\",\"namespace\":\"default\",\"source_function_call_id\":\"call-info-1\"}"
                            }],
                            "details": { "function_id": "{{run_id}}::record" }
                        }),
                    ])
                    .tools_exact_after_controls([TODO], [record.tool()]),
            )
            .respond(Response::text("contract reused", 8, 2)),
    )
    .verify(|run| {
        run.expect_assistant_texts(["contract reused"])?;
        expect_full_contract(
            &first_info_text(&run.router_evidence)?,
            &format!("{}::record", run.run_id),
        )?;
        let info_calls = run.spans_named("call engine::functions::info");
        anyhow::ensure!(
            info_calls.len() == 2,
            "engine::functions::info ran {} times, expected 2",
            info_calls.len()
        );
        run.expect_target_calls(0)?;
        run.expect_no_duplicate_messages()
    })
    .build()
}

/// The first lookup's result as the model read it, in its second request.
fn first_info_text(router_evidence: &Value) -> anyhow::Result<String> {
    router_evidence
        .pointer("/calls/1/request/messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|message| message["function_call_id"] == "call-info-1")
        .map(message_text)
        .ok_or_else(|| anyhow::anyhow!("the second request has no result of call-info-1"))
}

/// The model reads all it needs to call the function, and not the response
/// schema or the registry's bookkeeping, which stay in `details`. Other fields
/// pass: which ones the engine answers with differs between its versions.
fn expect_full_contract(text: &str, function_id: &str) -> anyhow::Result<()> {
    let contract: Value = serde_json::from_str(text)
        .map_err(|error| anyhow::anyhow!("the first contract is no JSON ({error}): {text}"))?;
    for (field, expected) in [
        ("function_id", json!(function_id)),
        ("namespace", json!("default")),
        ("description", json!(DESCRIPTION)),
        ("request_schema", request_schema()),
    ] {
        anyhow::ensure!(
            contract[field] == expected,
            "the model read {field} {}, expected {expected}",
            contract[field]
        );
    }
    for field in ["response_schema", "worker_name", "observer_count"] {
        anyhow::ensure!(
            contract.get(field).is_none(),
            "the model read {field}, which belongs in details only: {text}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> Value {
        json!({
            "function_id": "run::record",
            "namespace": "default",
            "description": DESCRIPTION,
            "request_schema": request_schema()
        })
    }

    #[test]
    fn a_contract_may_carry_fields_this_scenario_does_not_know() {
        let mut contract = contract();
        expect_full_contract(&contract.to_string(), "run::record").unwrap();
        // iii 0.29 answers with this one, 0.28 doesn't.
        contract["sealed"] = json!(false);
        expect_full_contract(&contract.to_string(), "run::record").unwrap();
    }

    #[test]
    fn a_contract_is_refused_without_a_field_a_call_needs_or_with_one_for_details() {
        for field in ["function_id", "namespace", "description", "request_schema"] {
            let mut contract = contract();
            contract.as_object_mut().unwrap().remove(field);
            let error = expect_full_contract(&contract.to_string(), "run::record").unwrap_err();
            assert!(error.to_string().contains(field), "{error}");
        }
        for field in ["response_schema", "worker_name", "observer_count"] {
            let mut contract = contract();
            contract[field] = json!(0);
            let error = expect_full_contract(&contract.to_string(), "run::record").unwrap_err();
            assert!(error.to_string().contains(field), "{error}");
        }
    }

    #[test]
    fn fixture_requires_full_then_marker_provider_visible_results() {
        let fixture = scenario();
        fixture.validate().unwrap();
        let first_gate =
            serde_json::to_string(&fixture.script.generations[1].match_.messages).unwrap();
        assert!(first_gate.contains("\"content\""), "{first_gate}");
        assert!(first_gate.contains("function_result"), "{first_gate}");

        let gate = serde_json::to_string(&fixture.script.generations[2].match_.messages).unwrap();
        assert!(gate.contains("call-info-2"), "{gate}");
        assert!(gate.contains("unchanged_in_context"), "{gate}");
        assert!(gate.contains("call-info-1"), "{gate}");
    }
}
