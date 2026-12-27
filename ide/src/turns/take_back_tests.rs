use super::*;

fn holds(what: &str) -> State {
    State::Holds(what.to_string())
}

fn chain(sides: &[(State, State)]) -> Chain {
    let mut sides = sides.iter().map(|(before, after)| Side {
        path: "/w/a".into(),
        from: None,
        before: before.clone(),
        origin: None,
        mode: None,
        after: after.clone(),
        meanwhile: false,
        only_seen: false,
    });
    let mut chain = Chain::new(sides.next().unwrap());
    sides.for_each(|side| chain.then(side));
    chain
}

// Prevents: somebody's own edit overwritten because it stood between two turns or came
// after them, and a file cut down to something nobody kept.
#[test]
fn a_file_is_touched_only_while_it_is_as_the_turns_left_it() {
    use LeaveReason::{ChangedSince, NotKept, NotSeen};
    use TakeBackAction::{Leave, Nothing, Remove, Restore};
    let two = [(holds("a"), holds("b")), (holds("b"), holds("c"))];
    let theirs_between = [(holds("a"), holds("b")), (holds("x"), holds("c"))];
    let unseen_between = [(holds("a"), holds("b")), (State::Unknown, holds("c"))];
    let made = [(State::Missing, holds("b"))];
    let deleted = [(holds("a"), State::Missing)];
    let lost = [(State::Unknown, holds("b"))];
    let unseen = [(holds("a"), State::Unknown)];
    for (sides, now, action, reason) in [
        (&two[..], holds("c"), Restore, None),
        (&two[..], holds("x"), Leave, Some(ChangedSince)),
        (&two[..], State::Missing, Leave, Some(ChangedSince)),
        (&two[..], State::Unknown, Leave, Some(ChangedSince)),
        (&two[..], holds("a"), Nothing, None),
        // Its second change is undone already.
        (&two[..], holds("b"), Restore, None),
        (&theirs_between[..], holds("c"), Leave, Some(ChangedSince)),
        (&unseen_between[..], holds("c"), Leave, Some(ChangedSince)),
        (&made[..], holds("b"), Remove, None),
        (&made[..], holds("x"), Leave, Some(ChangedSince)),
        (&made[..], State::Missing, Nothing, None),
        (&deleted[..], State::Missing, Restore, None),
        (&deleted[..], holds("x"), Leave, Some(ChangedSince)),
        (&lost[..], holds("b"), Leave, Some(NotKept)),
        (&unseen[..], holds("b"), Leave, Some(NotSeen)),
    ] {
        assert_eq!(
            chain(sides).plan(&now),
            (action, reason),
            "{sides:?} {now:?}"
        );
    }
}

/// A folder whose turns are photographed like a chat's.
struct Work {
    _dir: tempfile::TempDir,
    root: PathBuf,
    log: Arc<TurnLog>,
}

impl Work {
    async fn new(files: &[(&str, &str)]) -> Self {
        Self::with_room(1024 * 1024, files).await
    }

    /// With a history that keeps at most `room` bytes.
    async fn with_room(room: u64, files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("work");
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let store = TurnStore::new(dir.path().join("turns"), room);
        let log = Arc::new(TurnLog::new(store.with_snapshot_min_free_bytes(0)));
        let work = Self {
            _dir: dir,
            root,
            log,
        };
        files.iter().for_each(|(name, body)| work.write(name, body));
        work
    }

