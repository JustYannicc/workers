use serde_json::{Map, Value, json};

use crate::client::DEFAULT_CALL_TIMEOUT_MS;
use crate::deadline::Deadline;
use crate::fixtures::OtherHarnessStep;
use crate::runtime::{RunError, RunErrorKind, RunPhase};
use crate::services::RunServices;
use crate::stand_in_harness::StandInHarness;

use super::super::runner::ScenarioRunner;
use super::super::state::ActiveTurn;
use super::completion::observe_probe_action;

impl ScenarioRunner<'_> {
    /// Take the steps in order. The answers are the run's control evidence, by
    /// label, with every turn each stand-in was given under `turns`.
    pub(super) async fn run_other_harness_steps(
        &self,
        services: &RunServices,
        active: &ActiveTurn,
        steps: &[OtherHarnessStep],
    ) -> Result<(Value, Vec<String>), RunError> {
        let deadline = active.deadline;
        let mut control = Map::new();
        let names = crate::expand::Placeholders::new(&self.run_id, &self.session_id);
        for step in steps {
            let answer = take_step(services, step, &names, deadline)
                .await
                .map_err(|error| {
                    RunError::with_source(
                        RunPhase::Intervene,
                        RunErrorKind::Contract,
                        format!("other-harness step {step:?}"),
                        error,
                    )
                })?;
            if let Some((label, answer)) = answer {
                control.insert(label.clone(), answer);
            }
        }
        let turns = services
            .probe()
            .stand_in_harnesses()
            .iter()
            .map(|stand_in| (stand_in.id().to_string(), Value::Array(stand_in.turns())))
            .collect::<Map<_, _>>();
        control.insert("turns".to_string(), Value::Object(turns));
        Ok((Value::Object(control), vec![self.session_id.clone()]))
    }
}

async fn take_step<'a>(
    services: &RunServices,
    step: &'a OtherHarnessStep,
    names: &crate::expand::Placeholders,
    deadline: Deadline,
) -> anyhow::Result<Option<(&'a String, Value)>> {
    match step {
        OtherHarnessStep::Call {
            label,
            function_id,
            payload,
        } => {
            let answer = call(services, function_id, payload.clone(), deadline).await?;
            Ok(Some((label, answer)))
        }
        OtherHarnessStep::Observe {
            function_id,
            args,
            target,
        } => {
            let mut observer =
                json!({ "function_id": function_id, "args": args, "target": target });
            names.expand_value(&mut observer)?;
            observe_probe_action(services, &observer, deadline).await?;
            Ok(None)
        }
        OtherHarnessStep::ReportCall {
            label,
            harness,
            call,
        } => {
            let answer = stand_in(services, harness)?
                .report_call(call, deadline)
                .await?;
            Ok(Some((label, answer)))
        }
        OtherHarnessStep::TurnEnds { harness, reply } => {
            stand_in(services, harness)?
                .end_turn(reply, deadline)
                .await?;
            Ok(None)
        }
    }
}

fn stand_in(services: &RunServices, id: &str) -> anyhow::Result<StandInHarness> {
    services
        .probe()
        .stand_in_harnesses()
        .into_iter()
        .find(|stand_in| stand_in.id() == id)
        .ok_or_else(|| anyhow::anyhow!("no stand-in harness {id}"))
}

async fn call(
    services: &RunServices,
    function_id: &str,
    payload: Value,
    deadline: Deadline,
) -> anyhow::Result<Value> {
    services
        .client()
        .call_with_deadline(function_id, payload, deadline, DEFAULT_CALL_TIMEOUT_MS)
        .await
        .map_err(anyhow::Error::msg)
}
