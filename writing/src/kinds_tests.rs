use super::*;
use crate::ask::automatic_model;
use crate::fake_router::Fake;
use crate::router::{FUNCTIONS_ID, MODELS_ID, PROVIDERS_ID};

fn row(function: &str, worker: &str, kind: Value) -> Value {
    json!({ "function_id": function, "worker_name": worker, "metadata": { "writing_kind": kind } })
}

fn kind(id: &str, label: &str) -> Value {
    json!({ "id": id, "label": label, "instructions": "Short" })
}

#[test]
fn kinds_are_read_from_the_metadata_of_functions() {
    let mut misspelled = kind("release", "Release notes");
    misspelled["max_char"] = json!(80);
    let Listed { kinds, refused, .. } = parse(&json!({ "functions": [
        row("b::two", "b", kind("commit", "Second")),
        row("a::one", "a", kind("commit", "First")),
        // Once more, from another namespace.
        row("a::one", "a", kind("commit", "First")),
        row("c::three", "c", kind("title", "Taken")),
        row("d::four", "d", kind("Not A Kind", "Bad")),
        row("e::five", "e", json!({ "id": "half" })),
        row("g::seven", "g", misspelled),
        { "function_id": "f::six", "worker_name": "f" },
    ] }));
    assert_eq!(kinds.keys().collect::<Vec<_>>(), [CHAT, "commit", TITLE]);
    assert_eq!(kinds["commit"].kind.label, "First");
    assert_eq!(kinds["commit"].worker, "a");
    assert_eq!(kinds[TITLE].worker, "writing");

    // Each one that doesn't count says where it is and why.
    let named: Vec<_> = refused
        .iter()
        .map(|row| (&*row.function, row.id.as_deref()))
        .collect();
    assert_eq!(
        named,
        [
            ("b::two", Some("commit")),
            ("c::three", Some("title")),
            ("d::four", Some("Not A Kind")),
            ("e::five", Some("half")),
            ("g::seven", Some("release"))
        ]
    );
    for (row, word) in refused.iter().zip([
        "a::one already",
        "built in",
        "lowercase",
        "label",
        "max_char",
    ]) {
        assert!(row.problem.contains(word), "{row:?}");
    }
}

/// Prevents a worker's mistake from taking a kind that another one brings.
#[test]
fn a_broken_declaration_leaves_a_whole_one_of_the_same_kind() {
    let mut broken = kind("commit", "Broken");
    broken["max_char"] = json!(80);
    for ids in [["a::one", "b::two"], ["b::two", "a::one"]] {
        let Listed { kinds, refused, .. } = parse(&json!({ "functions": [
            row(ids[0], "x", broken.clone()),
            row(ids[1], "y", kind("commit", "Whole")),
        ] }));
        assert_eq!(kinds["commit"].kind.label, "Whole");
        assert_eq!(refused.len(), 1);
    }
}

#[tokio::test]
async fn the_last_good_list_is_kept_while_the_engine_is_silent() {
    let mut engine = Fake::new([]);
    engine.functions = json!([row("a::one", "a", kind("commit", "Commit message"))]);
    let registry = Registry::default();
    assert!(
        registry
            .running(&engine, None)
            .await
            .kinds
            .contains_key("commit")
    );
    engine.down = vec![FUNCTIONS_ID];
    registry.listed.lock().await.as_mut().unwrap().0 -= CACHE_TTL;
    assert!(
        registry
            .running(&engine, None)
            .await
            .kinds
            .contains_key("commit")
    );
    // The engine isn't asked again for every draft in between.
    engine.down.clear();
    engine.functions = json!([]);
    assert!(
        registry
            .running(&engine, None)
            .await
            .kinds
            .contains_key("commit")
    );
    engine.down = vec![FUNCTIONS_ID];

    let fresh = Registry::default().running(&engine, None).await;
    assert_eq!(fresh.kinds.keys().collect::<Vec<_>>(), [CHAT, TITLE]);
    assert!(!fresh.complete);
}

