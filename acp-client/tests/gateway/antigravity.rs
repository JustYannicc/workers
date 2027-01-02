//! A gateway profile may select only a name the agent actually lists.
//! Its ordinary session keeps the person's own settings and login.
use super::*;
use std::path::Path;

const MODEL: &str = "gemini-local";
const PICK: &str = "iii-gateway/gemini-local";

fn session(current: &str) -> Value {
    json!({"sessionId":"one","configOptions":[
        {"id":"model","category":"model","type":"select","currentValue":current,"options":[
            {"value":"gemini-other","name":"Default"},
            {"value":MODEL,"name":"Shared"},
            {"value":"gemini-legacy-high","name":"Legacy"},
            {"value":"gpt-6.3-astra","name":"Other provider"}]},
        {"id":"thinking","category":"thought_level","type":"select","currentValue":"low",
         "options":[{"value":"low","name":"Low"},{"value":"medium","name":"Medium"}]}
    ]})
}

async fn start_agy(key: bool) -> (tempfile::TempDir, Started) {
    let (folder, mut entry) = as_program("agy");
    entry["args"] = json!(["acp"]);
    entry["env"] = json!({
        "HOME":folder.path(),"USERPROFILE":folder.path(),"GEMINI_HOME":folder.path(),
        "XDG_CONFIG_HOME":"original-config","XDG_CACHE_HOME":"original-cache",
        "XDG_STATE_HOME":"original-state","XDG_DATA_HOME":"original-data",
        "AGY_LLM_GATEWAY_URL":"ordinary"
    });
    let methods = if key {
        json!([{"id":"gemini-api-key"}])
    } else {
        json!([{"id":"oauth-personal"}])
    };
    let script = json!({"log_args":true,"answers":{
        "initialize":{"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":methods,
            "agentInfo":{"name":"agy","version":"1.6.7"}}},
        "authenticate":{"result":{}},
        "session/new":{"result":session("gemini-other")},
        "session/set_config_option":{"result":session(MODEL)}
    }});
    let gateway = gateway_with_names(
        Arc::new(AtomicBool::new(true)),
        false,
        None,
        &["gemini-missing", MODEL, "gemini-legacy"],
    );
    let top = json!({"gateway":gateway,"auto_allow":"chat","protocol_v2":false});
    let s = boot_with(script, entry, top, fast_run(), None).await;
    (folder, s)
}

#[tokio::test]
async fn only_exact_gemini_names_and_reported_efforts_reach_the_picker() {
    let (dir, s) = start_agy(true).await;
    let launches: Vec<_> = s
        .agent
        .log()
        .into_iter()
        .filter_map(|f| f.get("args").cloned())
        .collect();
    assert_eq!(launches[0], json!(["acp"]));
    let envs = s.agent.envs();
    let probe = &envs[1]["GEMINI_HOME"];
    assert_eq!(
        launches[1],
        json!([
            "acp",
            "--gemini-dir",
            probe,
            "--app-data-dir",
            "antigravity-cli"
        ])
    );
    let list = s.manager.models("fake").await.unwrap();
    let rows: Vec<_> = list["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["id"].as_str().unwrap().starts_with("iii-gateway/"))
        .collect();
    assert_eq!(rows.len(), 1, "{list}");
    assert_eq!(rows[0]["id"], PICK);
    assert!(
        rows[0]["display_name"]
            .as_str()
            .unwrap()
            .contains("Full only")
    );
    assert_eq!(
        rows[0]["reasoning_efforts"],
        json!([{"effort":"low","description":"low"}])
    );
    for mode in ["manual", "auto"] {
        s.host
            .answer(GATE, json!({"settings":{"mode":mode},"source":"stored"}));
        s.turn("chat", mode, json!({"model":PICK})).await.unwrap();
        let end = s.completed("chat", mode).await;
        assert_eq!(end["status"], "failed", "{end}");
        assert!(end["reason"].as_str().unwrap().contains("Full"));
    }
    assert!(s.log().is_empty());
    s.host
        .answer(GATE, json!({"settings":{"mode":"full"},"source":"stored"}));
    let mut homes = Vec::new();
    for id in ["one", "two"] {
        s.turn(id, "turn", json!({"model":PICK})).await.unwrap();
        let end = s.completed(id, "turn").await;
        assert_eq!(end["status"], "completed", "{end}");
        let env = s.agent.envs().pop().unwrap();
        let home = Path::new(env["GEMINI_HOME"].as_str().unwrap());
        assert!(home.starts_with(s.uploads.path()));
        assert_eq!(env["HOME"], json!(dir.path()));
        assert_eq!(env["USERPROFILE"], json!(dir.path()));
        assert_eq!(env["XDG_CONFIG_HOME"], "original-config");
        assert_eq!(env["XDG_CACHE_HOME"], "original-cache");
        assert_eq!(env["XDG_STATE_HOME"], "original-state");
        assert_eq!(env["XDG_DATA_HOME"], "original-data");
        let args = s
            .log()
            .into_iter()
            .rev()
            .find_map(|f| f.get("args").cloned())
            .unwrap();
        assert_eq!(
            args,
            json!([
                "acp",
                "--gemini-dir",
                home,
                "--app-data-dir",
                "antigravity-cli"
            ])
        );
        assert!(env.get("AGY_LLM_GATEWAY_URL").is_none());
        assert_eq!(env["AGY_CLI_DISABLE_AUTO_UPDATE"], "true");
        assert_eq!(env["OTEL_SDK_DISABLED"], "true");
        assert!(env["GEMINI_API_KEY"] == env[WORD]);
        assert!(env[WORD].as_str().is_some_and(|word| word != KEY));
        let file = home.join("antigravity-cli/settings.json");
        let settings: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(
            settings,
            json!({"auth":{"type":"gemini-api-key"},"modelProvider":"gemini"})
        );
        homes.push(home.to_path_buf());
    }
    assert_ne!(homes[0], homes[1]);
    let log = s.log();
    let login: Vec<_> = log
        .iter()
        .filter(|f| f["method"] == "authenticate")
        .collect();
    assert_eq!(login.len(), 2);
    assert!(
        login
            .iter()
            .all(|f| f["params"] == json!({"methodId":"gemini-api-key"}))
    );
    assert_eq!(
        log.iter()
            .filter(|f| f["method"] == "session/set_config_option" && f["params"]["value"] == MODEL)
            .count(),
        2
    );
    s.manager.shutdown().await;
}

#[tokio::test]
async fn no_key_method_means_no_gateway_session_or_account_login() {
    let (_dir, s) = start_agy(false).await;
    let list = s.manager.models("fake").await.unwrap();
    assert!(
        !list["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == PICK)
    );
    s.host
        .answer(GATE, json!({"settings":{"mode":"full"},"source":"stored"}));
    s.turn("chat", "turn", json!({"model":PICK})).await.unwrap();
    assert_eq!(s.completed("chat", "turn").await["status"], "failed");
    assert!(
        !s.methods()
            .iter()
            .any(|m| matches!(m.as_str(), "authenticate" | "session/prompt"))
    );
    s.manager.shutdown().await;
}
