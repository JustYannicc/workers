//! A goal between two Codex turns.
use super::goals::{command, goal};
use super::*;
use crate::host::{FunctionDef, Handler, Registration};
use std::sync::Mutex;

struct Gate(Mutex<Value>);

#[async_trait::async_trait]
impl Host for Gate {
    fn register(&self, _: &FunctionDef, _: Handler) -> Box<dyn Registration> {
        unreachable!()
    }

    async fn call(&self, method: &str, params: Value, _: u64) -> Result<Value, String> {
        assert_eq!(method, "approval::get-settings");
        assert_eq!(params["session_id"], "s1");
        let mode = self.0.lock().unwrap().clone();
        Ok(json!({"settings":{"mode":mode}}))
    }
}

impl Lab {
    async fn boundary(&mut self) {
        self.codex_ends("a").await;
        self.pause_goal().await;
        loop {
            if let Inbound::State { state, .. } = self.next().await {
                assert_eq!(state["state"], "running");
                break;
            }
        }
    }

    async fn continued(&mut self) -> Vec<Value> {
        self.tell("thread/goal/updated", THREAD, goal("paused"))
            .await;
        let script = [
            ("thread/settings/update", json!({})),
            ("thread/goal/set", goal("active")),
        ];
        let told = Lab::answers(&mut self.codex, &script).await;
        assert_eq!(told[1]["status"], "active");
        assert!(told[1].get("objective").is_none());
        told
    }
}

#[tokio::test(start_paused = true)]
async fn the_gap_is_busy_and_stop_there_never_resumes_the_goal() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.boundary().await;
    tokio::time::advance(STILL_ASLEEP).await;
    assert!(
        matches!(lab.next().await, Inbound::State { state, .. } if state["state"] == "running")
    );
    lab.stop_goal();
    Lab::answers(
        &mut lab.codex,
        &[("thread/backgroundTerminals/clean", json!({}))],
    )
    .await;
    lab.tell("thread/goal/updated", THREAD, goal("paused"))
        .await;
    let (seen, idle) = lab.until_idle().await;
    assert_eq!(idle["stopReason"], "cancelled");
    assert!(said(&seen).contains("paused"));
    // Even a start that crossed the pause is interrupted.
    lab.tell("turn/started", THREAD, json!({"turn":{"id":"late"}}))
        .await;
    let script = [
        ("turn/interrupt", json!({})),
        ("thread/backgroundTerminals/clean", json!({})),
    ];
    let told = Lab::answers(&mut lab.codex, &script).await;
    assert_eq!(told[0]["turnId"], "late");
}

#[tokio::test]
async fn the_next_turn_uses_a_stricter_mode_and_an_unreadable_one_leaves_the_goal_paused() {
    for mode in [json!("manual"), Value::Null] {
        let gate = Arc::new(Gate(Mutex::new(json!("full"))));
        let (mut lab, _) =
            Lab::open_on(Lab::with(Some(gate.clone())), Some(json!({"data":[]}))).await;
        let pick = json!({"sessionId": THREAD, "configId":"mode", "value":"agent-full-access","type":"id"});
        lab.ask("session/set_config_option", pick, &[])
            .await
            .0
            .unwrap();
        let mut sent = command("/goal count");
        sent["_iii"]["follow"] = json!(true);
        let script = [
            ("thread/settings/update", json!({})),
            ("thread/goal/set", goal("active")),
        ];
        let (ok, told) = lab.ask("session/prompt", sent, &script).await;
        ok.unwrap();
        assert_eq!(told[0]["sandboxPolicy"]["type"], "dangerFullAccess");
        lab.next().await;
        lab.codex_starts("a").await;
        *gate.0.lock().unwrap() = mode.clone();
        lab.boundary().await;
        if mode.is_null() {
            lab.tell("thread/goal/updated", THREAD, goal("paused"))
                .await;
            let answer = said(&lab.until_idle().await.0);
            assert!(
                answer.contains("paused") && answer.contains("permission mode"),
                "{answer}"
            );
        } else {
            let told = lab.continued().await;
            assert_eq!(told[0]["sandboxPolicy"]["type"], "workspaceWrite");
            assert_eq!(told[0]["approvalsReviewer"], "user");
            lab.codex_starts("b").await;
            lab.tell("thread/goal/updated", THREAD, goal("complete"))
                .await;
            lab.codex_ends("b").await;
            let (seen, idle) = lab.until_idle().await;
            assert!(said(&seen).contains("Goal complete"));
            assert_eq!(idle["stopReason"], "end_turn");
        }
    }
}

#[tokio::test]
async fn a_message_in_the_gap_waits_for_the_next_turn_and_its_receipt() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    let (ok, first) = lab.steer(message(&["slowly"]), recorded_as).await;
    ok.unwrap();
    assert_eq!(first["expectedTurnId"], "a");
    lab.boundary().await;
    let rpc = lab.rpc.clone();
    let prompt = rpc.request("session/prompt", message(&["faster"]));
    let (taken, ()) = tokio::join!(prompt, async {
        lab.continued().await;
        lab.codex_starts("b").await;
        let told = Lab::answers(&mut lab.codex, &[("turn/steer", json!({}))]).await;
        assert_eq!(told[0]["input"], json!([as_text("faster")]));
        assert_eq!(told[0]["expectedTurnId"], "b");
        lab.codex
            .send(recorded_as(
                told[0]["clientUserMessageId"].as_str().unwrap(),
            ))
            .await;
    });
    taken.unwrap();
    lab.tell("thread/goal/cleared", THREAD, json!({})).await;
    lab.codex_ends("b").await;
    assert!(said(&lab.until_idle().await.0).contains("cleared"));
}