    fn path(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    fn write(&self, name: &str, body: &str) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(name)).ok()
    }

    fn hook(&self, turn: &str) -> HookInput {
        HookInput {
            metadata: Some(json!({ "fs_scope": { "root": self.root } })),
            session_id: Some("s1".into()),
            turn_id: Some(turn.into()),
            ..HookInput::default()
        }
    }

    /// A turn that does `work` and is seen to change `changes`.
    async fn turn(&self, turn: &str, changes: &[(&str, &'static str)], work: impl FnOnce()) {
        self.log.on_turn_started("s1", turn).await.unwrap();
        self.log.on_pre_turn(self.hook(turn)).await;
        work();
        let changes = changes.iter().map(|(name, kind)| (self.path(name), *kind));
        let root = self.root.to_string_lossy().into_owned();
        let seen = self.log.fold_observed("s1", turn, &root, changes.collect());
        seen.await;
        self.log.on_post_turn(self.hook(turn)).await;
        self.log.on_turn_completed("s1", turn).await.unwrap();
    }

    async fn take_back(&self, turns: &[&str], apply: bool) -> TakeBackOutput {
        let input = TakeBackInput {
            session_id: "s1".into(),
            turn_ids: turns.iter().map(|turn| turn.to_string()).collect(),
            paths: None,
            apply,
        };
        self.log.take_back(&input, &|_| Ok(())).await.unwrap()
    }

    /// What the answer says, by name under the folder.
    fn said(&self, answer: &TakeBackOutput) -> Vec<(String, TakeBackAction)> {
        let name = |path: &str| rel_under(&self.root.to_string_lossy(), path).unwrap();
        let files = answer.files.iter();
        files.map(|file| (name(&file.path), file.action)).collect()
    }
}

fn said(files: &[(&str, TakeBackAction)]) -> Vec<(String, TakeBackAction)> {
    let owned = files
        .iter()
        .map(|(name, action)| (name.to_string(), *action));
    owned.collect()
}

// Prevents: a file change lost for good, a file somebody changed since overwritten,
// and a question that already changes something.
#[tokio::test]
async fn several_turns_go_back_as_one_and_that_can_be_undone() {
    use TakeBackAction::{Leave, Remove, Restore};
    let work = Work::new(&[("a", "a1"), ("theirs", "t1"), ("gone", "g1")]).await;
    work.turn("t1", &[("a", "modified"), ("new/n", "created")], || {
        work.write("a", "a2");
        work.write("new/n", "n1");
    })
    .await;
    let second = [
        ("a", "modified"),
        ("theirs", "modified"),
        ("gone", "deleted"),
    ];
    work.turn("t2", &second, || {
        work.write("a", "a3");
        work.write("theirs", "t2");
        std::fs::remove_file(work.root.join("gone")).unwrap();
    })
    .await;
    work.write("theirs", "my own words");

    let expected = said(&[
        ("a", Restore),
        ("gone", Restore),
        ("new/n", Remove),
        ("theirs", Leave),
    ]);
    let asked = work.take_back(&["t2", "t1", "t0"], false).await;
    assert_eq!(work.said(&asked), expected);
    assert_eq!(asked.files[3].reason, Some(LeaveReason::ChangedSince));
    assert_eq!(asked.incomplete_turns, ["t0"]);
    assert_eq!(asked.turn_id, None);
    assert!(asked.files.iter().all(|file| file.maybe_yours));
    assert!(
        work.log.store.blob_files().await.is_empty(),
        "asking makes no room by dropping what others keep"
    );
    assert_eq!(work.read("a").as_deref(), Some("a3"));

    let done = work.take_back(&["t2", "t1"], true).await;
    assert_eq!(work.said(&done), expected);
    assert_eq!(work.read("a").as_deref(), Some("a1"));
    assert_eq!(work.read("gone").as_deref(), Some("g1"));
    assert_eq!(work.read("new/n"), None);
    assert_eq!(work.read("theirs").as_deref(), Some("my own words"));

    let undo = done.turn_id.unwrap();
    let undone = work
        .log
        .revert("s1", &undo, None, &|_| Ok(()))
        .await
        .unwrap();
    assert_eq!((undone.reverted, undone.failed), (3, 0), "{undone:?}");
    assert_eq!(work.read("a").as_deref(), Some("a3"));
    assert_eq!(work.read("gone"), None);
    assert_eq!(work.read("new/n").as_deref(), Some("n1"));
}

// Prevents: a file that was taken back once and changed again counted as somebody's
// own edit.
#[tokio::test]
async fn a_second_time_is_not_stopped_by_the_first() {
    let work = Work::new(&[("a", "a1")]).await;
    work.turn("t1", &[("a", "modified")], || work.write("a", "a2"))
        .await;
    work.take_back(&["t1"], true).await;
    work.turn("t2", &[("a", "modified")], || work.write("a", "a3"))
        .await;
    let again = work.take_back(&["t1", "t2"], true).await;
    assert_eq!(work.said(&again), said(&[("a", TakeBackAction::Restore)]));
    assert_eq!(work.read("a").as_deref(), Some("a1"));
}

// Prevents: a folder an agent deleted of which only the name comes back into the
// answer, and a script or a link that comes back as a plain file.
#[cfg(unix)]
#[tokio::test]
async fn a_deleted_folder_comes_back_with_what_was_in_it() {
    use std::os::unix::fs::PermissionsExt;
    let work = Work::new(&[("tools/run.sh", "#!/bin/sh\n"), ("tools/in/b", "b1")]).await;
    let script = work.root.join("tools/run.sh");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("run.sh", work.root.join("tools/link")).unwrap();
    work.turn("t1", &[("tools", "deleted")], || {
        std::fs::remove_dir_all(work.root.join("tools")).unwrap();
    })
    .await;
    let done = work.take_back(&["t1"], true).await;
    let back = TakeBackAction::Restore;
    let expected = [
        ("tools/in/b", back),
        ("tools/link", back),
        ("tools/run.sh", back),
    ];
    assert_eq!(work.said(&done), said(&expected), "{done:?}");
    assert_eq!(work.read("tools/in/b").as_deref(), Some("b1"));
    let mode = std::fs::metadata(&script).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);
    let link = std::fs::read_link(work.root.join("tools/link")).unwrap();
    assert_eq!(link, Path::new("run.sh"));
}

