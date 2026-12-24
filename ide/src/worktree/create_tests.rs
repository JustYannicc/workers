use super::*;

fn sh(cwd: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit(cwd: &Path, file: &str, message: &str) -> String {
    std::fs::write(cwd.join(file), message).unwrap();
    sh(cwd, &["add", file]);
    sh(cwd, &["commit", "-q", "-m", message]);
    sh(cwd, &["rev-parse", "HEAD"])
}

/// A remote with one commit on `main`, and a clone of it.
struct Repos {
    dir: tempfile::TempDir,
    remote: PathBuf,
    repo: PathBuf,
}

fn repos() -> Repos {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let (remote, repo) = (top.join("remote"), top.join("repo"));
    std::fs::create_dir(&remote).unwrap();
    sh(&remote, &["init", "-q", "-b", "main"]);
    commit(&remote, "base.txt", "base");
    sh(&top, &["clone", "-q", "remote", "repo"]);
    Repos { dir, remote, repo }
}

fn cfg() -> Arc<ShellConfig> {
    let mut cfg = ShellConfig::default();
    cfg.fs.allow_unjailed = true;
    Arc::new(cfg)
}

fn ask(path: &Path, branch: Option<&str>) -> CreateRequest {
    CreateRequest {
        path: path.to_string_lossy().into_owned(),
        branch: branch.map(str::to_string),
        base: None,
        from_remote: true,
    }
}

#[tokio::test]
async fn starts_from_the_remotes_newest_commit_not_the_local_branch() {
    let r = repos();
    let newest = commit(&r.remote, "new.txt", "new on the remote");
    let old = sh(&r.repo, &["rev-parse", "main"]);

    let made = create(ask(&r.repo, Some("feat/a")), cfg(), None)
        .await
        .unwrap();

    let folder = PathBuf::from(&made.path);
    assert_eq!(folder, r.repo.with_file_name("repo.feat-a"));
    assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), newest);
    assert_eq!(made.commit.as_deref(), Some(newest.as_str()));
    assert_eq!(made.base.as_deref(), Some("origin/main"));
    assert_eq!((made.created, made.note), (true, None));
    assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
    // The person's own branch stays where it was, and a plain push of the
    // new one does not aim at `main`.
    assert_eq!(sh(&r.repo, &["rev-parse", "main"]), old);
    assert_eq!(
        sh(&r.repo, &["config", "--default", "", "branch.feat/a.merge"]),
        ""
    );
}

#[tokio::test]
async fn from_remote_false_starts_from_what_is_here() {
    let r = repos();
    commit(&r.remote, "new.txt", "new on the remote");
    let here = sh(&r.repo, &["rev-parse", "main"]);
    let mut req = ask(&r.repo, Some("a"));
    req.from_remote = false;
    let made = create(req, cfg(), None).await.unwrap();
    assert_eq!((made.commit, made.base), (Some(here), Some("main".into())));
}

#[tokio::test]
async fn local_commits_the_remote_lacks_are_named() {
    let r = repos();
    commit(&r.repo, "mine.txt", "not pushed");
    let made = create(ask(&r.repo, Some("a")), cfg(), None).await.unwrap();
    let note = made.note.unwrap();
    assert!(
        note.contains("a commit here that is not in origin/main"),
        "{note}"
    );
    assert!(!Path::new(&made.path).join("mine.txt").exists());
}

#[tokio::test]
async fn an_unreachable_remote_still_gives_a_worktree_and_says_so() {
    let r = repos();
    let gone = "https://user:hunter2@127.0.0.1:9/x.git";
    sh(&r.repo, &["remote", "set-url", "origin", gone]);
    let made = create(ask(&r.repo, Some("a")), cfg(), None).await.unwrap();
    let note = made.note.unwrap();
    assert!(note.contains("could not be reached"), "{note}");
    assert!(!note.contains("hunter2"), "{note}");
}

#[tokio::test]
async fn a_repository_without_a_remote_uses_its_default_branch() {
    let r = repos();
    sh(&r.remote, &["switch", "-q", "-c", "side"]);
    commit(&r.remote, "side.txt", "side");
    let main = sh(&r.remote, &["rev-parse", "main"]);
    let made = create(ask(&r.remote, None), cfg(), None).await.unwrap();
    assert!(made.branch.starts_with("chat-"), "{}", made.branch);
    assert_eq!((made.commit, made.base), (Some(main), Some("main".into())));
}

