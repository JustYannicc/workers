//! Where a person has to decide, and that nothing was done by then.

use super::*;

/// Runs `req` and asserts that it stopped with `code` and changed nothing.
async fn stops_at(world: &World, req: PublishRequest, code: StopCode) -> Stop {
    let (head, there) = (world.head(), world.there("acme/shop", "feat/x"));
    let main = world.there("acme/shop", "main");
    let status = world.run(req).await;
    assert_eq!(status.state, State::Stopped, "{status:?}");
    assert_eq!(stop_of(&status).code, code, "{status:?}");
    assert_eq!(world.head(), head);
    assert_eq!(world.there("acme/shop", "feat/x"), there);
    assert_eq!(world.there("acme/shop", "main"), main);
    status.stop.unwrap()
}

#[tokio::test]
async fn the_default_branch_asks_and_offers_a_new_one() {
    let world = World::new();
    world.others.github(json!([]));
    git(&world.shop, &["switch", "--quiet", "main"]);
    write(&world.shop, "a.txt", "two\n");
    let next = world.next().await;
    assert_eq!(next.next, Next::CommitPush);
    assert_eq!(codes(&next.stops), [StopCode::DefaultBranch]);
    let stop = stops_at(&world, world.request().await, StopCode::DefaultBranch).await;
    assert_eq!(
        stop.message,
        "main is the default branch. This would commit to it and push it."
    );

    let main = world.there("acme/shop", "main");
    git(&world.shop, &["branch", "--quiet", "feat/totals-with-tax"]);
    let mut req = world.request().await;
    req.new_branch = Some(String::new());
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    // Named after the commit, and that name was taken.
    assert_eq!(status.branch.as_deref(), Some("feat/totals-with-tax-2"));
    assert_eq!(status.open, Some(wire::Opened::Created));
    assert_eq!(world.there("acme/shop", "main"), main);

    git(&world.shop, &["switch", "--quiet", "main"]);
    write(&world.shop, "a.txt", "three\n");
    let mut req = world.request().await;
    req.allow = vec![Allow::DefaultBranch];
    let status = world.run(req).await;
    assert_eq!(status.done, [Doing::Check, Doing::Commit, Doing::Push]);
    assert_eq!(world.there("acme/shop", "main"), Some(world.head()));
}

/// A clone made by hand doesn't know it. The remote is asked.
#[tokio::test]
async fn a_default_branch_nobody_knows_is_looked_up() {
    let world = World::new();
    git(&world.shop, &["remote", "set-head", "origin", "--delete"]);
    git(&world.shop, &["switch", "--quiet", "main"]);
    write(&world.shop, "a.txt", "two\n");
    let next = world.next().await;
    assert_eq!(next.default_branch, None);
    // Nothing to ask about yet: the run finds out.
    assert!(next.stops.is_empty());
    let stop = stops_at(&world, world.request().await, StopCode::DefaultBranch).await;
    assert!(stop.message.starts_with("main is the default branch."));
    assert_eq!(world.next().await.default_branch.as_deref(), Some("main"));
}

#[tokio::test]
async fn a_secret_and_a_huge_file_stop_before_the_commit() {
    let world = World::new();
    write(&world.shop, ".env", "TOKEN=hunter2\n");
    write(&world.shop, ".env.example", "TOKEN=\n");
    // Put together here, so that this file holds no such line itself.
    let key = format!("-----BEGIN {} KEY-----\nabc\n", "PRIVATE");
    write(&world.shop, "notes.txt", &key);
    let huge = std::fs::File::create(world.shop.join("video.bin")).unwrap();
    huge.set_len(10 * 1024 * 1024 + 1).unwrap();
    write(&world.shop, "a.txt", "two\n");
    let stop = stops_at(&world, world.request().await, StopCode::SensitiveFiles).await;
    assert_eq!(stop.files, [".env", "notes.txt", "video.bin"]);
    assert_eq!(
        stop.message,
        "Looks like a secret: .env, notes.txt. Larger than 10 MB: video.bin."
    );
    // Those left out don't matter.
    let mut req = world.request().await;
    req.files = Some(vec!["a.txt".to_string(), ".env.example".to_string()]);
    req.steps = Some(vec![Step::Commit]);
    assert_eq!(world.run(req).await.state, State::Done);
}

