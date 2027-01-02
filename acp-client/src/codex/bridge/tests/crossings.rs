//! Codex can start a turn before it reads the pause sent at the last one's end.
use super::goals::goal;
use super::*;

impl Lab {
    async fn counting() -> Self {
        let (mut lab, _) = Lab::open().await;
        lab.activate("/goal count").await;
        lab.codex_starts("a").await;
        lab
    }

    async fn crossing(&mut self, id: &str, before_answer: bool) {
        let pause = if before_answer {
            let pause = self.codex.next().await;
            assert_eq!(pause["method"], "thread/goal/set");
            assert_eq!(pause["params"]["status"], "paused");
            Some(pause)
        } else {
            None
        };
        self.tell("turn/started", THREAD, json!({"turn":{"id":id}}))
            .await;
        if let Some(pause) = pause {
            self.codex
                .send(json!({"id":pause["id"],"result":goal("paused")}))
                .await;
        }
        let script = [
            ("turn/interrupt", json!({})),
            ("thread/backgroundTerminals/clean", json!({})),
        ];
        let told = Lab::answers(&mut self.codex, &script).await;
        assert_eq!(told[0]["turnId"], id);
        let item = json!({"type":"userMessage","id":"empty","content":[]});
        self.tell("item/started", THREAD, json!({"turnId":id,"item":item}))
            .await;
    }

    async fn interrupted(&mut self, id: &str) {
        let turn = json!({"id":id,"status":"interrupted"});
        self.tell("turn/completed", THREAD, json!({"turn":turn}))
            .await;
    }

    async fn paused(&mut self) {
        self.tell("thread/goal/updated", THREAD, goal("paused"))
            .await;
    }

    /// A later notification reaches the chat with no idle, item or message
    /// before it. A premature settings request would hold it up.
    async fn still_counting(&mut self) {
        self.tell(
            "thread/name/updated",
            THREAD,
            json!({"threadName":"counting"}),
        )
        .await;
        loop {
            match self.next().await {
                Inbound::State { state, .. } => assert_eq!(state["state"], "running"),
                Inbound::Notification { params, .. } => {
                    assert_eq!(params["update"]["title"], "counting", "{params}");
                    break;
                }
                other => panic!("unexpected update {other:?}"),
            }
        }
    }

    async fn go_on(&mut self) {
        let script = [
            ("thread/settings/update", json!({})),
            ("thread/goal/set", goal("active")),
        ];
        let told = Lab::answers(&mut self.codex, &script).await;
        assert_eq!(told[0]["sandboxPolicy"]["type"], "workspaceWrite");
        assert_eq!(told[1]["status"], "active");
        assert!(told[1].get("objective").is_none());
    }
}

#[tokio::test]
async fn a_turn_that_crosses_the_pause_waits_for_both_its_end_and_the_pause_notification() {
    for before_answer in [false, true] {
        for end_first in [false, true] {
            let mut lab = Lab::counting().await;
            lab.codex_ends("a").await;
            if !before_answer {
                lab.pause_goal().await;
            }
            lab.crossing("early", before_answer).await;
            if end_first {
                lab.interrupted("early").await;
                lab.still_counting().await;
                lab.paused().await;
            } else {
                lab.paused().await;
                lab.still_counting().await;
                lab.interrupted("early").await;
            }
            lab.go_on().await;
            lab.tell("turn/started", THREAD, json!({"turn":{"id":"b"}}))
                .await;
            lab.tell("thread/goal/updated", THREAD, goal("complete"))
                .await;
            lab.codex_ends("b").await;
            let (seen, idle) = lab.until_idle().await;
            assert_eq!(idle["stopReason"], "end_turn");
            assert_eq!(said(&seen), "Goal complete.");
        }
    }
}

#[tokio::test]
async fn stop_pause_and_clear_win_even_halfway_through_a_crossing() {
    for action in ["stop", "/goal pause", "/goal clear"] {
        for end_first in [false, true] {
            let mut lab = Lab::counting().await;
            lab.codex_ends("a").await;
            lab.crossing("early", true).await;
            if end_first {
                lab.interrupted("early").await;
            } else {
                lab.paused().await;
            }
            lab.still_counting().await;
            match action {
                "stop" => {
                    lab.stop_goal();
                    Lab::answers(
                        &mut lab.codex,
                        &[("thread/backgroundTerminals/clean", json!({}))],
                    )
                    .await;
                }
                "/goal pause" => lab.prompt(action, &[]).await.0.map(drop).unwrap(),
                _ => lab
                    .prompt(action, &[("thread/goal/clear", json!({"cleared":true}))])
                    .await
                    .0
                    .map(drop)
                    .unwrap(),
            }
            if end_first {
                lab.paused().await;
            } else {
                lab.interrupted("early").await;
            }
            let (seen, idle) = lab.until_idle().await;
            assert_eq!(
                idle["stopReason"],
                if action == "stop" {
                    "cancelled"
                } else {
                    "end_turn"
                }
            );
            assert!(said(&seen).contains(if action == "/goal clear" {
                "cleared"
            } else {
                "paused"
            }));
            lab.still_counting().await;
        }
    }
}

#[tokio::test]
async fn five_crossings_can_retry_and_the_sixth_pauses_until_the_person_resumes() {
    let mut lab = Lab::counting().await;
    for turn in ["a", "b"] {
        lab.codex_ends(turn).await;
        lab.pause_goal().await;
        for number in 1..=5 {
            let id = format!("{turn}-{number}");
            lab.crossing(&id, false).await;
            lab.interrupted(&id).await;
            lab.still_counting().await;
        }
        if turn == "a" {
            lab.paused().await;
            lab.go_on().await;
            lab.codex_starts("b").await;
        }
    }
    lab.crossing("sixth", false).await;
    lab.paused().await;
    lab.interrupted("sixth").await;
    let (seen, idle) = lab.until_idle().await;
    assert_eq!(idle["stopReason"], "end_turn");
    assert_eq!(
        said(&seen),
        "Goal paused: Codex kept starting before the chat's permission mode could be checked. Use `/goal resume` to try again."
    );
    lab.activate("/goal resume").await;
}

#[tokio::test]
async fn a_start_queued_during_the_settings_change_requires_another_check() {
    let mut lab = Lab::counting().await;
    lab.codex_ends("a").await;
    lab.pause_goal().await;
    lab.paused().await;
    let start = json!({"method":"turn/started","params":{"threadId":THREAD,"turn":{"id":"early"}}});
    Lab::answer_after(
        &mut lab.codex,
        &[start],
        "thread/settings/update",
        json!({"result":{}}),
    )
    .await;
    let script = [
        ("turn/interrupt", json!({})),
        ("thread/backgroundTerminals/clean", json!({})),
    ];
    let told = Lab::answers(&mut lab.codex, &script).await;
    assert_eq!(told[0]["turnId"], "early");
    lab.still_counting().await;
    lab.interrupted("early").await;
    lab.go_on().await;
    lab.still_counting().await;
}
