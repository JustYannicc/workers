use super::*;

pub(super) fn goal(status: &str) -> Value {
    json!({"goal": {"threadId": THREAD, "status": status, "objective": "Count to three",
        "tokensUsed": 12, "timeUsedSeconds": 5}})
}

pub(super) fn command(words: &str) -> Value {
    let mut sent = message(&[words]);
    sent["_iii"] = json!({"person": true, "session": "s1"});
    sent
}

impl Lab {
    pub(super) async fn activate(&mut self, words: &str) -> Vec<Value> {
        let script = [
            ("thread/settings/update", json!({})),
            ("thread/goal/set", goal("active")),
        ];
        let (answer, told) = self.ask("session/prompt", command(words), &script).await;
        answer.unwrap();
        assert_eq!(told[0]["threadId"], THREAD);
        assert_eq!(told[0]["sandboxPolicy"]["type"], "workspaceWrite");
        assert_eq!(told[1]["threadId"], THREAD);
        assert_eq!(told[1]["origin"], "user");
        assert_eq!(told[1]["status"], "active");
        assert!(
            matches!(self.next().await, Inbound::State { state, .. } if state["state"] == "running")
        );
        told
    }
}

#[tokio::test]
async fn only_a_person_in_a_chat_of_their_own_without_limits_can_start_or_resume() {
    let (mut lab, _) = Lab::open().await;
    for (who, reason) in [
        (json!({"person":true,"limited":true}), "limits"),
        (json!({"person":true,"delegated":true}), "delegated"),
        (json!({"person":false}), "person"),
        (Value::Null, "person"),
    ] {
        for words in ["/goal count", "/goal resume"] {
            let mut sent = command(words);
            sent["_iii"] = who.clone();
            lab.ask("session/prompt", sent, &[]).await.0.unwrap();
            let answer = said(&lab.until_idle().await.0);
            assert!(answer.contains(reason), "{answer}");
        }
    }
}

#[tokio::test]
async fn a_goal_shows_its_usage_and_an_older_codex_says_what_is_missing() {
    let (mut lab, _) = Lab::open().await;
    let get = [("thread/goal/get", goal("paused"))];
    lab.prompt("/goal", &get).await.0.unwrap();
    let answer = said(&lab.until_idle().await.0);
    for part in ["Count to three", "paused", "12 tokens", "5 s"] {
        assert!(answer.contains(part), "{answer}");
    }
    let old = json!({"error":{"code": -32601,"message":"method not found"}});
    let script = [
        ("thread/settings/update", json!({})),
        ("thread/goal/set", old),
    ];
    lab.ask("session/prompt", command("/goal count"), &script)
        .await
        .0
        .unwrap();
    assert!(said(&lab.until_idle().await.0).contains("doesn't support /goal"));
}

#[tokio::test]
async fn the_goal_ends_once_after_its_last_turn_and_says_why() {
    for status in [
        "complete",
        "paused",
        "blocked",
        "budgetLimited",
        "usageLimited",
    ] {
        let (mut lab, _) = Lab::open().await;
        let told = lab.activate("/goal Count to three").await;
        assert_eq!(told[1]["objective"], "Count to three");
        lab.codex_starts("a").await;
        lab.tell("thread/goal/updated", "other", goal("paused"))
            .await;
        lab.tell("thread/goal/updated", THREAD, goal(status)).await;
        lab.tell(
            "item/agentMessage/delta",
            THREAD,
            json!({"itemId":"m","delta":"three"}),
        )
        .await;
        lab.codex_ends("a").await;
        let (seen, idle) = lab.until_idle().await;
        assert_eq!(idle["stopReason"], "end_turn");
        let answer = said(&seen);
        let why = if status.ends_with("Limited") {
            "limit"
        } else {
            status
        };
        assert!(answer.contains("three") && answer.contains(why), "{answer}");
        assert_eq!(answer.matches("Goal").count(), 1);
    }
}

#[tokio::test]
async fn pause_and_clear_let_the_running_turn_finish() {
    for (words, method, result, why) in [
        ("/goal pause", "thread/goal/set", goal("paused"), "paused"),
        (
            "/goal clear",
            "thread/goal/clear",
            json!({"cleared": true}),
            "cleared",
        ),
    ] {
        let (mut lab, _) = Lab::open().await;
        let told = lab.activate("/goal resume").await;
        assert!(told[1].get("objective").is_none());
        lab.codex_starts("a").await;
        let (answer, told) = lab.prompt(words, &[(method, result)]).await;
        answer.unwrap();
        assert_eq!(told[0]["threadId"], THREAD);
        if why == "paused" {
            assert_eq!(told[0]["status"], "paused");
        }
        lab.tell(
            "item/agentMessage/delta",
            THREAD,
            json!({"itemId":"m","delta":"last"}),
        )
        .await;
        lab.codex_ends("a").await;
        let answer = said(&lab.until_idle().await.0);
        assert!(answer.contains("last") && answer.contains(why), "{answer}");
    }
}

