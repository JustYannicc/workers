//! Archiving a chat, on the mock engine of `ext_turn_tests.rs`.
use super::*;
use crate::chat_folders::EXEC_FN;
use crate::functions::ext_turn::{self, tests::Stack};
use crate::observed::envelope;

const AT: i64 = 1_000;
/// The chat's worktree, beside the project's checkout `/w/shop`.
const TREE: &str = "/w/shop.chat-1";
const GIT: &str = "/w/shop.chat-1\n/w/shop/.git\n/w/shop/.git/worktrees/shop.chat-1\n\n";

struct Shop {
    stack: Stack,
    /// Holds the projects file.
    _dir: tempfile::TempDir,
    project: Project,
}

impl Shop {
    /// A project with an `on_done` script, and its chat `s1` archived at [`AT`].
    async fn new() -> Self {
        let stack = Stack::new().await;
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = (*stack.deps.cfg().await).clone();
        cfg.projects_file_path = dir.path().join("projects.json").to_string_lossy().into();
        let path = cfg.projects_file_path.clone();
        crate::configuration::apply_config(&stack.deps.config, cfg).await;
        let new = crate::projects::NewProject {
            name: "shop".into(),
            color: "teal".into(),
            folders: vec!["/w/shop".into()],
            account: None,
            autocompact: None,
            skip_permissions: None,
            worktree: None,
            scripts: Some(vec![
                json!({ "id": "check", "name": "Check", "command": "make check" }),
                json!({ "id": "bye", "name": "Bye", "command": "make down", "on_done": true }),
            ]),
        };
        let project = stack.deps.projects.create(&path, new, None).await;
        let shop = Self {
            stack,
            _dir: dir,
            project: project.unwrap().project,
        };
        shop.confirm("make down").await;
        shop.git(GIT);
        shop.answer(EXEC_BG_FN, json!({ "job_id": "j", "argv": [] }));
        let chat = shop.chat("s1", TREE, Some(AT));
        shop.store(&chat);
        shop
    }

    fn answer(&self, function: &str, value: Value) {
        let mut data = self.stack.data.lock().unwrap();
        data.answers.insert(function.into(), value);
    }

    /// The person's yes to the `on_done` script.
    async fn confirm(&self, command: &str) {
        let seen = json!({ "project_id": self.project.id,
            "scripts": [{ "id": "bye", "command": command, "on_done": true }] });
        let seen = serde_json::from_value(seen).unwrap();
        let yes = crate::confirmed_scripts::confirm(&self.stack.deps, seen);
        let press = crate::confirmed_scripts::tests::a_press();
        iii_sdk::scope(press, yes).await.unwrap();
    }

    fn git(&self, stdout: &str) {
        self.answer(EXEC_FN, json!({ "exit_code": 0, "stdout": stdout }));
    }

    fn chat(&self, id: &str, folder: &str, archived_at: Option<i64>) -> Value {
        let mut metadata = json!({ "project_id": self.project.id, "fs_scope": { "root": folder } });
        if let Some(at) = archived_at {
            metadata["archived_at"] = json!(at);
        }
        json!({ "session_id": id, "metadata": metadata })
    }

    /// Store the chat `s1`, the only one there is.
    fn store(&self, chat: &Value) {
        let mut data = self.stack.data.lock().unwrap();
        data.sessions.insert("s1".into(), chat.clone());
        drop(data);
        self.others(vec![]);
    }

    /// The sessions besides `s1`.
    fn others(&self, mut sessions: Vec<Value>) {
        let chat = self.stack.data.lock().unwrap().sessions["s1"].clone();
        sessions.push(chat);
        self.answer("session::list", json!({ "sessions": sessions }));
    }

    /// The last turn another harness ran for a session.
    fn turn(&self, session_id: &str, status: &str) {
        let key = (ext_turn::SCOPE.to_string(), session_id.to_string());
        let mut data = self.stack.data.lock().unwrap();
        data.state.insert(key, json!({ "status": status }));
    }

    /// `session::on-meta-updated`, written at `timestamp`, as it is delivered.
    async fn meta_updated(&self, archived_at: Option<i64>, timestamp: i64) -> bool {
        let mut event = self.chat("s1", TREE, archived_at);
        event["timestamp"] = json!(timestamp);
        let delivered = envelope(ON_META_UPDATED_FN, event);
        let delivered = serde_json::from_value(delivered).unwrap();
        let Some(event) = archiving(delivered) else {
            return false;
        };
        run(&self.stack.deps, &event.session_id, event.timestamp)
            .await
            .unwrap()
    }

    async fn archive(&self) -> bool {
        self.meta_updated(Some(AT), AT).await
    }

    fn jobs(&self) -> Vec<Value> {
        self.stack.calls(EXEC_BG_FN)
    }
}