// Prevents: a moved file that is removed where it is now, while the place it came from
// can't get it back: then it is nowhere.
#[tokio::test]
async fn a_moved_file_goes_only_when_it_is_back_where_it_was() {
    use TakeBackAction::{Leave, Remove, Restore};
    for taken in [false, true] {
        let work = Work::new(&[("a", "a1")]).await;
        work.turn("t1", &[("b", "created")], || {
            std::fs::rename(work.root.join("a"), work.root.join("b")).unwrap();
        })
        .await;
        let moved = work.log.update("s1", |record| {
            let file = &mut record.turns[0].files[0];
            file.kind = "moved".into();
            file.from = Some(work.path("a"));
        });
        moved.await.unwrap();
        if taken {
            work.write("a", "something new");
        }
        let done = work.take_back(&["t1"], true).await;
        if taken {
            assert_eq!(work.said(&done), said(&[("a", Leave), ("b", Leave)]));
            assert_eq!(done.files[1].reason, Some(LeaveReason::MovedHere));
            assert_eq!(work.read("b").as_deref(), Some("a1"));
        } else {
            assert_eq!(work.said(&done), said(&[("a", Restore), ("b", Remove)]));
            assert_eq!(work.read("a").as_deref(), Some("a1"));
            assert_eq!(work.read("b"), None);
        }
    }
}

// Prevents: a file changed that the person wasn't shown, since a sub-agent of the part
// they leave still worked.
#[tokio::test]
async fn only_what_the_person_was_shown_is_touched() {
    let work = Work::new(&[("a", "a1"), ("b", "b1")]).await;
    let both = [("a", "modified"), ("b", "modified")];
    work.turn("t1", &both, || {
        work.write("a", "a2");
        work.write("b", "b2");
    })
    .await;
    let input = TakeBackInput {
        session_id: "s1".into(),
        turn_ids: vec!["t1".into()],
        paths: Some(vec![work.path("a")]),
        apply: true,
    };
    let answer = work.log.take_back(&input, &|_| Ok(())).await.unwrap();
    assert_eq!(answer.files[1].reason, Some(LeaveReason::NotAsked));
    assert_eq!(work.read("a").as_deref(), Some("a1"));
    assert_eq!(work.read("b").as_deref(), Some("b2"));
}

