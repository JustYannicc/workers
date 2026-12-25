//! Who may call what, and the shapes that go over the wire.

use super::*;
use crate::fs::{FsBoundary, FsScope};

async fn refused(world: &World, req: PublishRequest, by_agent: bool) -> &'static str {
    let answer = world.publisher.publish(cfg(), req, by_agent).await;
    answer.unwrap_err().code
}

/// A call whose metadata and baggage are these.
fn call(metadata: Option<Value>, baggage: Option<&str>) -> iii_sdk::InvocationCtx {
    iii_sdk::InvocationCtx {
        function_id: PUBLISH_FN.to_string(),
        invocation_id: "i".to_string(),
        caller: None,
        activation: None,
        observe_depth: 0,
        metadata,
        traceparent: None,
        baggage: baggage.map(str::to_string),
    }
}

#[tokio::test]
async fn an_agent_is_known_by_what_the_harness_says() {
    let scope = FsScope {
        root: "/w".to_string(),
        grants: Vec::new(),
        boundary: FsBoundary::Workspace,
    };
    assert!(caller::is_agent(Some(&scope)));
    assert!(!caller::is_agent(None));
    for (metadata, baggage, agent) in [
        (None, None, false),
        (None, Some("iii.message.id=m"), false),
        (None, Some("a=b, iii.session.id=chat-1"), true),
        (Some(json!({ "__harness_session": "chat-1" })), None, true),
    ] {
        let asked = async { caller::is_agent(None) };
        let told = iii_sdk::scope(call(metadata.clone(), baggage), asked).await;
        assert_eq!(told, agent, "{metadata:?} {baggage:?}");
    }
}

/// An agent may observe it without asking.
#[test]
fn the_event_says_that_something_changed_and_not_what() {
    let status = PublishStatus {
        id: "pub_1".to_string(),
        path: "/w/shop".to_string(),
        branch: Some("fix/till".to_string()),
        state: State::Stopped,
        step: Doing::Check,
        done: Vec::new(),
        commit: None,
        pushed: None,
        open: None,
        pull_request: None,
        open_at: None,
        stop: Some(Stop::new(StopCode::SensitiveFiles, "It holds .env")),
        session_id: Some("chat-1".to_string()),
        started_at_ms: 1,
        ended_at_ms: Some(2),
    };
    let event = serde_json::to_value(PublishChanged::from(&status)).unwrap();
    assert_eq!(
        event,
        json!({ "id": "pub_1", "path": "/w/shop", "state": "stopped", "step": "check" })
    );
}

#[tokio::test]
async fn an_agent_says_what_it_saw_and_cannot_say_yes_for_the_person() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    let good = world.request().await;

    let mut req = good.clone();
    req.seen = None;
    assert_eq!(refused(&world, req, true).await, "seen_missing");
    for by_agent in [true, false] {
        let mut req = good.clone();
        req.seen.as_mut().unwrap().address = None;
        assert_eq!(refused(&world, req, by_agent).await, "address_missing");
        let mut req = good.clone();
        req.seen.as_mut().unwrap().opens_into = None;
        assert_eq!(
            refused(&world, req.clone(), by_agent).await,
            "opens_into_missing"
        );
        req.steps = Some(vec![Step::Open]);
        assert_eq!(refused(&world, req, by_agent).await, "opens_into_missing");
    }
    for yes in [
        Allow::SensitiveFiles,
        Allow::NewAddress,
        Allow::OthersCommits,
        Allow::UnexpectedFiles,
    ] {
        let mut req = good.clone();
        req.allow = vec![Allow::DefaultBranch, yes];
        assert_eq!(refused(&world, req, true).await, "not_for_agents");
    }
    let mut req = good;
    req.steps = Some(vec![Step::Commit]);
    req.session_id = Some("chat-1".to_string());
    let id = world.publisher.publish(cfg(), req, true).await.unwrap().id;
    world.end_of(&id).await;
    let by_id = |id: &str| StatusRequest {
        id: Some(id.to_string()),
        path: None,
        fs_scope: None,
    };
    for (by_agent, chat) in [(true, None), (false, Some("chat-1"))] {
        let status = world.publisher.status(cfg(), by_id(&id), by_agent).await;
        assert_eq!(status.unwrap().unwrap().session_id.as_deref(), chat);
    }
    let lost = world.publisher.status(cfg(), by_id("pub_x"), false).await;
    assert_eq!(lost.unwrap_err().code, "no_such_run");
}