#[tokio::test]
async fn an_existing_branch_is_opened_and_its_worktree_given_back() {
    let r = repos();
    sh(&r.repo, &["branch", "topic"]);
    let first = create(ask(&r.repo, Some("topic")), cfg(), None)
        .await
        .unwrap();
    assert_eq!((first.created, first.base), (true, None));
    // Also when asked from inside another worktree.
    let again = create(ask(Path::new(&first.path), Some("topic")), cfg(), None)
        .await
        .unwrap();
    assert_eq!((again.created, &again.path), (false, &first.path));

    sh(&r.repo, &["branch", "taken"]);
    let mut req = ask(&r.repo, Some("taken"));
    req.base = Some("main".into());
    assert!(
        create(req, cfg(), None)
            .await
            .unwrap_err()
            .message
            .contains("exists already")
    );
}

#[tokio::test]
async fn two_callers_at_once_end_with_one_whole_worktree() {
    let r = repos();
    let cfg = cfg();
    let (a, b) = tokio::join!(
        create(ask(&r.repo, Some("same")), cfg.clone(), None),
        create(ask(&r.repo, Some("same")), cfg.clone(), None)
    );
    assert_eq!(
        [&a, &b].iter().filter(|r| r.is_ok()).count(),
        1,
        "{a:?} {b:?}"
    );
    let made = a.or(b).unwrap();
    assert_eq!(sh(Path::new(&made.path), &["status", "--porcelain"]), "");
    assert_eq!(
        sh(Path::new(&made.path), &["branch", "--show-current"]),
        "same"
    );
}

#[tokio::test]
async fn a_refusal_leaves_nothing_behind() {
    let r = repos();
    std::fs::create_dir(r.repo.with_file_name("repo.a")).unwrap();
    let err = create(ask(&r.repo, Some("a")), cfg(), None)
        .await
        .unwrap_err();
    assert_eq!(err.code, "S213");
    for name in ["@{-1}", "-x", "two words"] {
        assert!(
            create(ask(&r.repo, Some(name)), cfg(), None).await.is_err(),
            "{name}"
        );
    }
    for base in ["no-such-ref", "--detach"] {
        let mut req = ask(&r.repo, Some("b"));
        req.base = Some(base.into());
        let err = create(req, cfg(), None).await.unwrap_err();
        assert!(err.message.contains("not a commit"), "{}", err.message);
    }
    assert_eq!(
        sh(&r.repo, &["branch", "--format=%(refname:short)"]),
        "main"
    );
}

/// A chat that only prefers a worktree tells these apart by the code.
#[tokio::test]
async fn a_folder_that_can_have_no_worktree_says_so_by_its_code() {
    let r = repos();
    let plain = create(ask(r.dir.path(), None), cfg(), None)
        .await
        .unwrap_err();
    assert_eq!(plain.code, "S223");
    let empty = r.dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    sh(&empty, &["init", "-q", "-b", "main"]);
    let unborn = create(ask(&empty, None), cfg(), None).await.unwrap_err();
    assert_eq!(unborn.code, "S223", "{}", unborn.message);
}

#[tokio::test]
async fn goes_on_in_the_same_subfolder_when_the_worktree_has_it() {
    let r = repos();
    std::fs::create_dir_all(r.remote.join("web/app")).unwrap();
    commit(&r.remote, "web/app/a.txt", "a");
    for sub in ["web/app", "only-here"] {
        std::fs::create_dir_all(r.repo.join(sub)).unwrap();
    }
    let web = create(ask(&r.repo.join("web/app"), Some("a")), cfg(), None)
        .await
        .unwrap();
    assert_eq!(
        PathBuf::from(&web.folder),
        Path::new(&web.path).join("web/app")
    );
    let lost = create(ask(&r.repo.join("only-here"), Some("b")), cfg(), None)
        .await
        .unwrap();
    assert_eq!(lost.folder, lost.path);
    // From one worktree into another.
    let next = create(ask(Path::new(&web.folder), Some("c")), cfg(), None)
        .await
        .unwrap();
    assert!(next.folder.ends_with("repo.c/web/app"), "{}", next.folder);
}

