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

/// It formats a file, and writes into another one that nobody chose.
#[tokio::test]
async fn a_formatting_hook_leaves_nothing_behind() {
    let world = partly_staged();
    script(
        &world.shop.join(".git/hooks/pre-commit"),
        "sed s/nine/NINE/ a.txt > a.new && mv a.new a.txt\n\
         echo 2 >> log.txt\ngit add a.txt log.txt",
    );
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(git(&world.shop, &["status", "--porcelain"]), "");
    let held = git(&world.shop, &["show", "HEAD:a.txt"]);
    assert!(held.contains("one") && held.contains("NINE"), "{held}");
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