#[tokio::test]
async fn a_worker_that_just_started_is_found() {
    let mut engine = Fake::new([]);
    let registry = Registry::default();
    let found = async |engine: &Fake| {
        let listed = registry.running(engine, Some("commit")).await;
        listed.kinds.contains_key("commit")
    };
    assert!(!found(&engine).await);
    engine.functions = json!([row("a::one", "a", kind("commit", "Commit message"))]);
    registry.listed.lock().await.as_mut().unwrap().0 -= LOOK_AGAIN;
    assert!(found(&engine).await);
}

#[tokio::test]
async fn a_person_sees_a_worker_that_just_stopped() {
    let mut engine = Fake::new([]);
    engine.functions = json!([row("a::one", "a", kind("commit", "Commit message"))]);
    let registry = Registry::default();
    let shown = async |engine: &Fake| registry.shown(engine).await.kinds.contains_key("commit");
    assert!(shown(&engine).await);
    engine.functions = json!([]);
    assert!(!shown(&engine).await);
}

#[test]
fn a_stopped_kind_is_listed_with_its_settings() {
    let config = WritingConfig::from_json(&json!({
        "title_instructions": "In Latin",
        "kinds": { "email": { "max_chars": 900 } },
        "scopes": { "repo:o/n": { "kinds": { "commit": { "model": "a::b" } } } },
    }))
    .unwrap();
    let of = |complete| Listed {
        complete,
        ..parse(&Value::Null)
    };
    assert!(list(of(true), &config, None).complete);
    let KindsResponse {
        kinds, complete, ..
    } = list(of(false), &config, None);
    assert!(!complete);
    let ids: Vec<_> = kinds.iter().map(|kind| (&*kind.id, kind.running)).collect();
    assert_eq!(
        ids,
        [
            (CHAT, true),
            ("commit", false),
            ("email", false),
            (TITLE, true)
        ]
    );
    assert_eq!(
        serde_json::to_value(&kinds[2]).unwrap(),
        json!({ "id": "email", "label": "email", "worker": null, "running": false,
            "settings": { "max_chars": 900 }, "defaults": null })
    );
    assert_eq!(kinds[3].settings.instructions.as_deref(), Some("In Latin"));
}

#[test]
fn a_running_kind_is_listed_with_what_its_worker_says() {
    let mut commit = kind("commit", "Commit message");
    commit["template"] = json!("Subject\n\nBody");
    commit["max_chars"] = json!(0);
    let listed = parse(&json!({ "functions": [row("a::one", "a", commit)] }));
    let config = WritingConfig::from_json(&json!({
        "kinds": { "commit": { "instructions": "In Latin" } },
    }))
    .unwrap();
    let listed = list(listed, &config, Some("a::tiny".into()));
    assert_eq!(listed.automatic_model.as_deref(), Some("a::tiny"));
    assert_eq!(
        serde_json::to_value(&listed.kinds[1]).unwrap(),
        json!({ "id": "commit", "label": "Commit message", "worker": "a", "running": true,
            "settings": { "instructions": "In Latin" },
            // No limit is none, not one of zero.
            "defaults": { "instructions": "Short", "template": "Subject\n\nBody", "max_chars": null } })
    );
    let title = listed.kinds[2].defaults.as_ref().unwrap();
    assert_eq!(title.max_chars, Some(title_prompt::MAX_TITLE_CHARS));
}

#[tokio::test]
async fn the_automatic_model_is_the_first_one_the_router_has() {
    let mut router = Fake::new([]);
    let order = ["claude-haiku-5-5", "gpt-6-luna"].map(String::from);
    let model = automatic_model(&router, &order).await;
    assert_eq!(model.as_deref(), Some("claude::claude-haiku-5-5"));
    assert_eq!(automatic_model(&router, &["none".into()]).await, None);
    // As when it writes: a provider's default needs no list of models.
    router.down = vec![MODELS_ID];
    let model = automatic_model(&router, &["default".into()]).await;
    assert_eq!(model.as_deref(), Some("claude::claude-haiku-5-5"));
    router.down = vec![PROVIDERS_ID, MODELS_ID];
    assert_eq!(automatic_model(&router, &order).await, None);
}