#[tokio::test]
async fn stop_while_codex_takes_the_mode_prevents_a_resume() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.boundary().await;
    lab.tell("thread/goal/updated", THREAD, goal("paused"))
        .await;
    let settings = lab.codex.next().await;
    assert_eq!(settings["method"], "thread/settings/update");
    lab.stop_goal();
    Lab::answers(
        &mut lab.codex,
        &[("thread/backgroundTerminals/clean", json!({}))],
    )
    .await;
    assert_eq!(lab.until_idle().await.1["stopReason"], "cancelled");
}

#[tokio::test]
async fn stop_during_the_first_settings_change_keeps_the_goal_from_starting() {
    let (mut lab, _) = Lab::open().await;
    let rpc = lab.rpc.clone();
    let prompt = rpc.request("session/prompt", command("/goal count"));
    let (answer, ()) = tokio::join!(prompt, async {
        assert_eq!(lab.codex.next().await["method"], "thread/settings/update");
        lab.stop_goal();
        Lab::answers(
            &mut lab.codex,
            &[("thread/backgroundTerminals/clean", json!({}))],
        )
        .await;
    });
    assert!(matches!(
        answer,
        Err(RpcError::Remote {
            code: CANCELLED,
            ..
        })
    ));
}

#[tokio::test]
async fn stop_that_crosses_the_pause_answer_cannot_be_overtaken_by_a_resume() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.codex_ends("a").await;
    let pause = lab.codex.next().await;
    assert_eq!(pause["params"]["status"], "paused");
    lab.stop_goal();
    // Give the ACP writer time to hand the cancellation to the bridge.
    tokio::task::yield_now().await;
    lab.tell("thread/goal/updated", THREAD, goal("paused"))
        .await;
    lab.codex
        .send(json!({"id":pause["id"], "result":goal("paused")}))
        .await;
    Lab::answers(
        &mut lab.codex,
        &[("thread/backgroundTerminals/clean", json!({}))],
    )
    .await;
    assert_eq!(lab.until_idle().await.1["stopReason"], "cancelled");
}

#[tokio::test]
async fn a_failed_mode_change_never_starts_a_waiting_message_in_the_old_mode() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.boundary().await;
    let rpc = lab.rpc.clone();
    let mut sent = message(&["faster"]);
    sent["_iiiGoalSteer"] = json!(true);
    let prompt = tokio::time::timeout(SOON, rpc.request("session/prompt", sent));
    let (taken, ()) = tokio::join!(prompt, async {
        lab.tell("thread/goal/updated", THREAD, goal("paused"))
            .await;
        let settings = lab.codex.next().await;
        assert_eq!(settings["method"], "thread/settings/update");
        let error = json!({"code":-32600,"message":"not allowed"});
        lab.codex
            .send(json!({"id":settings["id"],"error":error}))
            .await;
    });
    assert!(taken.unwrap().is_err());
    assert!(said(&lab.until_idle().await.0).contains("not allowed"));
}

#[tokio::test]
async fn a_pause_or_clear_during_the_mode_check_never_restarts_codex() {
    for words in ["/goal pause", "/goal clear"] {
        let (mut lab, _) = Lab::open().await;
        lab.activate("/goal count").await;
        lab.codex_starts("a").await;
        lab.boundary().await;
        lab.tell("thread/goal/updated", THREAD, goal("paused"))
            .await;
        assert_eq!(lab.codex.next().await["method"], "thread/settings/update");
        let script = [("thread/goal/clear", json!({"cleared":true}))];
        let clear = words == "/goal clear";
        lab.prompt(words, if clear { &script } else { &[] })
            .await
            .0
            .unwrap();
        let (seen, idle) = lab.until_idle().await;
        assert_eq!(idle["stopReason"], "end_turn");
        assert!(said(&seen).contains(if clear { "cleared" } else { "paused" }));
    }
}

#[tokio::test]
async fn the_goal_is_active_in_the_chat_while_codex_is_paused_for_a_mode_check() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.boundary().await;
    lab.prompt("/goal", &[("thread/goal/get", goal("paused"))])
        .await
        .0
        .unwrap();
    lab.continued().await;
    lab.tell("turn/started", THREAD, json!({"turn":{"id":"b"}}))
        .await;
    lab.tell("thread/goal/updated", THREAD, goal("complete"))
        .await;
    lab.codex_ends("b").await;
    let answer = said(&lab.until_idle().await.0);
    assert!(
        answer.contains("Goal active. Count to three (12 tokens, 5 s)"),
        "{answer}"
    );
    assert!(!answer.contains("paused"), "{answer}");
    assert!(answer.contains("Goal complete."), "{answer}");
}
