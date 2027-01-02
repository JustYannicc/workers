use super::*;
use crate::cli::steer::{INTERRUPTED, STOPPED};
use crate::cli::worker::tests_support::notices;

const SECOND: &str = "second, sent into it";
const THIRD: &str = "third, sent into it";
const BOTH: &str = "second, sent into it\nthird, sent into it";

fn steer(id: &str, text: &str) -> Steer {
    Steer {
        turn_id: "t1".into(),
        entry_id: id.into(),
        text: Some(text.split_whitespace().collect::<Vec<_>>().join(" ")),
        typed: Some(text.into()),
        held: false,
    }
}

impl Rig {
    fn put(&self, name: &str, text: &str) {
        std::fs::write(self.root.join(name), text).unwrap();
    }

    async fn screen(&self, screen: &str, mark: &str) {
        self.put("drawing", &screen.trim_end().replace('\n', "\r\n"));
        std::fs::rename(self.root.join("drawing"), self.root.join("screen")).unwrap();
        let pane = self.w.pane("c1").unwrap();
        self.until("screen", |_| pane.screen().contains(mark)).await;
    }

    async fn queued(&self) {
        let screens = include_str!("../../../../tests/fixtures/put_back/claude-2.1.358.txt");
        let (_, queued) = screens.split_once("=== queued\n").unwrap();
        self.screen(queued.split("=== ").next().unwrap(), "Press up to edit")
            .await;
    }

    async fn waiting() -> Self {
        let mut rig = Self::new();
        rig.send("first message").await;
        rig.put("keys", "");
        rig.put("up", BOTH);
        rig.w.with("c1", |s| {
            s.turn.as_mut().unwrap().prompt_seen = true;
            s.typed = None;
            s.steers = vec![steer("e2", SECOND), steer("e3", THIRD)];
        });
        record_calls(&rig.w);
        rig
    }

    fn aside(&self) -> Option<String> {
        self.w.with("c1", |s| s.put_aside.clone()).flatten()
    }

    async fn keys(&self, keys: &str) {
        self.until("keys", |rig| rig.read("keys") == keys).await;
    }

    async fn lost(&self, ids: &[&str], notice: &str) {
        let reported = |field: &str| {
            calls(&self.w)
                .into_iter()
                .filter(|(f, _)| f == "harness::turn::report")
                .flat_map(|(_, p)| p[field].as_array().cloned().unwrap_or_default())
                .collect::<Vec<_>>()
        };
        self.until("lost", |_| {
            reported("lost").len() == ids.len() && !notices(&self.w).is_empty()
        })
        .await;
        let mut lost = reported("lost");
        lost.sort_by_key(Value::to_string);
        assert_eq!(json!(lost), json!(ids));
        assert!(reported("read").is_empty());
        assert!(notices(&self.w).iter().all(|n| n == notice));
        assert_eq!(self.w.with("c1", |s| s.steers.len()), Some(0));
    }

