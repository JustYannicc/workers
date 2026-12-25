//! What is left to do, and doing it.

use super::*;

#[tokio::test]
async fn one_click_commits_pushes_and_opens() {
    let world = World::new();
    world.others.github(json!([]));
    write(&world.shop, "a.txt", "one\ntwo\n");
    write(&world.shop, "new.txt", "x\ny\n");
    let next = world.next().await;
    assert_eq!(next.next, Next::CommitPushOpen);
    assert!(next.stops.is_empty());
    assert_eq!(next.changes.files, ["a.txt", "new.txt"]);
    assert_eq!((next.changes.added, next.changes.removed), (3, 0));

    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(
        status.done,
        [Doing::Check, Doing::Commit, Doing::Push, Doing::Open]
    );
    assert_eq!(world.there("acme/shop", "feat/x"), Some(world.head()));
    assert_eq!(status.commit.unwrap().id, world.head());
    assert_eq!(status.pull_request.unwrap().number, 7);
    assert_eq!(status.open, Some(wire::Opened::Created));
    let last = git(&world.shop, &["log", "-1", "--format=%s", "--name-only"]);
    assert_eq!(last, "feat: totals with tax\n\na.txt\nnew.txt");
    assert_eq!(
        world.others.asked("github::pr::create"),
        [json!({
            "repo": "acme/shop",
            "title": "Totals with tax",
            "body": "They are right now.",
            "head": "feat/x",
            "base": "main",
        })]
    );
}

#[tokio::test]
async fn next_says_what_is_left() {
    let world = World::new();
    world.others.github(json!([]));
    assert_eq!(world.next().await.next, Next::None);

    write(&world.shop, "a.txt", "two\n");
    let mut only = world.request().await;
    only.steps = Some(vec![Step::Commit]);
    assert_eq!(world.run(only).await.state, State::Done);
    let next = world.next().await;
    assert_eq!((next.next, next.ahead), (Next::PushOpen, 1));

    let mut only = world.request().await;
    only.steps = Some(vec![Step::Push]);
    assert_eq!(world.run(only).await.state, State::Done);
    assert_eq!(world.next().await.next, Next::Open);

    let ours = |state: &str| {
        json!([{
            "number": 4, "title": "Totals", "url": "https://github.com/acme/shop/pull/4",
            "state": state, "isDraft": false, "headRefOid": world.head(),
            "headRepositoryOwner": { "login": "acme" },
        }])
    };
    world.others.github(ours("OPEN"));
    let next = world.next().await;
    assert_eq!(next.next, Next::None);
    assert_eq!(next.pull_request.unwrap().number, 4);
    world.others.github(ours("MERGED"));
    assert_eq!(world.next().await.next, Next::None);
    world.others.github(ours("CLOSED"));
    assert_eq!(world.next().await.next, Next::Open);

    // With one open, there is only a commit to add to it.
    world.others.github(ours("OPEN"));
    write(&world.shop, "a.txt", "three\n");
    assert_eq!(world.next().await.next, Next::CommitPush);
    git(&world.shop, &["checkout", "--quiet", "a.txt"]);

    git(&world.shop, &["reset", "--quiet", "--hard", "HEAD~1"]);
    let next = world.next().await;
    assert_eq!((next.next, next.behind), (Next::Pull, 1));

    git(&world.shop, &["remote", "remove", "origin"]);
    write(&world.shop, "a.txt", "four\n");
    assert_eq!(world.next().await.next, Next::Commit);
}

/// A failed push leaves the commit, and the next click carries on.
#[tokio::test]
async fn what_is_done_stays_when_the_push_fails() {
    let world = World::new();
    world.others.github(json!([]));
    let refuse = world.hosted("acme/shop").join("hooks/pre-receive");
    script(&refuse, "echo 'Branches are closed today.' >&2; exit 1");
    write(&world.shop, "a.txt", "two\n");
    let before = world.head();
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Failed);
    assert_eq!(status.done, [Doing::Check, Doing::Commit]);
    assert_ne!(world.head(), before);
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::PushFailed);
    assert_eq!(
        stop.message,
        "The push to github.com:acme/shop.git failed: Branches are closed today."
    );
    assert_eq!(world.next().await.next, Next::PushOpen);

    std::fs::remove_file(refuse).unwrap();
    let status = world.run(world.request().await).await;
    assert_eq!(status.done, [Doing::Check, Doing::Push, Doing::Open]);
}

