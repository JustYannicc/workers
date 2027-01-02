use super::*;
use crate::ask_store::Entry;
use crate::bindings::Binding;
use crate::needs_you::{self, Tree};
use crate::types::turn::{TurnRecord, TurnStatus};

fn session(id: &str, status: &str, metadata: Value) -> SessionSummary {
    serde_json::from_value(json!({
        "session_id":id, "title":"Current", "status":status, "metadata":metadata,
        "updated_at":9000
    }))
    .unwrap()
}

fn view() -> View {
    View {
        items: vec![],
        leaving: vec![],
        waiting: HashSet::new(),
        questions_known: true,
        approvals_known: true,
        turns_known: true,
    }
}

fn ordered(req: Value) -> Value {
    let mut list = view();
    let first = session("one", "done", json!({}));
    let second = session("two", "error", json!({}));
    list.items = vec![
        ChatItem::new(&first, "a".into(), Kind::FinishedChat, 1),
        ChatItem::new(&first, "ä".into(), Kind::Question, 5),
        ChatItem::new(&second, "c".into(), Kind::FailedChat, 3),
        ChatItem::new(&first, "z".into(), Kind::Approval, 5),
        ChatItem::new(&second, "b".into(), Kind::Question, 2),
    ];
    json!(list.answer(
        serde_json::from_value(req).unwrap(),
        Clock::default().stamp()
    ))
}

#[test]
fn one_order_then_count_and_limit_only_the_matches() {
    let all = ordered(json!({}));
    let ids: Vec<_> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["b", "c", "z", "ä", "a"]);
    assert_eq!(all["total"], 5);
    assert_eq!(all["unknown"], json!(["failed_run"]));
    let selected = ordered(json!({
        "kinds":["finished_chat","question"], "root_session_id":"one", "limit":1
    }));
    assert_eq!(selected["total"], 2);
    assert_eq!(selected["items"].as_array().unwrap().len(), 1);
    assert_eq!(selected["items"][0]["id"], "ä");
    assert_eq!(selected["unknown"], json!([]));
    let count = ordered(json!({"kinds":["approval","failed_run"], "limit":0}));
    assert_eq!(count["unknown"], json!(["failed_run"]));
    assert_eq!(count["total"], 1);
    assert_eq!(count["items"], json!([]));
    let none = ordered(json!({"kinds":[]}));
    assert_eq!(none["total"], 0);
    assert_eq!(none["unknown"], json!([]));
}

fn question(extra: Value) -> Value {
    let mut value = json!({
        "session_id":"child", "turn_id":"turn", "question_id":"call", "asked_at":3,
        "on_expiry":"block", "state":"open", "about":{"why":"private reason"},
        "questions":[
            {"header":"private heading","question":"Where? More private context.",
                "options":[{"label":"secret option"}]},
            {"header":"next","question":"secret second","options":[]}
        ]
    });
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let entry: Entry = serde_json::from_value(value).unwrap();
    let item = needs_you::finish(
        needs_you::ask_draft(&entry, None).unwrap(),
        &Tree {
            root_session_id: "root".into(),
            ..Default::default()
        },
    );
    let mut cards = Cards::default();
    cards.note(&item.id, Some(&entry), false);
    let sessions = HashMap::from([
        (
            "child".into(),
            session("child", "working", json!({"parent_session_id":"root"})),
        ),
        (
            "root".into(),
            session(
                "root",
                "done",
                json!({
                    "project_id":"prj_a", "fs_scope":{"root":"/other"}
                }),
            ),
        ),
    ]);
    let view = cards.view(Some(&sessions), std::iter::once(&item));
    json!(view.items)
}

#[test]
fn first_question_in_its_own_words_with_location_but_no_choices() {
    let items = question(json!({}));
    let row = &items[0];
    assert_eq!(row["question"], "Where? More private context.");
    assert_eq!(row["more"], 1);
    assert_eq!(row["why"], "private reason");
    assert_eq!(row["title"], "Current");
    assert_eq!(row["session_id"], "child");
    assert_eq!(row["root_session_id"], "root");
    assert_eq!(row["project_id"], "prj_a");
    assert!(row.get("folder").is_none());
    assert_eq!(
        row["at"],
        json!({
            "question_id":"call","function_call_id":"call","entry_id":"e_turn_call"
        })
    );
    assert!(!items.to_string().contains("secret"));
    for field in ["options", "answers", "quick", "summary", "header"] {
        assert!(row.get(field).is_none());
    }
}

fn safe(object: &str, kind: &str) {
    let items = question(json!({(object):{
        "plain":"private", "display":"private", "sender":{"name":"private"},
        "body":"private", "dialog":"private", "title":"private"
    }}));
    let row = &items[0];
    assert_eq!(row["card_kind"], kind);
    assert_eq!(row["at"], json!({"question_id":"call"}));
    assert!(row["question"].is_string());
    assert!(!items.to_string().contains("private"));
    assert!(!items.to_string().contains("secret"));
    assert!(row.get("more").is_none());
    assert!(row.get("why").is_none());
}

#[test]
fn permission_uses_a_fixed_label() {
    safe("permission", "permission");
}

#[test]
fn trust_uses_a_fixed_label() {
    safe("trust", "trust");
}

#[test]
fn held_message_uses_a_fixed_label() {
    safe("held_message", "message");
}

#[test]
fn terminal_uses_a_fixed_label() {
    safe("terminal", "terminal");
}

