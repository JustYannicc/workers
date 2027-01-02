//! Run with the pinned CLI inside the runner's networkless container.
use super::*;

pub(super) const MAIN: &str = "gemini-4-neon";
pub(super) const SIDE: &str = "gemini-3.1-flash-lite";

// Antigravity can append context after the user text. Arm the command
// for one generation instead of guessing which message holds that text.
#[derive(Default)]
pub(super) struct Marker {
    pending: Option<PathBuf>,
    sent: bool,
}

impl Marker {
    pub(super) fn part(&mut self, model: &str, body: &Value) -> Value {
        if model == MAIN
            && streams::has_tools(body)
            && let Some(dir) = self.pending.take()
        {
            let tools: Vec<_> = body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|t| {
                    t.get("functionDeclarations")
                        .or_else(|| t.get("function_declarations"))?
                        .as_array()
                })
                .flatten()
                .collect();
            for tool in &tools {
                if let Some(call) = command(tool, &dir) {
                    self.sent = true;
                    return call;
                }
            }
            let names: Vec<_> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
            eprintln!("No matching shell. Antigravity tools {names:?}");
        }
        json!({"text":"Chat answered."})
    }
}

fn command(tool: &Value, dir: &Path) -> Option<Value> {
    let name = tool["name"].as_str()?;
    if !matches!(
        name,
        "run_command"
            | "run_shell_command"
            | "shell"
            | "bash"
            | "execute_command"
            | "run_terminal_command"
    ) {
        return None;
    }
    let schema = [
        "parameters",
        "parametersJsonSchema",
        "parameters_json_schema",
    ]
    .iter()
    .find_map(|key| tool.get(*key).filter(|s| s["properties"].is_object()))?;
    let properties = schema["properties"].as_object()?;
    let command = format!(r#"{MAKE} && printf '%s' "$HOME" > command-home.txt"#);
    let mut args = json!({});
    let mut has_command = false;
    for key in properties.keys() {
        let normalized = key.replace('_', "").to_ascii_lowercase();
        args[key] = match normalized.as_str() {
            "commandline" | "command" => {
                has_command = true;
                json!(command)
            }
            "cwd" | "workingdirectory" | "workingdir" | "directory" => json!(dir),
            "safetoautorun" | "blocking" => json!(true),
            "isbackground" | "isdaemon" | "runinbackground" => json!(false),
            "waitmsbeforeasync" => json!(5000),
            "description" | "summary" => json!("Write a marker"),
            _ => continue,
        };
    }
    let required: Vec<_> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    println!(
        "Antigravity {name} fields {:?}, required {required:?}",
        properties.keys().collect::<Vec<_>>()
    );
    if !has_command || required.iter().any(|key| args.get(*key).is_none()) {
        return None;
    }
    Some(json!({"functionCall":{"name":name,"args":args}}))
}

#[test]
fn the_marker_uses_the_offered_shell_once_even_with_trailing_context() {
    let mut marker = Marker {
        pending: Some(PathBuf::from("chat")),
        sent: false,
    };
    let request = json!({"contents":[{"role":"user","parts":[{"text":"run the marker"}]},{"role":"user","parts":[{"text":"context"}]}],
        "tools":[{"functionDeclarations":[{"name":"run_command","parameters":{
            "properties":{"CommandLine":{},"Cwd":{},"IsDaemon":{}},"required":["CommandLine","Cwd"]}}]}]});
    assert!(marker.part(SIDE, &request)["functionCall"].is_null());
    let first = marker.part(MAIN, &request);
    let args = &first["functionCall"]["args"];
    assert!(args["CommandLine"].as_str().unwrap().contains(MAKE));
    assert_eq!(args["Cwd"], "chat");
    assert_eq!(args["IsDaemon"], false);
    assert!(args.get("Description").is_none());
    assert!(marker.part(MAIN, &request)["functionCall"].is_null());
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
    state.lock().unwrap().marker = Some(Marker::default());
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
        if turn == "marker" {
            state.lock().unwrap().marker.as_mut().unwrap().pending =
                Some(s.folder.path().to_owned());
        }
        let before = state.lock().unwrap().posts.len();
        let done = profiles::message(&real, "chat", turn, MAIN, false, high).await;
        assert_eq!(done["status"], "completed", "Antigravity failed on {turn}");
        let at_end = state.lock().unwrap().posts.len();
        if turn == "first" || turn == "marker" {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let gateway = state.lock().unwrap();
        let posts = &gateway.posts[before..];
        let main_path = format!("/v1beta/models/{MAIN}:");
        let side_path = format!("/v1beta/models/{SIDE}:");
        let listed = std::env::var_os("TOLD_NO_SIDE").is_none();
        // Include requests that arrived between turns, even during idle shutdown.
        assert!(
            gateway
                .posts
                .iter()
                .all(|(p, _)| p.starts_with(&main_path) || (listed && p.starts_with(&side_path)))
        );
        let delayed = gateway.posts[at_end..]
            .iter()
            .filter(|(p, _)| p.starts_with(&side_path))
            .count();
        println!("{turn} late side requests {delayed}");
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
            let sent = gateway.marker.as_ref().unwrap().sent;
            let returned = main
                .iter()
                .any(|b| b["contents"].to_string().contains("functionResponse"));
            let cards = real.cards("chat").len();
            println!("Marker requested {sent}, tool result {returned}, cards {cards}");
            assert!(sent, "the local model did not request a command");
            assert!(
                made(s.folder.path()),
                "the requested command did not write its marker"
            );
            let seen = std::fs::read_to_string(s.folder.path().join("command-home.txt")).unwrap();
            assert_eq!(seen, std::env::var("HOME").unwrap());
            println!("Antigravity's command kept the caller's HOME");
            assert!(returned, "no tool result reached the model");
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