/// Pushed under its own name, and what it came from is where its pull request
/// goes, also when that is opened later.
#[tokio::test]
async fn a_branch_that_follows_another_is_pushed_under_its_own_name() {
    let world = World::new();
    world.others.github(json!([]));
    git(&world.shop, &["push", "--quiet", "origin", "main:develop"]);
    git(&world.shop, &["branch", "--quiet", "-u", "origin/develop"]);
    let develop = world.there("acme/shop", "develop");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit, Step::Push]);
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(world.there("acme/shop", "develop"), develop);
    assert_eq!(world.there("acme/shop", "feat/x"), Some(world.head()));
    let follows = git(&world.shop, &["rev-parse", "--abbrev-ref", "@{upstream}"]);
    assert_eq!(follows, "origin/feat/x");

    let next = world.next().await;
    assert_eq!(next.next, Next::Open);
    assert_eq!(next.opens_into.unwrap().branch.as_deref(), Some("develop"));
    world.run(world.request().await).await;
    let opened = world.others.asked("github::pr::create");
    assert_eq!(opened[0]["base"], "develop");
}

#[tokio::test]
async fn only_the_named_files_are_committed_whatever_they_are_called() {
    let world = World::new();
    for name in ["-lead", "with space", "new\nline", "*", "a.txt", "left.txt"] {
        write(&world.shop, name, "changed\n");
    }
    git(&world.shop, &["add", "left.txt"]);
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit]);
    let named = ["-lead", "with space", "new\nline", "*"];
    req.files = Some(named.map(String::from).to_vec());
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    let listed = git(&world.shop, &["show", "--format=", "--name-only", "-z"]);
    let mut committed: Vec<&str> = listed.split_terminator('\0').collect();
    committed.sort_unstable();
    assert_eq!(committed, ["*", "-lead", "new\nline", "with space"]);
    assert_eq!(world.next().await.changes.files, ["a.txt", "left.txt"]);
}

#[tokio::test]
async fn a_removed_file_and_a_checkout_inside_this_one() {
    let world = World::new();
    std::fs::remove_file(world.shop.join("a.txt")).unwrap();
    git(
        &world.shop,
        &["worktree", "add", "--quiet", "-b", "side", "trees/side"],
    );
    write(&world.shop, "gone.txt", "x");
    git(&world.shop, &["add", "gone.txt"]);
    std::fs::remove_file(world.shop.join("gone.txt")).unwrap();
    assert_eq!(world.next().await.changes.files, ["a.txt"]);
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit]);
    assert_eq!(world.run(req).await.state, State::Done);
    let last = git(&world.shop, &["show", "--format=", "--name-status"]);
    assert_eq!(last, "D\ta.txt");
}

/// The caller is gone, another device looks, and everybody hears each step.
#[tokio::test]
async fn it_goes_on_without_the_page() {
    let world = World::new();
    world.others.github(json!([]));
    let go = world.root.join("go");
    script(&world.shop.join(".git/hooks/pre-commit"), &until(&go));
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.session_id = Some("chat-1".to_string());
    let again = req.clone();
    let id = world.start(req).await;

    let by_path = StatusRequest {
        id: None,
        path: Some(world.shop.display().to_string()),
        fs_scope: None,
    };
    let seen = world.publisher.status(cfg(), by_path, false).await.unwrap();
    let seen = seen.unwrap();
    assert_eq!(
        (seen.id.as_str(), seen.state),
        (id.as_str(), State::Running)
    );
    // A second click joins the first.
    assert_eq!(world.start(again).await, id);

    std::fs::write(go, "").unwrap();
    assert_eq!(world.end_of(&id).await.state, State::Done);
    // The last one is told right after it is written down.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let told = world.told.all();
    assert!(told.iter().all(|event| event["session_id"] == "chat-1"));
    let done: Vec<usize> = told
        .iter()
        .map(|event| event["done"].as_array().unwrap().len())
        .collect();
    assert!(done.is_sorted(), "{done:?}");
    assert_eq!(told.first().unwrap()["state"], "running");
    assert_eq!(told.last().unwrap()["state"], "done");
}

#[tokio::test]
async fn two_worktrees_run_side_by_side() {
    let world = World::new();
    world.others.github(json!([]));
    let side = world.root.join("side");
    git(
        &world.shop,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "side",
            side.to_str().unwrap(),
        ],
    );
    // Each waits for the other's commit to begin.
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        &format!(
            "touch '{}'/\"$(git symbolic-ref --short HEAD | tr / -)\"\n{}\n{}",
            world.root.display(),
            until(&world.root.join("feat-x")),
            until(&world.root.join("side-b")),
        ),
    );
    git(&side, &["branch", "--quiet", "-m", "side-b"]);
    write(&world.shop, "a.txt", "here\n");
    write(&side, "b.txt", "there\n");
    let here = world.start(world.request().await).await;
    let there = world.start(world.request_in(&side).await).await;
    assert_ne!(here, there);
    assert_eq!(world.end_of(&here).await.state, State::Done);
    assert_eq!(world.end_of(&there).await.state, State::Done);
    assert!(world.there("acme/shop", "side-b").is_some());
}

