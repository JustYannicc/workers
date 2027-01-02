//! A stand-in for a worker that runs another harness's agent (`claude-code`,
//! an ACP agent): its own engine connection, and the functions the harness
//! routes such a chat's turns to. It takes every turn at once and works on it
//! until the scenario ends it.

use std::sync::{Arc, Mutex};

use iii_sdk::RegisterFunction;
use iii_sdk::errors::Error;
use serde_json::{Value, json};

use crate::client::{Client, DEFAULT_CALL_TIMEOUT_MS};
use crate::deadline::Deadline;
use crate::types::trace::strip_engine_fields;

#[derive(Clone)]
pub(crate) struct StandInHarness {
    id: &'static str,
    client: Client,
    /// Every turn the harness handed over, in arrival order.
    turns: Arc<Mutex<Vec<Value>>>,
}

impl StandInHarness {
    pub(crate) fn start(ws_url: &str, id: &'static str) -> Self {
        let stand_in = Self {
            id,
            client: Client::connect(ws_url, id),
            turns: Arc::new(Mutex::new(Vec::new())),
        };
        stand_in.answer("describe", description(id));
        stand_in.take_turns();
        stand_in
    }

    pub(crate) fn id(&self) -> &'static str {
        self.id
    }

    /// The function a turn is handed to, registered last.
    pub(crate) fn turn_function(id: &str) -> String {
        format!("{id}::harness::turn")
    }

    fn answer(&self, name: &str, response: Value) {
        self.client.inner().register_function(
            format!("{}::harness::{name}", self.id),
            RegisterFunction::new_async(move |_payload: Value| {
                let response = response.clone();
                async move { Ok::<Value, Error>(response) }
            })
            .description("Integration stand-in for another harness: a fixed answer.")
            .metadata(json!({ "internal": true })),
        );
    }

    fn take_turns(&self) {
        let turns = Arc::clone(&self.turns);
        self.client.inner().register_function(
            Self::turn_function(self.id),
            RegisterFunction::new_async(move |mut turn: Value| {
                let turns = Arc::clone(&turns);
                async move {
                    strip_engine_fields(&mut turn);
                    turns
                        .lock()
                        .map_err(|_| Error::Handler("integration/turns_lock_poisoned".into()))?
                        .push(turn);
                    Ok::<Value, Error>(json!({ "accepted": true }))
                }
            })
            .description("Integration stand-in for another harness: takes a turn.")
            .metadata(json!({ "internal": true })),
        );
    }

    pub(crate) fn turns(&self) -> Vec<Value> {
        self.turns
            .lock()
            .map(|turns| turns.clone())
            .unwrap_or_default()
    }

    /// Ends the latest turn as its worker does: writes the agent's reply,
    /// then reports the end. The harness answers the report once it has
    /// started what waited behind the turn, if anything did.
    pub(crate) async fn end_turn(&self, reply: &str, deadline: Deadline) -> anyhow::Result<()> {
        let turn = self
            .turns()
            .pop()
            .ok_or_else(|| anyhow::anyhow!("{} was given no turn to end", self.id))?;
        let turn_id = turn["turn_id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("a turn without turn_id: {turn}"))?;
        let session_id = &turn["session_id"];
        self.call(
            "session::append",
            json!({
                "session_id": session_id,
                "entry_id": format!("e_{turn_id}_1_assistant"),
                "origin": { "turn_id": turn_id },
                "message": {
                    "role": "assistant",
                    "content": [{ "type": "text", "text": reply }],
                    "stop_reason": "end",
                    "model": format!("{}-model", self.id),
                    "provider": self.id,
                    "timestamp": 1,
                },
            }),
            deadline,
        )
        .await?;
        let report = json!({
            "session_id": session_id,
            "turn_id": turn_id,
            "kind": "completed",
            "status": "completed",
        });
        let answer = self.call("harness::turn::report", report, deadline).await?;
        anyhow::ensure!(
            answer["ok"] == true,
            "{} ended a turn that was not running: {answer}",
            self.id
        );
        Ok(())
    }

    /// Reports the `call` its agent is about to make in the latest turn, as
    /// its worker does, and answers what the harness says to it.
    pub(crate) async fn report_call(
        &self,
        call: &Value,
        deadline: Deadline,
    ) -> anyhow::Result<Value> {
        let turn = self
            .turns()
            .pop()
            .ok_or_else(|| anyhow::anyhow!("{} was given no turn to report from", self.id))?;
        self.call(
            "harness::hook::report",
            json!({
                "session_id": turn["session_id"],
                "moment": "call_starting",
                "call": call,
            }),
            deadline,
        )
        .await
    }

    async fn call(
        &self,
        function_id: &str,
        payload: Value,
        deadline: Deadline,
    ) -> anyhow::Result<Value> {
        self.client
            .call_with_deadline(function_id, payload, deadline, DEFAULT_CALL_TIMEOUT_MS)
            .await
            .map_err(anyhow::Error::msg)
    }

    pub(crate) async fn shutdown(&self) {
        self.client.shutdown().await;
    }
}

fn description(id: &str) -> Value {
    json!({
        "id": id,
        "name": id,
        "worker": id,
        "description": "Integration stand-in",
        "state": "ready",
        "hooks": { "pre_call": { "can": ["deny"] } },
    })
}