#[tokio::test]
async fn a_folder_outside_the_host_roots_is_refused() {
    let r = repos();
    let mut cfg = ShellConfig::default();
    cfg.fs.host_roots = vec![r.repo.clone()];
    assert!(
        create(ask(&r.repo, Some("a")), Arc::new(cfg), None)
            .await
            .is_err()
    );
    assert!(!r.repo.with_file_name("repo.a").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_failing_hook_keeps_the_worktree_and_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let r = repos();
    let hook = r.repo.join(".git/hooks/post-checkout");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho it already exists >&2\nexit 3\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let made = create(ask(&r.repo, Some("a")), cfg(), None).await.unwrap();
    assert!(made.note.unwrap().contains("post-checkout hook failed"));
    assert!(Path::new(&made.path).join("base.txt").exists());
}

#[tokio::test]
async fn a_remote_branch_as_start_point_becomes_the_upstream() {
    let r = repos();
    sh(&r.remote, &["branch", "theirs"]);
    sh(&r.repo, &["fetch", "-q"]);
    let mut req = ask(&r.repo, Some("theirs"));
    (req.base, req.from_remote) = (Some("origin/theirs".into()), false);
    let made = create(req, cfg(), None).await.unwrap();
    let upstream = ["rev-parse", "--abbrev-ref", "@{upstream}"];
    assert_eq!(sh(Path::new(&made.path), &upstream), "origin/theirs");
}

#[tokio::test]
async fn a_submodule_gets_no_worktree_and_a_bare_repository_one_beside_it() {
    let r = repos();
    let remote = r.remote.to_string_lossy().into_owned();
    let allow = ["-c", "protocol.file.allow=always"];
    sh(
        &r.repo,
        &[&allow[..], &["submodule", "add", "-q", &remote, "mod"]].concat(),
    );
    let err = create(ask(&r.repo.join("mod"), Some("a")), cfg(), None)
        .await
        .unwrap_err();
    assert!(err.message.contains("submodule"), "{}", err.message);

    let bare = r.repo.with_file_name("proj.git");
    sh(
        &r.remote,
        &["clone", "-q", "--bare", ".", &bare.to_string_lossy()],
    );
    let made = create(ask(&bare, Some("feat/b")), cfg(), None)
        .await
        .unwrap();
    assert_eq!(
        PathBuf::from(made.path),
        r.repo.with_file_name("proj.feat-b")
    );
}

/// The first worktree leaves a checkout behind, the second is made of it. On
/// a disk that cannot share files both are plain ones, with the same result.
#[cfg(unix)]
#[tokio::test]
async fn a_worktree_from_the_kept_checkout_is_like_a_plain_one() {
    use std::os::unix::fs::PermissionsExt;
    let r = repos();
    std::fs::create_dir_all(r.repo.join(".git/hooks")).unwrap();
    let hook = r.repo.join(".git/hooks/post-checkout");
    std::fs::write(
        &hook,
        "#!/bin/sh\necho \"$1 $2 $3\" > \"$(git rev-parse --git-dir)/ran\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cache = Arc::new(CheckoutCache::new(r.repo.with_file_name("kept")));
    let first = create(ask(&r.repo, Some("a")), cfg(), Some(cache.clone()))
        .await
        .unwrap();
    cache.remember(Path::new(&first.path)).await;
    let newest = commit(&r.remote, "new.txt", "new on the remote");

    let made = create(ask(&r.repo, Some("feat/b")), cfg(), Some(cache))
        .await
        .unwrap();
    let folder = Path::new(&made.path);
    assert_eq!((made.created, made.note), (true, None));
    assert_eq!(sh(folder, &["rev-parse", "HEAD"]), newest);
    assert_eq!(sh(folder, &["branch", "--show-current"]), "feat/b");
    assert_eq!(sh(folder, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(folder.join("new.txt")).unwrap(),
        "new on the remote"
    );
    let ran = sh(folder, &["rev-parse", "--git-path", "ran"]);
    let ran = std::fs::read_to_string(folder.join(ran)).unwrap();
    assert_eq!(ran.trim(), format!("{} {newest} 1", "0".repeat(40)));
}