// Prevents: a file the operator keeps the IDE out of changed through its history.
#[tokio::test]
async fn what_the_ide_may_not_touch_stays() {
    let work = Work::new(&[("a", "a1")]).await;
    work.turn("t1", &[("a", "modified")], || work.write("a", "a2"))
        .await;
    let input = TakeBackInput {
        session_id: "s1".into(),
        turn_ids: vec!["t1".into()],
        paths: None,
        apply: true,
    };
    let denied = |_: &str| Err("denied".to_string());
    let answer = work.log.take_back(&input, &denied).await.unwrap();
    assert_eq!(answer.files[0].reason, Some(LeaveReason::NotAllowed));
    assert_eq!(work.read("a").as_deref(), Some("a2"));
}

// Prevents: a person's own words lost, because the photo of the turn was taken again
// after they wrote them.
#[tokio::test]
async fn an_edit_from_before_a_later_photo_stays() {
    let work = Work::new(&[("a", "a1")]).await;
    work.turn("t1", &[("a", "modified")], || work.write("a", "a2"))
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    work.write("a", "my own words");
    // Its sub-agent ends now.
    work.log.on_post_turn(work.hook("t1")).await;
    let answer = work.take_back(&["t1"], true).await;
    assert_eq!(answer.files[0].reason, Some(LeaveReason::NotSeen));
    assert_eq!(work.read("a").as_deref(), Some("my own words"));
}

// Prevents: a file in a repository of its own, which the trees don't hold, taken for
// one the turn made, and deleted.
#[tokio::test]
async fn a_file_the_trees_leave_out_is_not_taken_for_a_new_one() {
    let work = Work::new(&[("a", "a1"), ("sub/b", "b1")]).await;
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        let git = git.args(["-c", "user.name=x", "-c", "user.email=x@x"]);
        let done = git.args(args).current_dir(work.root.join("sub")).output();
        assert!(done.unwrap().status.success());
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["-c", "commit.gpgsign=false", "commit", "-qm", "x"]);
    for kind in ["modified", "created"] {
        work.turn(kind, &[("sub/b", kind)], || work.write("sub/b", kind))
            .await;
        let answer = work.take_back(&[kind], true).await;
        assert_eq!(answer.files[0].reason, Some(LeaveReason::NotKept), "{kind}");
        assert_eq!(work.read("sub/b").as_deref(), Some(kind));
        let reverted = work
            .log
            .revert("s1", kind, None, &|_| Ok(()))
            .await
            .unwrap();
        assert_eq!(reverted.failed, 1, "{reverted:?}");
        assert_eq!(work.read("sub/b").as_deref(), Some(kind));
    }
}

// Prevents: one of two files with the same content read as one that wasn't there.
#[tokio::test]
async fn files_with_the_same_content_all_come_back() {
    let names = ["a", "b", "c"];
    let work = Work::new(&names.map(|name| (name, ""))).await;
    let changes = names.map(|name| (name, "modified"));
    work.turn("t1", &changes, || {
        names.iter().for_each(|name| work.write(name, "more"));
    })
    .await;
    let done = work.take_back(&["t1"], true).await;
    let back = names.map(|name| (name, TakeBackAction::Restore));
    assert_eq!(work.said(&done), said(&back));
    names
        .iter()
        .for_each(|name| assert_eq!(work.read(name).as_deref(), Some("")));
}

// Prevents: a file that is nowhere any more, since a folder or another file stands
// where it was moved from.
#[tokio::test]
async fn what_can_not_go_back_to_its_place_stays_where_it_is() {
    use TakeBackAction::Leave;
    let work = Work::new(&[("notes", "n1"), ("todo", "t1")]).await;
    let changes = [
        ("notes", "deleted"),
        ("notes.md", "created"),
        ("todo", "deleted"),
        ("todo.md", "created"),
    ];
    // As `mv` in a shell: nothing says that it was a move.
    work.turn("t1", &changes, || {
        std::fs::rename(work.root.join("notes"), work.root.join("notes.md")).unwrap();
        std::fs::rename(work.root.join("todo"), work.root.join("todo.md")).unwrap();
    })
    .await;
    work.write("notes/mine", "mine");
    work.write("todo", "mine too");
    let done = work.take_back(&["t1"], true).await;
    let all = changes.map(|(name, _)| (name, Leave));
    assert_eq!(work.said(&done), said(&all));
    assert_eq!(done.files[1].reason, Some(LeaveReason::MovedHere));
    assert_eq!(done.files[3].reason, Some(LeaveReason::MovedHere));
    assert_eq!(work.read("notes.md").as_deref(), Some("n1"));
    assert_eq!(work.read("todo.md").as_deref(), Some("t1"));
    assert_eq!(done.turn_id, None);
}

