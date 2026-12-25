//! What a person has in their checkout stays theirs.

use super::*;

const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";

/// A checkout with two changes in `a.txt`, of which only the first is staged,
/// and a new file.
fn partly_staged() -> World {
    let world = World::new();
    world.others.github(json!([]));
    write(&world.shop, "a.txt", LINES);
    write(&world.shop, "log.txt", "1\n");
    world.commits("lines");
    write(&world.shop, "a.txt", &LINES.replace('1', "one"));
    git(&world.shop, &["add", "a.txt"]);
    let both = LINES.replace('1', "one").replace('9', "nine");
    write(&world.shop, "a.txt", &both);
    write(&world.shop, "new.txt", "new\n");
    world
}

#[tokio::test]
async fn a_refused_commit_leaves_what_was_staged() {
    let world = partly_staged();
    script(&world.shop.join(".git/hooks/pre-commit"), "exit 1");
    let before = world.index();
    let status = world.run(world.request().await).await;
    assert_eq!(stop_of(&status).code, StopCode::HookFailed, "{status:?}");
    assert_eq!(world.index(), before);
    let untracked = git(&world.shop, &["ls-files", "--others"]);
    assert_eq!(untracked, "new.txt");
}

/// The same before the first commit.
#[tokio::test]
async fn a_refused_first_commit_leaves_what_was_staged() {
    let world = World::new();
    git(&world.shop, &["switch", "--quiet", "--orphan", "fresh"]);
    write(&world.shop, "b.txt", "b\n");
    git(&world.shop, &["add", "b.txt"]);
    write(&world.shop, "c.txt", "c\n");
    let hook = world.shop.join(".git/hooks/pre-commit");
    script(&hook, "exit 1");
    let staged = git(&world.shop, &["ls-files", "--stage"]);
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit]);
    assert_eq!(world.run(req.clone()).await.state, State::Failed);
    assert_eq!(git(&world.shop, &["ls-files", "--stage"]), staged);
    std::fs::remove_file(hook).unwrap();
    assert_eq!(world.run(req).await.state, State::Done);
    assert_eq!(git(&world.shop, &["status", "--porcelain"]), "");
}

/// The file itself is as in the last commit, so there is nothing to commit, and
/// the staged version isn't thrown away.
#[tokio::test]
async fn what_is_only_staged_stays_staged() {
    let world = World::new();
    write(&world.shop, "a.txt", "two\n");
    git(&world.shop, &["add", "a.txt"]);
    write(&world.shop, "a.txt", "one\n");
    let before = world.index();
    let next = world.next().await;
    assert_eq!((next.next, next.changes.count), (Next::None, 0));
    let status = world.run(world.request().await).await;
    assert_eq!(stop_of(&status).code, StopCode::NothingToDo);
    assert_eq!(world.index(), before);
}

#[tokio::test]
async fn a_formatting_hook_leaves_nothing_behind() {
    let world = partly_staged();
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        "sed s/nine/NINE/ a.txt > a.new && mv a.new a.txt && git add a.txt",
    );
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(git(&world.shop, &["status", "--porcelain"]), "");
    let held = git(&world.shop, &["show", "HEAD:a.txt"]);
    assert!(held.contains("one") && held.contains("NINE"), "{held}");
}

/// The commit is empty then, and what else is staged isn't part of it.
#[tokio::test]
async fn a_change_that_a_hook_takes_back_leaves_the_rest_staged() {
    let world = partly_staged();
    git(&world.shop, &["add", "new.txt"]);
    let before = world.index();
    write(&world.shop, "log.txt", "1  \n");
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        "echo 1 > log.txt; git add log.txt",
    );
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit]);
    req.files = Some(vec!["log.txt".to_string()]);
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(git(&world.shop, &["show", "--format=", "--name-only"]), "");
    assert_eq!(world.index(), before);
}