    async fn interrupted(&self) {
        self.w
            .on_user("c1", &line("user", "[Request interrupted by user]"))
            .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_recalls_the_queue_and_only_resume_sends_it() {
    assert!(only("recalled", &[SECOND, THIRD]));
    for resume in [false, true] {
        let mut rig = Rig::waiting().await;
        rig.queued().await;
        rig.stop().await;
        rig.keys("up\nescape\n").await;
        rig.stopped().await;
        rig.lost(&["e2", "e3"], STOPPED).await;
        rig.until("not erased", |r| r.read("box").is_empty()).await;
        assert_eq!(rig.aside().as_deref(), Some(BOTH));
        if resume {
            rig.resume(None).await;
            assert_eq!(
                rig.sent(),
                [
                    "first message",
                    "second, sent into it / third, sent into it"
                ]
            );
        } else {
            rig.send("next").await;
            assert_eq!(rig.sent(), ["first message", "next"]);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_persons_draft_never_goes_with_the_queue() {
    let draft = shown("draft with queue");
    assert!(!offers_queue(draft.screen()));
    assert_eq!(Draft::read(draft.screen()).unwrap().text, "myowndraft");
    for mixed in [false, true] {
        let rig = Rig::waiting().await;
        if mixed {
            rig.queued().await;
            rig.put("up", &format!("{BOTH}\nmy own draft"));
        } else {
            rig.put("type", "my own draft");
            rig.drawn("myowndraft").await;
        }
        let start = Instant::now();
        rig.stop().await;
        assert!(start.elapsed() < Duration::from_secs(1));
        let keys = if mixed { "up\nescape\n" } else { "escape\n" };
        rig.keys(keys).await;
        rig.interrupted().await;
        if !mixed {
            let entry = line("user", BOTH);
            rig.w.with("c1", |s| follow(s, &entry));
            rig.w.on_user("c1", &entry).await;
            rig.keys("escape\nescape\n").await;
            rig.lost(&["e2", "e3"], INTERRUPTED).await;
        }
        rig.stopped().await;
        let expected = if mixed {
            format!("{BOTH}\nmy own draft")
        } else {
            "my own draft".into()
        };
        assert_eq!(rig.read("box"), expected);
        assert_eq!(rig.aside(), None);
        assert_eq!(rig.sent(), ["first message"]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_up_without_both_the_hint_and_an_unread_message() {
    for case in ["read", "switch", "undrawn", "typed hint", "held"] {
        let rig = Rig::waiting().await;
        match case {
            "read" => {
                rig.queued().await;
                for text in [SECOND, THIRD] {
                    rig.w
                        .on_queued_command("c1", &json!({"type":"queued_command", "prompt":text}));
                }
            }
            "switch" => {
                rig.queued().await;
                rig.w
                    .with("c1", |s| s.turn.as_mut().unwrap().switched = true);
            }
            "undrawn" => {
                rig.screen("❯ Press up to edit queued messages", "Press up")
                    .await
            }
            "typed hint" => {
                rig.put("type", "Press up to edit queued messages");
                rig.drawn("Pressuptoeditqueuedmessages").await;
            }
            _ => {
                let held = include_str!("../../../../tests/fixtures/held/claude-2.1.357-short.txt");
                rig.screen(held, "Held message from another session").await;
            }
        }
        rig.stop().await;
        if case == "held" {
            assert_eq!(rig.w.with("c1", |s| s.stop_owed.is_some()), Some(true));
            assert_eq!(rig.read("keys"), "");
        } else {
            rig.keys("escape\n").await;
        }
        assert!(notices(&rig.w).is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stopped_before_typing_even_if_the_turn_has_ended() {
    let rig = Rig::waiting().await;
    rig.w.with("c1", |s| {
        s.steers.truncate(1);
        s.steers[0].text = None;
        s.steers[0].typed = None;
    });
    rig.queued().await;
    rig.stop().await;
    rig.keys("escape\n").await;
    rig.interrupted().await;
    rig.w
        .type_steer(
            "c1",
            "e2",
            &json!({"role":"user","content":SECOND}),
            |_| true,
            false,
        )
        .await;
    rig.lost(&["e2"], STOPPED).await;
    assert_eq!(rig.sent(), ["first message"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_the_stopped_turn_gets_one_more_escape() {
    let rig = Rig::waiting().await;
    rig.stop().await;
    rig.keys("escape\n").await;
    rig.interrupted().await;
    rig.put("back", BOTH);
    for text in [SECOND, THIRD] {
        let entry = line("user", text);
        rig.w.with("c1", |s| follow(s, &entry));
        rig.w.on_user("c1", &entry).await;
    }
    rig.keys("escape\nescape\n").await;
    rig.lost(&["e2", "e3"], INTERRUPTED).await;
    assert!(!calls(&rig.w).iter().any(|(f, _)| f == "harness::send"));
    rig.until("not put aside", |r| r.aside().as_deref() == Some(BOTH))
        .await;
    assert_eq!(rig.read("keys"), "escape\nescape\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_later_prompt_or_a_terminal_escape_keeps_claude_codes_rules() {
    for terminal in [false, true] {
        let rig = Rig::waiting().await;
        if terminal {
            rig.w.pane("c1").unwrap().write(b"\x1b").unwrap();
        } else {
            rig.stop().await;
        }
        rig.keys("escape\n").await;
        rig.interrupted().await;
        if !terminal {
            rig.w.with("c1", |s| {
                for steer in &mut s.steers {
                    steer.turn_id = "t2".into();
                }
            });
        }
        rig.w.on_user("c1", &line("user", BOTH)).await;
        assert!(calls(&rig.w).iter().any(|(f, _)| f == "harness::send"));
        assert_eq!(rig.read("keys"), "escape\n");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn before_the_first_word_resume_includes_only_what_came_back() {
    for first_back in [false, true] {
        let mut rig = Rig::waiting().await;
        let all = format!("first message\n{BOTH}");
        rig.w.with("c1", |s| {
            s.typed = Some(Typed {
                entry: Some("e1".into()),
                read: true,
                ..Typed::new("first message")
            });
        });
        rig.queued().await;
        if first_back {
            rig.put("back", &all);
        }
        rig.stop().await;
        rig.keys("up\nescape\n").await;
        rig.stopped().await;
        rig.lost(&["e2", "e3"], STOPPED).await;
        rig.resume(None).await;
        let expected = if first_back { all.as_str() } else { BOTH };
        assert_eq!(
            rig.sent(),
            ["first message".to_string(), expected.replace('\n', " / ")]
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_taken_while_up_is_in_flight_stays_read() {
    let rig = Rig::waiting().await;
    rig.queued().await;
    rig.put("up", THIRD);
    let taken = async {
        rig.until("Up", |r| r.read("keys").starts_with("up")).await;
        rig.w
            .on_queued_command("c1", &json!({"type":"queued_command", "prompt":SECOND}));
    };
    tokio::join!(rig.stop(), taken);
    rig.keys("up\nescape\n").await;
    rig.stopped().await;
    let reported = |field: &str, id: &str| {
        calls(&rig.w)
            .iter()
            .any(|(f, p)| f == "harness::turn::report" && p[field] == json!([id]))
    };
    rig.until("reports", |_| {
        reported("read", "e2") && reported("lost", "e3")
    })
    .await;
    assert_eq!(rig.aside().as_deref(), Some(THIRD));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_multiline_paste_is_kept_as_words_for_resume() {
    let rig = Rig::waiting().await;
    let lines = "second, sent into it\nnext line\nthird line\nlast line";
    let screen = "recalled paste";
    assert!(find(screen, &[lines, THIRD], Some(0)).unwrap().sure);
    assert!(find(screen, &[lines, THIRD], Some(1)).is_none());
    rig.w.with("c1", |s| {
        s.steers = vec![steer("e2", lines), steer("e3", THIRD)];
        s.pasted = Some(1);
    });
    rig.put("up", "[Pasted text #1 +3 lines]\nthird, sent into it");
    rig.queued().await;
    rig.stop().await;
    rig.keys("up\nescape\n").await;
    rig.stopped().await;
    rig.lost(&["e2", "e3"], STOPPED).await;
    assert_eq!(rig.aside(), Some(format!("{lines}\n{THIRD}")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_recalled_as_claude_reads_the_queue_stays_in_the_prompt() {
    let rig = Rig::waiting().await;
    assert!(!only("history after read", &[THIRD]));
    rig.queued().await;
    rig.put("up", THIRD);
    let read = async {
        rig.until("Up", |r| r.read("keys").starts_with("up")).await;
        rig.w
            .on_queued_command("c1", &json!({"type":"queued_command", "prompt":BOTH}));
    };
    tokio::join!(rig.stop(), read);
    rig.keys("up\nescape\n").await;
    rig.interrupted().await;
    assert_eq!(rig.w.with("c1", |s| s.steers.len()), Some(0));
    assert_eq!(rig.read("box"), THIRD);
    assert_eq!(rig.aside(), None);
    assert_eq!(rig.sent(), ["first message"]);
    assert!(notices(&rig.w).is_empty());
}