// Prevents: a folder that can't come back because a file stands in its place.
#[tokio::test]
async fn a_folder_replaced_by_a_file_comes_back() {
    let work = Work::new(&[("d/x", "x1")]).await;
    work.turn("t1", &[("d/x", "deleted"), ("d", "created")], || {
        std::fs::remove_dir_all(work.root.join("d")).unwrap();
        work.write("d", "a file now");
    })
    .await;
    let done = work.take_back(&["t1"], true).await;
    let both = [
        ("d", TakeBackAction::Remove),
        ("d/x", TakeBackAction::Restore),
    ];
    assert_eq!(work.said(&done), said(&both), "{done:?}");
    assert_eq!(work.read("d/x").as_deref(), Some("x1"));
}

// Prevents: going back a second time, further, that leaves the files of the first.
#[tokio::test]
async fn going_back_further_later_takes_the_rest_back() {
    let work = Work::new(&[("a", "a1")]).await;
    work.turn("t1", &[("a", "modified")], || work.write("a", "a2"))
        .await;
    work.turn("t2", &[("a", "modified")], || work.write("a", "a3"))
        .await;
    work.take_back(&["t2"], true).await;
    assert_eq!(work.read("a").as_deref(), Some("a2"));
    let done = work.take_back(&["t1"], true).await;
    assert_eq!(work.said(&done), said(&[("a", TakeBackAction::Restore)]));
    assert_eq!(work.read("a").as_deref(), Some("a1"));
}

// Prevents: an undo that brings a script back that doesn't run and a link as a text, or
// that overwrites what the person wrote after going back.
#[cfg(unix)]
#[tokio::test]
async fn undoing_brings_back_what_it_was_and_leaves_newer_words() {
    use std::os::unix::fs::PermissionsExt;
    let work = Work::new(&[("a", "a1")]).await;
    let changes = [
        ("a", "modified"),
        ("link", "created"),
        ("run.sh", "created"),
    ];
    work.turn("t1", &changes, || {
        work.write("a", "a2");
        work.write("run.sh", "#!/bin/sh\n");
        let bits = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(work.root.join("run.sh"), bits).unwrap();
        std::os::unix::fs::symlink("run.sh", work.root.join("link")).unwrap();
    })
    .await;
    let undo = work.take_back(&["t1"], true).await.turn_id.unwrap();
    assert_eq!(work.read("run.sh"), None);
    work.write("a", "my own words");
    let undone = work
        .log
        .revert("s1", &undo, None, &|_| Ok(()))
        .await
        .unwrap();
    assert_eq!((undone.reverted, undone.failed), (2, 1), "{undone:?}");
    assert_eq!(work.read("a").as_deref(), Some("my own words"));
    let mode = std::fs::metadata(work.root.join("run.sh"))
        .unwrap()
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o700);
    let link = std::fs::read_link(work.root.join("link")).unwrap();
    assert_eq!(link, Path::new("run.sh"));
}

// Prevents: a file changed of which the history had no room for a copy.
#[tokio::test]
async fn without_room_for_a_copy_nothing_is_touched() {
    let (old, new) = ("o".repeat(40), "n".repeat(40));
    let work = Work::with_room(50, &[("a", &old)]).await;
    work.turn("t1", &[("a", "modified")], || work.write("a", &new))
        .await;
    let answer = work.take_back(&["t1"], true).await;
    assert_eq!(answer.files[0].reason, Some(LeaveReason::Failed));
    assert_eq!(answer.turn_id, None);
    assert_eq!(work.read("a"), Some(new));
}