#[tokio::test]
async fn an_address_asks_once_in_every_clone() {
    let world = World::new();
    // Pushed by hand, and by this worker never.
    let noted = settings::pushed_to("origin");
    git(&world.shop, &["config", "--unset", &noted]);
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit, Step::Push]);
    let stop = stops_at(&world, req.clone(), StopCode::NewAddress).await;
    let ours = "github.com:acme/shop.git";
    assert_eq!(
        stop.message,
        format!("iii hasn't pushed from here to {ours} yet.")
    );
    req.allow = vec![Allow::NewAddress];
    assert_eq!(world.run(req).await.state, State::Done);

    world.bare("stranger/shop");
    let theirs = "git@github.com:stranger/shop.git";
    git(&world.shop, &["remote", "set-url", "origin", theirs]);
    write(&world.shop, "a.txt", "three\n");
    let mut req = world.request().await;
    let stop = stops_at(&world, req.clone(), StopCode::NewAddress).await;
    assert_eq!(
        stop.address.as_deref(),
        Some("github.com:stranger/shop.git")
    );
    assert_eq!(world.there("stranger/shop", "feat/x"), None);

    req.allow.push(Allow::NewAddress);
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(world.there("stranger/shop", "feat/x"), Some(world.head()));
    assert!(world.next().await.stops.is_empty());

    // And again when it changes.
    let ours = "git@github.com:acme/shop.git";
    git(&world.shop, &["remote", "set-url", "origin", ours]);
    write(&world.shop, "a.txt", "four\n");
    let stops = codes(&world.next().await.stops);
    assert!(stops.contains(&StopCode::NewAddress), "{stops:?}");
}

#[tokio::test]
async fn commits_by_somebody_else_are_named() {
    let world = World::new();
    world.others.github(json!([]));
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    world.ada_pushes("feat/x", "hers.txt");
    git(&world.shop, &["pull", "--quiet", "origin", "feat/x"]);
    write(&world.shop, "a.txt", "two\n");
    let stop = stops_at(&world, world.request().await, StopCode::OthersCommits).await;
    assert_eq!(stop.people, ["Ada"]);
    assert!(!stop.message.contains('@'), "{}", stop.message);

    let mut req = world.request().await;
    req.allow = vec![Allow::OthersCommits];
    assert_eq!(world.run(req).await.state, State::Done);
    assert_eq!(world.there("acme/shop", "feat/x"), Some(world.head()));
}

/// Nobody can allow it, and the remote keeps what it has.
#[tokio::test]
async fn a_branch_that_moved_apart_is_never_forced() {
    let world = World::new();
    world.others.github(json!([]));
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    world.ada_pushes("feat/x", "hers.txt");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    // This clone hasn't heard of it yet: the remote is asked.
    assert!(world.next().await.stops.is_empty());
    req.allow = vec![
        Allow::DefaultBranch,
        Allow::SensitiveFiles,
        Allow::NewAddress,
        Allow::OthersCommits,
        Allow::UnexpectedFiles,
    ];
    let stop = stops_at(&world, req, StopCode::Diverged).await;
    assert_eq!(stop.message, "feat/x on origin has 1 commit to pull first.");

    // And where the push goes elsewhere than the fetch, git says no.
    let theirs = world.there("acme/shop", "feat/x");
    let folder = world.hosted("acme/shop").display().to_string();
    git(
        &world.shop,
        &["remote", "set-url", "--push", "origin", &folder],
    );
    git(
        &world.shop,
        &["update-ref", "refs/remotes/origin/feat/x", "main"],
    );
    let mut req = world.request().await;
    req.allow = vec![Allow::NewAddress];
    let status = world.run(req).await;
    assert_eq!(stop_of(&status).code, StopCode::Diverged, "{status:?}");
    assert_eq!(status.done, [Doing::Check, Doing::Commit]);
    assert_eq!(world.there("acme/shop", "feat/x"), theirs);
}

