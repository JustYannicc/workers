//! iii's functions as tools (`chat_tools.rs`) through a restart on the
//! sign-in, on [`Live`]'s Claude Code.

use super::*;
use crate::cli::chat_tools::Given;

// Prevents: a person asked twice for one call after a sign-in error: by Claude
// Code and by the approval gate.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_on_its_sign_in_leaves_the_question_to_the_gate() {
    let mut live = Live::new();
    let mut config = live.w.config.clone();
    config.chat_tools = true;
    live.w = Worker::with_accounts(
        iii_sdk::IIIClient::new("ws://127.0.0.1:9"),
        config,
        live.w.accounts.clone(),
    );
    record_calls(&live.w);
    live.refused("Fix the login page.").await;
    let given = Some(Given {
        gated: true,
        address: "0123".into(),
        program: std::fs::canonicalize(&live.w.config.claude_bin).unwrap(),
    });
    let uuid = live
        .w
        .with("c1", |s| {
            s.launch.as_mut().unwrap().tools = given.clone();
            s.claude_session_id.clone()
        })
        .flatten()
        .unwrap();
    let cwd = crate::cli::worker::slug_for(&live.root.join("work").to_string_lossy());
    let projects = live.w.config.config_dir.join("projects").join(cwd);
    std::fs::create_dir_all(&projects).unwrap();
    std::fs::write(projects.join(format!("{uuid}.jsonl")), "{}\n").unwrap();
    live.w.end_turn("c1", "completed", json!({}), false).await;
    eventually("the turn runs again", || {
        live.typed() == pasted("Fix the login page.") + &pasted(RETRY_PROMPT)
    })
    .await;
    let settings = read(&live.w.config.conversation_settings_file("c1"));
    let settings: Value = serde_json::from_str(&settings).unwrap();
    assert_eq!(settings["permissions"]["allow"], json!(["mcp__iii-chat"]));
    let tools = live
        .w
        .with("c1", |s| s.launch.as_ref().unwrap().tools.clone());
    assert_eq!(tools, Some(given));
    assert!(
        (calls(&live.w).iter()).all(|(function, _)| !function.starts_with("harness::chat-key")),
        "nothing is asked before it starts"
    );
}