impl Lab {
    pub(super) fn stop_goal(&self) {
        self.rpc
            .notify("session/cancel", json!({"sessionId": THREAD}))
            .unwrap();
    }

    pub(super) async fn pause_goal(&mut self) {
        let pause = [("thread/goal/set", goal("paused"))];
        let told = Lab::answers(&mut self.codex, &pause).await;
        assert_eq!(told[0]["status"], "paused");
    }
}

#[tokio::test]
async fn stop_pauses_before_interrupting_and_only_resume_starts_the_goal_again() {
    let (mut lab, _) = Lab::open().await;
    lab.activate("/goal count").await;
    lab.codex_starts("a").await;
    lab.stop_goal();
    lab.pause_goal().await;
    let stop = [
        ("turn/interrupt", json!({})),
        ("thread/backgroundTerminals/clean", json!({})),
    ];
    let told = Lab::answers(&mut lab.codex, &stop).await;
    assert_eq!(told[0]["turnId"], "a");
    let end = json!({"turn":{"id":"a", "status":"interrupted"}});
    lab.tell("turn/completed", THREAD, end).await;
    let (seen, idle) = lab.until_idle().await;
    assert!(said(&seen).contains("/goal resume"));
    assert_eq!(idle["stopReason"], "cancelled");
    lab.prompt("hello", &[("turn/start", json!({"turn":{"id":"b"}}))])
        .await
        .0
        .unwrap();
    lab.codex_ends("b").await;
    lab.until_idle().await;
    lab.activate("/goal resume").await;
}

#[tokio::test]
async fn a_goal_that_failed_is_paused_and_keeps_the_turn_error() {
    for before in [true, false] {
        let (mut lab, _) = Lab::open().await;
        lab.activate("/goal count").await;
        let why = json!({"message":"Try later.","codexErrorInfo":"usageLimitExceeded"});
        if before {
            lab.tell(
                "error",
                THREAD,
                json!({"turnId":"a","willRetry":false,"error":why}),
            )
            .await;
        } else {
            lab.codex_starts("a").await;
            let turn = json!({"id":"a","status":"failed","error":why});
            lab.tell("turn/completed", THREAD, json!({"turn":turn}))
                .await;
        }
        lab.pause_goal().await;
        let (seen, idle) = lab.until_idle().await;
        assert!(said(&seen).contains("limit"));
        assert_eq!(idle["error"]["code"], LIMIT);
    }
}

#[tokio::test]
async fn reopening_an_active_goal_pauses_it_and_stops_a_turn_that_already_began() {
    let (mut lab, _) = Lab::open().await;
    let resume = json!({"sessionId": THREAD, "cwd": "/work/project"});
    let mut script = around(Value::Null);
    script.push(("thread/resume", opened()));
    let codex = &mut lab.codex;
    let (opened, ()) = tokio::join!(lab.rpc.request("session/resume", resume), async {
        Lab::answers(codex, &script).await;
        let started =
            json!({"method":"turn/started","params":{"threadId":THREAD,"turn":{"id":"a"}}});
        Lab::answer_after(
            codex,
            &[started],
            "thread/goal/get",
            json!({"result": goal("active")}),
        )
        .await;
        let told = Lab::answers(
            codex,
            &[
                ("thread/goal/set", goal("paused")),
                ("turn/interrupt", json!({})),
                ("thread/backgroundTerminals/clean", json!({})),
            ],
        )
        .await;
        assert_eq!(told[0]["status"], "paused");
        assert_eq!(told[1]["turnId"], "a");
    });
    opened.unwrap();
    let mut seen = Vec::new();
    loop {
        let next = lab.next().await;
        let listed = matches!(&next, Inbound::Notification { params, .. } if params["update"]["sessionUpdate"] == "available_commands_update");
        seen.push(next);
        if listed {
            break;
        }
    }
    assert!(updates(&seen).iter().any(|u| {
        u["title"]
            .as_str()
            .is_some_and(|t| t.contains("/goal resume"))
    }));
}