/// `git add -A` in a hook takes what the person left out.
#[tokio::test]
async fn a_file_nobody_chose_is_not_pushed_without_a_word() {
    let world = World::new();
    world.others.github(json!([]));
    let hook = world.shop.join(".git/hooks/pre-commit");
    script(&hook, "git add -A");
    write(&world.shop, "a.txt", "two\n");
    write(&world.shop, ".env", "TOKEN=hunter2\n");
    let before = world.head();
    let mut req = world.request().await;
    req.files = Some(vec!["a.txt".to_string()]);
    // A yes from before can't be about a file nobody has seen.
    req.allow = vec![Allow::UnexpectedFiles];
    let status = world.run(req).await;
    assert_eq!(status.state, State::Stopped, "{status:?}");
    assert_eq!(status.done, [Doing::Check, Doing::Commit]);
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::UnexpectedFiles);
    assert_eq!(stop.files, [".env"]);
    assert_ne!(world.head(), before);
    std::fs::remove_file(hook).unwrap();

    // It stays so, also when the commit is written anew or gets another branch.
    git(
        &world.shop,
        &["commit", "--quiet", "--amend", "-m", "again"],
    );
    git(&world.shop, &["switch", "--quiet", "-c", "feat/z"]);
    let next = world.next().await;
    assert_eq!(next.next, Next::PushOpen);
    assert_eq!(codes(&next.stops), [StopCode::UnexpectedFiles]);
    assert_eq!(next.stops[0].files, [".env"]);
    let status = world.run(world.request().await).await;
    assert_eq!(stop_of(&status).code, StopCode::UnexpectedFiles);
    assert_eq!(world.there("acme/shop", "feat/z"), None);

    let mut req = world.request().await;
    req.allow = vec![Allow::UnexpectedFiles];
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    let notes = command(&world.shop, &["config", "--get-all", unexpected::NOTES]).output();
    assert_eq!(notes.unwrap().stdout, b"");
}

/// Taken out of the commit, there is nothing left to ask.
#[tokio::test]
async fn a_file_that_is_taken_out_again_asks_no_more() {
    let world = World::new();
    world.others.github(json!([]));
    let hook = world.shop.join(".git/hooks/pre-commit");
    script(&hook, "git add -A");
    write(&world.shop, "a.txt", "two\n");
    write(&world.shop, ".env", "TOKEN=hunter2\n");
    let mut req = world.request().await;
    req.files = Some(vec!["a.txt".to_string()]);
    world.run(req).await;
    std::fs::remove_file(hook).unwrap();
    git(&world.shop, &["rm", "--quiet", "--cached", ".env"]);
    git(
        &world.shop,
        &["commit", "--quiet", "--amend", "-m", "again"],
    );
    let next = world.next().await;
    assert!(
        next.stops
            .iter()
            .all(|stop| stop.code == StopCode::SensitiveFiles)
    );
    assert_eq!(next.changes.files, [".env"]);
}

/// Folders that this checkout leaves out go when a file takes their place, and
/// git's status doesn't say so.
#[tokio::test]
async fn a_folder_nobody_sees_doesnt_go_without_a_word() {
    let world = World::new();
    write(&world.shop, "lib/b.txt", "b\n");
    write(&world.shop, "src/x.txt", "x\n");
    world.commits("folders");
    git(&world.shop, &["sparse-checkout", "set", "--cone", "src"]);
    write(&world.shop, "lib", "a file\n");
    let next = world.next().await;
    assert_eq!(next.changes.files, ["lib"]);
    let status = world.run(world.request().await).await;
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::UnexpectedFiles, "{status:?}");
    assert_eq!(stop.files, ["lib/b.txt"]);
    assert_eq!(world.there("acme/shop", "feat/x"), None);
}

/// The hook after the commit takes too long and is ended. The commit is made.
#[tokio::test]
async fn a_slow_hook_after_the_commit_changes_nothing() {
    let world = World::new();
    script(&world.shop.join(".git/hooks/post-commit"), "exec sleep 60");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.steps = Some(vec![Step::Commit, Step::Push]);
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.commit.unwrap().id, world.head());
}

/// git says it failed, and the branch is made.
#[tokio::test]
async fn a_hook_that_fails_after_a_switch_changes_nothing() {
    let world = World::new();
    script(&world.shop.join(".git/hooks/post-checkout"), "exit 1");
    write(&world.shop, "a.txt", "two\n");
    let mut req = world.request().await;
    req.new_branch = Some("feat/y".to_string());
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(world.there("acme/shop", "feat/y"), Some(world.head()));
}

#[tokio::test]
async fn a_remote_that_is_gone_by_then_is_named_so() {
    let world = World::new();
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        "git remote remove origin",
    );
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::ChangedMeanwhile);
    assert_eq!(
        stop.message,
        "There is no remote to push to any more. Nothing was pushed."
    );
}

/// The hook runs once, whatever it prints.
#[tokio::test]
async fn a_hook_that_talks_about_the_lock_runs_once() {
    let world = World::new();
    let runs = world.root.join("runs");
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        &format!("echo x >> '{}'; echo index.lock >&2", runs.display()),
    );
    // The hook is content, and git then isn't.
    git(&world.shop, &["config", "commit.gpgsign", "true"]);
    git(&world.shop, &["config", "gpg.program", "false"]);
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(stop_of(&status).code, StopCode::CommitFailed, "{status:?}");
    assert_eq!(std::fs::read_to_string(runs).unwrap(), "x\n");
}

