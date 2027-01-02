//! Run with the pinned CLI inside the runner's networkless container.
use super::*;

pub(super) const MAIN: &str = "gemini-4-neon";
pub(super) const SIDE: &str = "gemini-3.1-flash-lite";

pub(super) fn command(body: &Value, dir: &Path) -> Value {
    let names: Vec<_> = body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["functionDeclarations"].as_array())
        .flatten()
        .filter_map(|d| d["name"].as_str())
        .collect();
    assert!(
        names.contains(&"run_command"),
        "Antigravity tools {names:?}"
    );
    let command = format!(r#"{MAKE} && printf '%s' "$HOME" > command-home.txt"#);
    json!({"functionCall":{"name":"run_command","args":{
        "CommandLine":command,"Cwd":dir,"SafeToAutoRun":true,"WaitMsBeforeAsync":5000,
        "Description":"Write a marker"
    }}})
}

#[tokio::test]
#[ignore = "Antigravity 1.6.7 with a local Gemini endpoint"]
async fn gemini_without_an_account() {
    if std::env::var("REAL_AGENT").as_deref() != Ok("antigravity") {
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let state = Shared::default();
    let server = tokio::spawn(serve(listener, state.clone()));
    let real = boot("antigravity", url, Some(Duration::from_secs(2))).await;
    let s = &real.s;
    state.lock().unwrap().marker_dir = Some(s.folder.path().to_owned());
    let list = s.manager.models("fake").await.unwrap();
    let rows: Vec<_> = list["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["id"].as_str().unwrap().starts_with("iii-gateway/"))
        .collect();
    let picked = format!("iii-gateway/{MAIN}");
    let main = rows
        .iter()
        .find(|r| r["id"] == picked)
        .expect("the common Gemini model");
    assert!(main["display_name"].as_str().unwrap().contains("Full only"));
    let side = format!("iii-gateway/{SIDE}");
    assert!(rows.iter().all(|r| r["id"] == picked || r["id"] == side));
    let high = main["reasoning_efforts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["effort"] == "high");
    println!("Antigravity offers high for {MAIN}: {high}");
    real.on("full");
    for turn in ["first", "idle", "marker"] {
        if turn == "idle" {
            eventually("Antigravity stopped after idle", || async {
                s.manager
                    .list()
                    .await
                    .agents
                    .iter()
                    .any(|a| a.agent == "fake" && a.live_sessions == 0)
            })
            .await;
        }
        let before = state.lock().unwrap().posts.len();
        let done = profiles::message(&real, "chat", turn, MAIN, false, high).await;
        assert_eq!(done["status"], "completed", "Antigravity failed on {turn}");
        let gateway = state.lock().unwrap();
        let posts = &gateway.posts[before..];
        let main_path = format!("/v1beta/models/{MAIN}:");
        let side_path = format!("/v1beta/models/{SIDE}:");
        let listed = std::env::var_os("TOLD_NO_SIDE").is_none();
        assert!(
            posts
                .iter()
                .all(|(p, _)| p.starts_with(&main_path) || (listed && p.starts_with(&side_path)))
        );
        if turn == "first" {
            let saw_side = posts.iter().any(|(p, _)| p.starts_with(&side_path));
            assert_eq!(saw_side, listed, "unexpected side model routing");
        }
        let main: Vec<_> = posts
            .iter()
            .filter(|(p, _)| p.starts_with(&main_path) && !p.ends_with(":countTokens"))
            .map(|(_, body)| body)
            .collect();
        let body = main
            .iter()
            .find(|b| streams::has_tools(b))
            .expect("a generation with tools");
        if high {
            let level = body
                .pointer("/generationConfig/thinkingConfig/thinkingLevel")
                .and_then(Value::as_str);
            assert!(
                level.is_some_and(|v| v.eq_ignore_ascii_case("high")),
                "missing high effort on {turn}"
            );
        }
        if turn == "idle" {
            let contents = body["contents"].to_string();
            assert!(
                contents.contains("Chat answered.") && contents.contains("idle"),
                "lost the earlier reply"
            );
        }
        if turn == "marker" {
            assert!(made(s.folder.path()));
            let seen = std::fs::read_to_string(s.folder.path().join("command-home.txt")).unwrap();
            assert_eq!(seen, std::env::var("HOME").unwrap());
            println!("Antigravity's command kept the caller's HOME");
            assert!(
                main.iter()
                    .any(|b| b["contents"].to_string().contains("functionResponse"))
            );
        }
        assert!(
            json!(s.host.transcript("chat"))
                .to_string()
                .contains("Chat answered.")
        );
        println!(
            "{turn} reached {MAIN}, side requests {}",
            posts
                .iter()
                .filter(|(p, _)| p.starts_with(&side_path))
                .count()
        );
    }
    state.lock().unwrap().spent = true;
    let done = profiles::message(&real, "chat", "limit", MAIN, false, false).await;
    assert_eq!(done["status"], "failed");
    let reason = done["reason"].as_str().unwrap();
    assert!(reason.contains(LIMIT) && reason.contains("GMT"));
    s.manager.shutdown().await;
    server.abort();
}