#[tokio::test]
async fn anything_else_than_what_was_seen_stops_it() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    let seen = world.request().await;

    write(&world.shop, "a.txt", "2wo\n");
    stops_at(&world, seen.clone(), StopCode::ChangedMeanwhile).await;
    write(&world.shop, "a.txt", "two\n");

    git(&world.shop, &["switch", "--quiet", "-c", "other"]);
    let stop = stops_at(&world, seen.clone(), StopCode::ChangedMeanwhile).await;
    assert_eq!(
        stop.message,
        "other is checked out here now. Nothing was done."
    );
    git(&world.shop, &["switch", "--quiet", "feat/x"]);

    git(
        &world.shop,
        &["commit", "--quiet", "--allow-empty", "-m", "agent"],
    );
    stops_at(&world, seen.clone(), StopCode::ChangedMeanwhile).await;
    git(&world.shop, &["reset", "--quiet", "--soft", "HEAD~1"]);

    let folder = world.hosted("acme/shop").display().to_string();
    git(
        &world.shop,
        &["remote", "set-url", "--push", "origin", &folder],
    );
    stops_at(&world, seen.clone(), StopCode::ChangedMeanwhile).await;
    git(&world.shop, &["config", "--unset", "remote.origin.pushurl"]);

    // Staging is no change of what would be committed.
    git(&world.shop, &["add", "a.txt"]);
    assert_eq!(
        world.next().await.changes.fingerprint,
        seen.seen.unwrap().fingerprint
    );
}

/// The agent goes on working while the message is written.
#[tokio::test]
async fn a_change_during_the_writing_stops_it() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    let shop = world.shop.clone();
    world.others.on("writing::draft", move |_| {
        write(&shop, "a.txt", "three\n");
        Ok(json!({ "text": "fix: two", "model": "m" }))
    });
    let mut req = world.request().await;
    req.message = None;
    stops_at(&world, req, StopCode::ChangedMeanwhile).await;
}

#[tokio::test]
async fn a_hook_that_refuses_is_named_with_its_last_lines() {
    let world = World::new();
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        "i=1; while [ $i -le 30 ]; do echo \"line $i\"; i=$((i+1)); done; exit 1",
    );
    write(&world.shop, "a.txt", "two\n");
    let before = world.head();
    let status = world.run(world.request().await).await;
    assert_eq!((status.state, world.head()), (State::Failed, before));
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::HookFailed);
    assert_eq!(stop.message, "The pre-commit hook refused the commit.");
    let output = stop.output.as_deref().unwrap();
    assert!(output.starts_with("line 11\n") && output.ends_with("line 30"));

    std::fs::remove_file(world.shop.join(".git/hooks/pre-commit")).unwrap();
    script(&world.shop.join(".git/hooks/pre-push"), "echo no; exit 1");
    let status = world.run(world.request().await).await;
    assert_eq!(status.done, [Doing::Check, Doing::Commit]);
    let stop = stop_of(&status);
    assert_eq!(stop.message, "The pre-push hook refused the push.");
    assert_eq!(world.there("acme/shop", "feat/x"), None);
}

#[tokio::test]
async fn an_unfinished_merge_and_no_branch_stop_it() {
    let world = World::new();
    git(&world.shop, &["switch", "--quiet", "--detach"]);
    write(&world.shop, "a.txt", "two\n");
    let next = world.next().await;
    assert_eq!((next.next, next.branch), (Next::None, None));
    stops_at(&world, world.request().await, StopCode::Detached).await;

    git(&world.shop, &["switch", "--quiet", "feat/x"]);
    git(&world.shop, &["commit", "--quiet", "-am", "two"]);
    git(&world.shop, &["switch", "--quiet", "-c", "other", "main"]);
    write(&world.shop, "a.txt", "three\n");
    git(&world.shop, &["commit", "--quiet", "-am", "three"]);
    let merge = command(&world.shop, &["merge", "--quiet", "feat/x"]).output();
    assert!(!merge.unwrap().status.success());
    assert_eq!(world.next().await.next, Next::None);
    let stop = stops_at(&world, world.request().await, StopCode::MergeRunning).await;
    assert!(stop.message.starts_with("A merge isn't finished here."));

    // Taking back a stash leaves conflicts too, and no merge.
    git(&world.shop, &["merge", "--abort"]);
    write(&world.shop, "a.txt", "four\n");
    git(&world.shop, &["stash", "push", "--quiet"]);
    write(&world.shop, "a.txt", "five\n");
    git(&world.shop, &["commit", "--quiet", "-am", "five"]);
    let pop = command(&world.shop, &["stash", "pop", "--quiet"]).output();
    assert!(!pop.unwrap().status.success());
    let stop = stops_at(&world, world.request().await, StopCode::MergeRunning).await;
    assert!(stop.message.starts_with("Some files here are in conflict."));
}