/// Another git holds the lock, and it is switching the branch.
#[tokio::test]
async fn a_switch_during_the_wait_stops_the_commit() {
    let world = World::new();
    git(&world.shop, &["branch", "--quiet", "other"]);
    write(&world.shop, "a.txt", "two\n");
    let before = world.head();
    let req = world.request().await;
    let lock = world.shop.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let id = world.start(req).await;
    let run = || world.publisher.runs.by_id(&id).unwrap();
    while run().step != Doing::Commit && run().state == State::Running {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    git(&world.shop, &["symbolic-ref", "HEAD", "refs/heads/other"]);
    std::fs::remove_file(lock).unwrap();
    let status = world.end_of(&id).await;
    assert_eq!(
        stop_of(&status).code,
        StopCode::ChangedMeanwhile,
        "{status:?}"
    );
    assert_eq!(world.head(), before);
    assert_eq!(world.there("acme/shop", "feat/x"), None);
}

/// A hook switches after the commit: what is checked out then isn't pushed.
#[tokio::test]
async fn a_switch_after_the_commit_stops_the_push() {
    let world = World::new();
    script(
        &world.shop.join(".git/hooks/post-commit"),
        "git switch --quiet -c elsewhere",
    );
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::ChangedMeanwhile, "{status:?}");
    assert!(stop.message.contains("elsewhere"), "{}", stop.message);
    assert_eq!(world.there("acme/shop", "feat/x"), None);
}

#[tokio::test]
async fn what_a_commit_of_files_cannot_say_is_left_to_the_person() {
    let world = World::new();
    write(&world.shop, "foo", "a file\n");
    write(&world.shop, "kept.txt", "kept\n");
    world.commits("two files");
    std::fs::remove_file(world.shop.join("foo")).unwrap();
    write(&world.shop, "foo/y", "in a folder\n");
    git(&world.shop, &["rm", "--quiet", "--cached", "kept.txt"]);
    let before = world.index();
    for (files, code, about) in [
        (vec!["foo", "foo/y"], StopCode::CommitFailed, "foo"),
        (vec!["foo/y"], StopCode::CommitFailed, "foo"),
        (vec!["kept.txt"], StopCode::CommitFailed, "kept.txt"),
    ] {
        let mut req = world.request().await;
        req.steps = Some(vec![Step::Commit]);
        req.files = Some(files.into_iter().map(String::from).collect());
        let status = world.run(req).await;
        let stop = stop_of(&status);
        assert_eq!(
            (stop.code, stop.files.as_slice()),
            (code, &[about.to_string()][..])
        );
        assert!(stop.message.ends_with("Commit that by hand first."));
        assert_eq!(world.index(), before);
    }
}

/// In a clone whose settings fetch into the branches themselves.
#[tokio::test]
async fn asking_the_remote_moves_no_local_branch() {
    let world = World::new();
    let shop = &world.shop;
    git(
        shop,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/heads/*",
        ],
    );
    git(shop, &["switch", "--quiet", "main"]);
    git(
        shop,
        &["commit", "--quiet", "--allow-empty", "-m", "not pushed"],
    );
    let main = world.head();
    git(shop, &["switch", "--quiet", "feat/x"]);
    write(shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert!(status.done.contains(&Doing::Push), "{status:?}");
    assert_eq!(git(shop, &["rev-parse", "main"]), main);
}

/// Looking is free for an agent, so it runs no program the settings name.
#[tokio::test]
async fn looking_checks_no_signature() {
    let world = World::new();
    let shop = &world.shop;
    let ran = world.root.join("ran");
    let program = world.root.join("gpg.sh");
    script(&program, &format!("touch '{}'; exit 1", ran.display()));
    write(shop, "a.txt", "two\n");
    world.commits("two");
    let plain = git(shop, &["cat-file", "commit", "HEAD"]);
    let signature = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----";
    let signed = plain.replacen("\n\n", &format!("\n{signature}\n\n"), 1);
    write(&world.root, "signed", &format!("{signed}\n"));
    let from = world.root.join("signed").display().to_string();
    let id = git(shop, &["hash-object", "-t", "commit", "-w", &from]);
    git(shop, &["update-ref", "HEAD", &id]);
    git(shop, &["push", "--quiet", "origin", "feat/x"]);
    git(shop, &["config", "gpg.program", program.to_str().unwrap()]);
    git(shop, &["config", "log.showSignature", "true"]);
    assert_eq!(world.next().await.ahead, 0);
    assert!(!ran.exists());
    // The settings do name it.
    git(shop, &["log", "-1"]);
    assert!(ran.exists());
}
