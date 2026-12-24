//! A copy that a person makes of a held chat (`session::fork`).
use super::*;

// Prevents: a copy of a held chat, which has its words but no turn, starting
// with the default functions and in any folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copy_of_a_held_chat_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    let stack = ungated().await;
    foreign_session(&stack);
    stack.data.lock().unwrap().patch_meta = true;
    let send = |session_id: &str, options: Value| {
        let send = json!({ "session_id": session_id, "message": "go", "options": options });
        crate::functions::send::handle(&stack.deps, serde_json::from_value(send).unwrap())
    };
    let held = json!({
        "functions": { "allow": ["web::*"] },
        "metadata": { "fs_scope": { "root": root, "boundary": "workspace" } },
    });
    send("s1", held).await.unwrap();
    {
        // As a fork does it: the metadata and the harness, no turn.
        let mut data = stack.data.lock().unwrap();
        let copy = json!({
            "session_id": "s2", "harness": "acp-fake", "forked_from": "s1", "created_at": 1,
            "metadata": data.metadata.clone(),
        });
        data.sessions.insert("s2".into(), copy);
    }
    let elsewhere = json!({ "metadata": { "fs_scope": { "root": "/" } } });
    let elsewhere = send("s2", elsewhere).await;
    assert!(matches!(elsewhere, Err(HarnessError::InvalidRequest(_))));
    send("s2", json!({ "functions": { "allow": ["*"] } }))
        .await
        .unwrap();
    let copy = stack.record("s2").await;
    assert!(copy.held);
    assert_eq!(copy.functions.unwrap().allow, ["web::*"]);
    assert_eq!(copy.cwd.as_deref(), Some(root));
}