// Prevents: a script that runs twice (two harnesses, an event delivered
// again), in the wrong folder, or without the names the console's scripts use.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn archiving_a_chat_runs_the_projects_done_script_once() {
    let shop = Shop::new().await;
    assert!(shop.archive().await);
    assert!(!shop.archive().await);
    let jobs = shop.jobs();
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        json!({
            "job_id": "done-script-s1-1000",
            "command": "sh",
            "args": ["-c", "make down"],
            "cwd": TREE,
            "env": { "III_WORKTREE_DIR": TREE, "III_PROJECT_DIR": "/w/shop" },
        })
    );

    // Archived again later: a new archiving. Once the chat is deleted, nothing
    // of it is kept.
    shop.store(&shop.chat("s1", TREE, Some(AT + 5)));
    assert!(shop.meta_updated(Some(AT + 5), AT + 5).await);
    assert_eq!(shop.jobs().len(), 2);
    forget(&shop.stack.deps, "s1", 1000).await.unwrap();
    let state = crate::state::state_get(&shop.stack.deps.iii, SCOPE, "s1", 1000).await;
    assert!(state.unwrap().is_null());
}

// Prevents: a command that runs before a person has seen it, one that changed
// since they said yes, and one whose yes nobody can read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_done_script_runs_only_with_a_persons_yes() {
    let shop = Shop::new().await;
    let deps = &shop.stack.deps;
    let changed = json!({ "id": shop.project.id, "scripts": [
        { "id": "bye", "name": "Bye", "command": "make down --all", "on_done": true }] });
    let changed = serde_json::from_value(changed).unwrap();
    crate::functions::projects::update(deps, changed)
        .await
        .unwrap();
    assert!(!shop.archive().await);

    shop.confirm("make down --all").await;
    let key = (
        crate::confirmed_scripts::SCOPE.to_string(),
        shop.project.id.clone(),
    );
    let row = {
        let mut data = shop.stack.data.lock().unwrap();
        data.state.insert(key.clone(), json!("unreadable")).unwrap()
    };
    assert!(!shop.archive().await);
    assert!(shop.jobs().is_empty());

    shop.stack.data.lock().unwrap().state.insert(key, row);
    assert!(shop.archive().await);
    assert_eq!(shop.jobs()[0]["args"][1], "make down --all");
}

// Prevents: a script that runs when an archived chat gets a new title, when a
// chat comes back, or for a chat imported as archived long ago.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_the_write_that_archives_runs_it() {
    let shop = Shop::new().await;
    assert!(!shop.meta_updated(Some(AT), AT + 1).await);
    assert!(!shop.meta_updated(None, AT).await);
    // Unarchived again before the event was read.
    shop.store(&shop.chat("s1", TREE, None));
    assert!(!shop.archive().await);
    assert!(shop.jobs().is_empty());
}

// Prevents: a clean-up script let loose on the person's own checkout.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_without_a_worktree_of_its_own_runs_nothing() {
    let shop = Shop::new().await;
    shop.git("/w/shop\n/w/shop/.git\n/w/shop/.git\n\n");
    assert!(!shop.archive().await);
    shop.answer(EXEC_FN, json!({ "exit_code": 128, "stdout": "" }));
    assert!(!shop.archive().await);
    shop.stack.data.lock().unwrap().answers.remove(EXEC_FN);
    assert!(!shop.archive().await);
    assert!(shop.jobs().is_empty());
}

// Prevents: a script that takes the worktree away under a second chat in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_last_open_chat_in_the_worktree_runs_it() {
    let shop = Shop::new().await;
    let inside = "/w/shop.chat-1/web";
    let archived_later = shop.chat("s2", inside, Some(AT + 1));
    for other in [shop.chat("s2", inside, None), archived_later] {
        shop.others(vec![other]);
        assert!(!shop.archive().await);
    }
    assert!(shop.jobs().is_empty());
    let mut sub_agent = shop.chat("s4", TREE, None);
    sub_agent["metadata"]["parent_session_id"] = json!("s1");
    let gone = vec![
        shop.chat("s2", inside, Some(AT - 1)),
        shop.chat("s3", "/w/shop.chat-10", None),
        sub_agent,
    ];
    shop.others(gone);
    assert!(shop.archive().await);
}

// Prevents: a script that takes the folder away under an agent that still
// writes in it, the chat's own or one of its sub-agents.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_script_waits_until_the_chat_has_stopped_working() {
    let shop = Shop::new().await;
    let mut sub_agent = shop.chat("s4", TREE, None);
    sub_agent["metadata"]["parent_session_id"] = json!("s1");
    shop.others(vec![sub_agent]);
    shop.turn("s4", "running");
    let ends = async {
        tokio::time::sleep(LOOK_AGAIN * 5).await;
        assert!(shop.jobs().is_empty());
        shop.turn("s4", "completed");
    };
    let (ran, ()) = tokio::join!(shop.archive(), ends);
    assert!(ran);
    assert_eq!(shop.jobs().len(), 1);
}