#[tokio::test]
async fn without_anything_left_it_says_so() {
    let world = World::new();
    stops_at(&world, world.request().await, StopCode::NothingToDo).await;
    git(&world.shop, &["remote", "remove", "origin"]);
    assert_eq!(codes(&world.next().await.stops), [StopCode::NoRemote]);
}

/// The remote is asked for the name, whatever this clone knows.
#[tokio::test]
async fn a_new_branch_never_takes_a_name_the_remote_has() {
    let world = World::new();
    // On the way to this commit, so git would just move them.
    let bare = world.hosted("acme/shop");
    git(&bare, &["branch", "staging", "main"]);
    git(&bare, &["branch", "feat/totals-with-tax", "main"]);
    git(&world.shop, &["branch", "--quiet", "-D", "main"]);
    let staging = world.there("acme/shop", "staging");
    write(&world.shop, "a.txt", "two\n");
    for name in ["staging", "main", "staging/two"] {
        let mut req = world.request().await;
        req.new_branch = Some(name.to_string());
        let stop = stops_at(&world, req, StopCode::BranchExists).await;
        assert!(stop.message.starts_with("There is a branch "), "{stop:?}");
        let here = git(&world.shop, &["branch", "--format=%(refname:short)"]);
        assert_eq!(here, "feat/x", "{name}");
    }
    assert_eq!(world.there("acme/shop", "staging"), staging);

    let mut req = world.request().await;
    req.new_branch = Some(String::new());
    let status = world.run(req).await;
    assert_eq!(status.branch.as_deref(), Some("feat/totals-with-tax-2"));
    assert_eq!(status.state, State::Done, "{status:?}");
}

/// Somebody makes it while the hook runs.
#[tokio::test]
async fn a_name_that_is_taken_meanwhile_is_not_pushed_to() {
    let world = World::new();
    let bare = world.hosted("acme/shop").display().to_string();
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        &format!("git --git-dir='{bare}' branch feat/y main"),
    );
    let main = world.there("acme/shop", "main");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.new_branch = Some("feat/y".to_string());
    let status = world.run(req).await;
    assert_eq!(stop_of(&status).code, StopCode::BranchExists, "{status:?}");
    assert_eq!(status.done, [Doing::Check, Doing::Branch, Doing::Commit]);
    assert_eq!(world.there("acme/shop", "feat/y"), main);
}

/// Over ssh and over https it is the same place, so it is asked.
#[tokio::test]
async fn another_address_of_the_same_place_is_asked_too() {
    let world = World::new();
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    world.ada_pushes("feat/x", "hers.txt");
    let other = "ssh://git@github.com/acme/shop.git";
    git(
        &world.shop,
        &["remote", "set-url", "--push", "origin", other],
    );
    world.pushed_before("origin");
    write(&world.shop, "a.txt", "two\n");
    stops_at(&world, world.request().await, StopCode::Diverged).await;
}

/// The person's commits stay theirs when a `.mailmap` gives them another name.
#[tokio::test]
async fn a_mailmap_makes_nobody_somebody_else() {
    let world = World::new();
    write(
        &world.shop,
        ".mailmap",
        "Mona Lisa <mona@work.invalid> <mona@example.invalid>\n",
    );
    world.commits("names");
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    write(&world.shop, "a.txt", "two\n");
    assert!(world.next().await.stops.is_empty());
}