fn record(status: TurnStatus) -> TurnRecord {
    let mut r = crate::types::turn::tests::record();
    r.session_id = "root".into();
    r.status = status;
    r.created_at = 2;
    r.updated_at = 10;
    r
}

fn outcomes(rows: Vec<SessionSummary>, r: &TurnRecord, bindings: &[Binding], now: i64) -> Value {
    let sessions = rows
        .into_iter()
        .map(|s| (s.session_id.clone(), s))
        .collect();
    let turns = HashMap::from([("root".into(), End::native(r))]);
    let mut list = view();
    let due = list.outcomes(&sessions, turns, bindings, now);
    json!({"items": list.items, "due": due})
}

#[test]
fn expiry_uses_the_status_clock_or_turn_end_and_never_a_rename() {
    let mut done = session("root", "done", json!({"fs_scope":{"root":"/work"}}));
    let r = record(TurnStatus::Completed);
    let week = 604_800_000;
    let reply = outcomes(vec![done.clone()], &r, &[], 9 + week);
    assert_eq!(reply["due"], 10 + week);
    let row = &reply["items"][0];
    assert_eq!(row["kind"], "finished_chat");
    assert_eq!(row["at"], json!({}));
    assert_eq!(row["folder"], "/work");
    assert_eq!(row["since_ms"], 10);
    assert_eq!(
        outcomes(vec![done.clone()], &r, &[], 10 + week)["items"],
        json!([])
    );
    done.status_since = Some(15);
    assert_eq!(outcomes(vec![done], &r, &[], 10 + week)["due"], 15 + week);
    let error = session("root", "error", json!({}));
    let failed = outcomes(vec![error], &record(TurnStatus::Failed), &[], 10 * week);
    assert_eq!(failed["items"][0]["kind"], "failed_chat");
    assert_eq!(failed["items"][0]["at"], json!({}));
    assert!(failed["due"].is_null());
}

#[test]
fn stopped_asking_reseeding_and_live_turns_never_finish_the_chat() {
    let done = session("root", "done", json!({}));
    for status in [
        TurnStatus::Cancelled,
        TurnStatus::Running,
        TurnStatus::AwaitingFunctions,
    ] {
        assert!(End::native(&record(status)).is_none());
    }
    let mut r = record(TurnStatus::Completed);
    r.ask_step = Some(r.step);
    assert!(End::native(&r).is_none());
    r.ask_step = None;
    r.continues = true;
    assert!(End::native(&r).is_none());
    r.continues = false;
    let observer: Binding = serde_json::from_value(json!({
        "id":"wait","owner":{"session_id":"root"}, "created_at":1,
        "target":{"function_id":"harness::send"}, "lifecycle":{"once":true}
    }))
    .unwrap();
    assert_eq!(
        outcomes(vec![done.clone()], &r, &[observer], 11)["items"],
        json!([])
    );
    let child = session("child", "working", json!({"parent_session_id":"root"}));
    assert_eq!(outcomes(vec![done, child], &r, &[], 11)["items"], json!([]));
}

#[test]
fn archive_settle_delete_new_work_and_child_sessions_remove_both_outcomes() {
    for (status, turn) in [
        ("done", TurnStatus::Completed),
        ("error", TurnStatus::Failed),
    ] {
        let r = record(turn);
        for metadata in [
            json!({"archived_at":12}),
            json!({"settled":{"at":13}}),
            json!({"side_chat_of":"one"}),
            json!({"parent_session_id":"one"}),
            json!({"spawned_by":"agent"}),
        ] {
            let s = session("root", status, metadata);
            assert_eq!(outcomes(vec![s], &r, &[], 15)["items"], json!([]));
        }
        assert_eq!(outcomes(vec![], &r, &[], 15)["items"], json!([]));
        let new = session("root", "working", json!({}));
        assert_eq!(outcomes(vec![new], &r, &[], 15)["items"], json!([]));
    }
}

#[test]
fn agents_cannot_call_or_observe_the_view_or_its_event() {
    for id in [needs_you::LIST_ID, ID, CHANGED, ON_SESSION] {
        assert!(crate::functions::observe::agents_never_call(id));
        assert!(crate::subscriptions::is_forbidden_source(id));
    }
}

#[test]
fn a_classified_failure_can_outlive_its_turn_but_never_overrides_a_live_one() {
    let root: SessionSummary = serde_json::from_value(json!({
        "session_id": "root", "status": "error", "status_since": 45,
        "status_failure": {"code":"llm.auth_expired"}
    }))
    .unwrap();
    let sessions = HashMap::from([("root".into(), root)]);
    let mut list = view();
    list.outcomes(&sessions, HashMap::new(), &[], 50);
    assert_eq!(list.items.len(), 1);
    assert_eq!(list.items[0].since_ms, 45);
    assert_eq!(list.items[0].kind, Kind::FailedChat);
    let mut live = view();
    live.outcomes(&sessions, HashMap::from([("root".into(), None)]), &[], 50);
    assert!(live.items.is_empty());
}

#[test]
fn a_new_boot_has_an_independent_revision() {
    let clock = Clock::default();
    let first = clock.stamp();
    assert_eq!(first.revision, 0);
    assert_eq!(first.epoch, clock.stamp().epoch);
    let restarted = Clock::default().stamp();
    assert_ne!(first.epoch, restarted.epoch);
    assert_eq!(restarted.revision, 0);
}