/// Without `message` and `body` they are written, and a secret the person
/// allowed goes to no model.
#[tokio::test]
async fn the_texts_are_written_first() {
    let world = World::new();
    world.others.github(json!([]));
    world.others.on("writing::draft", |payload| {
        Ok(match payload["kind"].as_str() {
            Some("commit") => json!({ "text": "fix: count the tax", "model": "m" }),
            _ => json!({ "text": "Count the tax\n\nIt was missing.", "model": "m" }),
        })
    });
    write(&world.shop, "a.txt", "two\n");
    write(&world.shop, ".env", "TOKEN=hunter2\n");
    write(
        &world.shop,
        ".github/PULL_REQUEST_TEMPLATE.md",
        "## How it was tested\n",
    );
    let mut req = world.request().await;
    (req.message, req.title, req.body) = (None, None, None);
    req.allow = vec![Allow::SensitiveFiles];
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.commit.unwrap().subject, "fix: count the tax");
    let opened = &world.others.asked("github::pr::create")[0];
    assert_eq!(opened["title"], "Count the tax");
    assert_eq!(opened["body"], "It was missing.");
    let asked = world.others.asked("writing::draft");
    assert_eq!(asked.len(), 2);
    for payload in &asked {
        let text = payload["text"].as_str().unwrap();
        assert!(text.contains("+two") && text.contains(".env"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
        assert_eq!(payload["scope"], json!(["repo:acme/shop"]));
    }
    assert!(
        asked[1]["text"]
            .as_str()
            .unwrap()
            .contains("## How it was tested")
    );
    let left = std::fs::read_dir(world.shop.join(".git")).unwrap();
    let left: Vec<_> = left.flatten().map(|entry| entry.file_name()).collect();
    assert!(
        !left
            .iter()
            .any(|name| name.to_string_lossy().starts_with("iii-publish"))
    );
}

#[tokio::test]
async fn a_text_nobody_can_write_stops_it_before_the_commit() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    let before = world.head();
    let mut req = world.request().await;
    req.message = None;
    // No writer runs, and no model is set.
    let status = world.run(req).await;
    assert_eq!(status.state, State::Failed);
    assert_eq!(stop_of(&status).code, StopCode::CommitFailed);
    assert_eq!(status.done, [Doing::Check]);
    assert_eq!(world.head(), before);
    assert_eq!(git(&world.shop, &["diff", "--cached", "--name-only"]), "");
}

/// It was never fetched, so nobody here knows its base's commits.
#[tokio::test]
async fn a_pull_request_always_has_a_title() {
    let world = World::new();
    world.others.github(json!([]));
    git(
        &world.shop,
        &["config", "branch.feat/x.gh-merge-base", "gone"],
    );
    write(&world.shop, "a.txt", "two\n");
    world.commits("fix: two");
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    let mut req = world.request().await;
    (req.title, req.body) = (None, None);
    assert_eq!(world.run(req).await.state, State::Done);
    let opened = &world.others.asked("github::pr::create")[0];
    assert_eq!(
        (&opened["title"], &opened["base"]),
        (&json!("fix: two"), &json!("gone"))
    );
}

/// Nor what an earlier commit of the branch holds, and no mail address of a
/// signature.
#[tokio::test]
async fn an_earlier_secret_goes_to_no_model() {
    let world = World::new();
    world.others.github(json!([]));
    world.others.on("writing::draft", |_| {
        Ok(json!({ "text": "Count the tax\n\nIt was missing.", "model": "m" }))
    });
    write(&world.shop, ".env", "TOKEN=hunter2\n");
    write(&world.shop, "b.txt", "plain\n");
    world.commits("feat: settings");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    (req.title, req.body) = (None, None);
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    let asked = &world.others.asked("writing::draft")[0];
    let text = asked["text"].as_str().unwrap();
    assert!(text.contains("+plain") && text.contains("+two"), "{text}");
    assert!(text.contains("not shown here: .env"), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
}

#[tokio::test]
async fn a_submodule_is_committed_whatever_the_settings_hide() {
    let world = World::new();
    let sub = world.shop.join("sub");
    let from = world.hosted("acme/shop").display().to_string();
    git(&world.shop, &["clone", "--quiet", &from, "sub"]);
    git(&world.shop, &["add", "sub"]);
    git(&world.shop, &["commit", "--quiet", "-m", "sub"]);
    git(&world.shop, &["config", "diff.ignoreSubmodules", "all"]);
    git(&sub, &["config", "user.name", "Mona"]);
    git(&sub, &["config", "user.email", "mona@example.invalid"]);
    git(&sub, &["commit", "--quiet", "--allow-empty", "-m", "newer"]);
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit]);
    assert_eq!(world.run(req).await.state, State::Done);
    let held = git(&world.shop, &["rev-parse", "HEAD:sub"]);
    assert_eq!(held, git(&sub, &["rev-parse", "HEAD"]));
}