// Prevents: a script that takes the folder away under the agent of a chat that
// was archived first, or under another chat's sub-agent there; and one that
// runs twice because two harnesses waited.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_waits_for_every_agent_in_the_worktree_and_runs_once() {
    let first = |shop: &Shop| shop.chat("s2", "/w/shop.chat-1/web", Some(AT - 1));
    let foreign_sub_agent = |shop: &Shop| {
        let mut session = shop.chat("s2", TREE, None);
        session["metadata"]["parent_session_id"] = json!("elsewhere");
        session
    };
    for other in [first as fn(&Shop) -> Value, foreign_sub_agent] {
        let shop = Shop::new().await;
        shop.others(vec![other(&shop)]);
        shop.turn("s2", "running");
        let ends = async {
            tokio::time::sleep(LOOK_AGAIN * 5).await;
            assert!(shop.jobs().is_empty());
            shop.turn("s2", "completed");
        };
        let (one, two, ()) = tokio::join!(shop.archive(), shop.archive(), ends);
        assert!(one != two, "one of the two harnesses ran it");
        assert_eq!(shop.jobs().len(), 1);
    }
}

// Prevents: a script that never runs because the harness was started again
// while it waited.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_harness_that_starts_again_goes_on_waiting() {
    let shop = Shop::new().await;
    let deps = &shop.stack.deps;
    claims::wait(deps, "s1", AT).await.unwrap();
    let rows = claims::waiting(deps).await.unwrap();
    assert_eq!(rows.len(), 1);
    go_on(deps, &rows[0]).await;
    assert_eq!(shop.jobs().len(), 1);
    assert!(claims::waiting(deps).await.unwrap().is_empty());
    go_on(deps, &rows[0]).await;
    assert_eq!(shop.jobs().len(), 1);

    // Out of the archive by now: done with, and not looked at at each start.
    let shop = Shop::new().await;
    let deps = &shop.stack.deps;
    claims::wait(deps, "s1", AT).await.unwrap();
    shop.store(&shop.chat("s1", TREE, None));
    let rows = claims::waiting(deps).await.unwrap();
    go_on(deps, &rows[0]).await;
    assert!(shop.jobs().is_empty());
    assert!(claims::waiting(deps).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_that_never_stops_or_comes_back_runs_nothing() {
    let shop = Shop::new().await;
    let mut turn = crate::types::turn::tests::record();
    turn.session_id = "s1".into();
    turn.status = crate::types::turn::TurnStatus::Running;
    crate::state::put_turn(&shop.stack.deps.iii, &turn, 1000)
        .await
        .unwrap();
    assert!(!shop.archive().await);
    assert!(shop.jobs().is_empty());
    let waiting = claims::waiting(&shop.stack.deps).await.unwrap();
    assert!(waiting.is_empty(), "given up for good");

    // Taken out of the archive while its last turn was waited for.
    let shop = Shop::new().await;
    shop.turn("s1", "running");
    let comes_back = async {
        tokio::time::sleep(LOOK_AGAIN * 5).await;
        shop.store(&shop.chat("s1", TREE, None));
        shop.turn("s1", "completed");
    };
    let (ran, ()) = tokio::join!(shop.archive(), comes_back);
    assert!(!ran);
    assert!(shop.jobs().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_of_no_project_runs_nothing_and_a_failed_start_is_no_error() {
    let shop = Shop::new().await;
    shop.stack.data.lock().unwrap().answers.remove(EXEC_BG_FN);
    assert!(!shop.archive().await);
    assert_eq!(shop.jobs().len(), 1);

    let shop = Shop::new().await;
    let mut chat = shop.chat("s1", TREE, Some(AT));
    chat["metadata"]["project_id"] = json!("none");
    shop.store(&chat);
    assert!(!shop.archive().await);
    assert!(shop.jobs().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_script_gets_the_folders_the_consoles_scripts_get() {
    let shop = Shop::new().await;
    let below = "/w/shop.chat-1\n/w/shop/.git\n/w/shop/.git/worktrees/shop.chat-1\napi/\n";
    let mut project = shop.project.clone();
    let of = |project: &Project, folder: &str| {
        let place = place(folder, below, project).unwrap();
        (place.worktree, place.project)
    };
    let pair = |tree: &str, project: &str| (tree.to_string(), project.to_string());

    let chat = "/w/shop.chat-1/api";
    assert_eq!(of(&project, chat), pair(TREE, "/w/shop"));
    // Reached through a link: the worktree as the person picked it.
    assert_eq!(of(&project, "/l/chat/api"), pair("/l/chat", "/w/shop"));
    project.folders = vec!["/w/shop/api".into()];
    assert_eq!(of(&project, chat), pair(TREE, "/w/shop/api"));
    // A folder that holds several repositories: the repository's checkout.
    project.folders = vec!["/w".into()];
    assert_eq!(of(&project, chat), pair(TREE, "/w/shop"));
}

#[test]
fn only_a_done_scripts_end_is_logged() {
    let ended = |job_id: &str| {
        let event = json!({ "job_id": job_id, "argv": ["sh"], "status": "failed",
            "exit_code": null, "started_at_ms": 1, "finished_at_ms": 2, "duration_ms": 1 });
        on_job_finished(serde_json::from_value(envelope(ON_JOB_FINISHED_FN, event)).unwrap()).ok
    };
    assert!(ended("done-script-s1-1000"));
    assert!(!ended("job-1"));
}