/// A chat that may write in one folder can't commit what lies beside it.
#[tokio::test]
async fn the_folder_of_a_chat_has_to_hold_the_whole_checkout() {
    let world = World::new();
    write(&world.shop, "sub/b.txt", "b\n");
    let next = |root: &Path| NextRequest {
        path: world.shop.join("sub").display().to_string(),
        fs_scope: Some(FsScope {
            root: root.display().to_string(),
            grants: Vec::new(),
            boundary: FsBoundary::Workspace,
        }),
    };
    let sub = world.shop.join("sub");
    let error = world.publisher.next(cfg(), next(&sub)).await.unwrap_err();
    assert!(matches!(error.code, "S215" | "S220"), "{error:?}");
    let whole = world.publisher.next(cfg(), next(&world.shop)).await;
    assert_eq!(whole.unwrap().changes.files, ["sub/b.txt"]);
    let plain = NextRequest {
        path: world.root.display().to_string(),
        fs_scope: None,
    };
    let error = world.publisher.next(cfg(), plain).await.unwrap_err();
    assert_eq!(error.code, "not_a_repository");
}

#[tokio::test]
async fn a_new_branch_needs_a_name_that_is_free_and_good() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    for (name, code) in [
        ("-f", "bad_branch_name"),
        ("a b", "bad_branch_name"),
        ("@{-1}", "bad_branch_name"),
        ("main", "branch_exists"),
    ] {
        let mut req = world.request().await;
        req.new_branch = Some(name.to_string());
        assert_eq!(refused(&world, req, false).await, code, "{name}");
    }
}

/// Written by hand: the console and the native app read these names.
#[tokio::test]
async fn the_answers_have_these_shapes() {
    let world = World::new();
    world.others.github(json!([]));
    write(&world.shop, "a.txt", "two\n");
    let next = world.next().await;
    let shown = serde_json::to_value(&next).unwrap();
    assert_eq!(
        shown,
        json!({
            "root": world.shop,
            "branch": "feat/x",
            "head": world.head(),
            "default_branch": "main",
            "remote": {
                "name": "origin",
                "address": "github.com:acme/shop.git",
                "host": "github.com",
                "scope": "acme/shop",
            },
            "opens_into": { "scope": "acme/shop", "branch": "main" },
            "ahead": 0,
            "behind": 0,
            "changes": {
                "count": 1,
                "files": ["a.txt"],
                "added": 1,
                "removed": 1,
                "fingerprint": next.changes.fingerprint,
            },
            "next": "commit_push_open",
            "stops": [],
        })
    );

    let status = world.run(world.request().await).await;
    let shown = serde_json::to_value(&status).unwrap();
    assert_eq!(
        shown,
        json!({
            "id": status.id,
            "path": world.shop,
            "branch": "feat/x",
            "state": "done",
            "step": "open",
            "done": ["check", "commit", "push", "open"],
            "commit": { "id": world.head(), "subject": "feat: totals with tax" },
            "pushed": {
                "remote": "origin",
                "address": "github.com:acme/shop.git",
                "branch": "feat/x",
                "commit": world.head(),
            },
            "open": "created",
            "pull_request": {
                "number": 7,
                "url": "https://github.com/acme/shop/pull/7",
                "title": "Totals with tax",
                "state": "open",
            },
            "started_at_ms": status.started_at_ms,
            "ended_at_ms": status.ended_at_ms,
        })
    );
    let stop = serde_json::to_value(Stop::new(StopCode::Diverged, "No.")).unwrap();
    assert_eq!(stop, json!({ "code": "diverged", "message": "No." }));
}

#[tokio::test]
async fn an_observer_hears_of_its_own_checkout() {
    let world = World::new();
    write(&world.shop, "sub/b.txt", "b\n");
    let cells = crate::code::config::CoderConfig {
        base_paths: vec![world.root.clone()],
        ..Default::default()
    };
    let resolver = crate::code::path::PathResolver::new(&cells).unwrap();
    let observers = Observers {
        tops: Arc::default(),
        resolver: Arc::new(tokio::sync::RwLock::new(Arc::new(resolver))),
    };
    let args = |path: &Path| PublishChangedArgs {
        path: Some(path.display().to_string()),
    };
    observers
        .add("one", args(&world.shop.join("sub")))
        .await
        .unwrap();
    observers
        .add("all", PublishChangedArgs::default())
        .await
        .unwrap();
    let here = json!({ "path": world.shop });
    let elsewhere = json!({ "path": "/elsewhere" });
    assert!(observers.wants("one", &here) && observers.wants("all", &here));
    assert!(!observers.wants("one", &elsewhere) && observers.wants("all", &elsewhere));
    let none = observers.add("none", args(&world.root)).await;
    assert_eq!(none.unwrap_err().code, INVALID_PATH);
}
