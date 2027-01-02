//! Grok Build's unified CLI reads custom models from GROK_HOME. Its headless
//! authentication uses a process variable even with a custom inference URL.
use std::path::Path;

use serde_json::json;
use sha2::{Digest, Sha256};

use super::profile::{Env, Headless, Kind, Pinned, program};
use super::{Model, Speaks, WORD, files};

pub(super) static START: Pinned = Pinned {
    kind: &Kind {
        headless: Some(Headless {
            args: |args, _| {
                let mut launch = vec!["--disable-web-search".into()];
                launch.extend_from_slice(args);
                launch
            },
            version_env: &[
                "GROK_HOME",
                "GROK_DISABLE_AUTOUPDATER",
                "GROK_XAI_API_BASE_URL",
            ],
            accepts: Some(unified),
            headless_meta: true,
            method: "xai.api_key",
        }),
        acp_id: alias,
        ..Kind::isolated(
            "grok",
            |entry| program(entry, "grok") && entry.args == ["agent", "stdio"],
            prepare,
            launch,
        )
    },
    args: |_, _| Vec::new(),
    by_mode: false,
};

fn unified(output: &str) -> bool {
    let mut fields = output.split_whitespace();
    if fields.next() != Some("grok") {
        return false;
    }
    let Some(version) = fields.next() else {
        return false;
    };
    let mut parts = version.split('.');
    parts.next() == Some("2")
        && parts.next().is_some_and(|v| v.parse::<u32>().is_ok())
        && parts.next().is_some_and(|v| v.parse::<u32>().is_ok())
        && parts.next().is_none()
}

// allowed_models accepts globs. Keep arbitrary gateway IDs out of those
// patterns, and out of the built-in model namespace.
fn alias(m: &Model) -> String {
    format!("iii-{:x}", Sha256::digest(m.id.as_bytes()))
}

fn launch(env: &mut Env, home: String, model: &Model, url: &str) {
    env.retain(|key, _| {
        let name = key.to_ascii_uppercase();
        !name.starts_with("GROK_") && !name.starts_with("XAI_")
    });
    env.insert("GROK_HOME".into(), home);
    env.insert("GROK_DEFAULT_MODEL".into(), alias(model));
    env.insert("GROK_XAI_API_BASE_URL".into(), format!("{url}/v1"));
    env.insert("XAI_API_KEY".into(), env[WORD].clone());
    env.insert("GROK_DISABLE_AUTOUPDATER".into(), "1".into());
    for key in [
        "GROK_WEB_FETCH",
        "GROK_MEMORY",
        "GROK_SUBAGENTS",
        "GROK_PROMPT_SUGGESTIONS",
        "GROK_TURN_SUMMARY",
        "GROK_TITLE_REFRESH",
    ] {
        env.insert(key.into(), "0".into());
    }
    env.insert("OTEL_SDK_DISABLED".into(), "true".into());
}

fn prepare(home: &Path, env: &Env, url: &str, models: &[Model]) -> Result<Vec<Model>, String> {
    let mut rows = Vec::new();
    let mut definitions = json!({});
    let mut allowed = Vec::new();
    for model in models {
        let Some(room) = model.room().filter(|n| *n > 0) else {
            continue;
        };
        if model.window > i64::MAX as u64
            || model.id.trim().is_empty()
            || model.id.contains(char::is_control)
        {
            continue;
        }
        let api = match model.speaks {
            Speaks::Chat => "chat_completions",
            Speaks::Responses => "responses",
            Speaks::Messages => "messages",
        };
        let id = alias(model);
        definitions[&id] = json!({
            "model": model.id, "name": model.name, "env_key": WORD,
            "api_backend": api, "base_url": format!("{url}/v1"),
            "context_window": model.window, "max_completion_tokens": room, "vision": false,
            "supports_backend_search": false, "supports_reasoning_effort": false,
            "max_retries": 0
        });
        allowed.push(id);
        let mut row = model.clone();
        // Grok Build 2.0.31 drops ACP images even when vision is enabled.
        row.sees = false;
        row.efforts.clear();
        row.usual = None;
        rows.push(row);
    }
    let Some(first) = allowed.first() else {
        return Ok(rows);
    };
    let config = json!({
        "cli": {"auto_update": false},
        "permission":{"deny":["WebSearch(*)","WebFetch(*)"]},
        "models": {
            "default": first, "allowed_models": allowed, "session_summary": first,
            "image_description": first, "web_search": first, "max_retries": 0
        },
        "model": definitions
    });
    files::directory(home, env.get("GROK_HOME").map(Path::new)).map_err(|e| e.to_string())?;
    files::toml(home, &config)?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::super::profile::example;
    use super::*;
    use crate::cache::AgentCache;
    use serde_json::Value;

    #[test]
    fn only_the_unified_cli_can_use_the_gateway() {
        assert!(unified("grok 2.0.31 (build)\n"));
        for version in [
            "grok 1.0.120",
            "grok 2",
            "grok 2.1.x",
            "grok 3.0.0",
            "agent 2.0.31",
            "",
        ] {
            assert!(!unified(version));
        }
        let entry =
            crate::config::check_agent("grok", &json!({"command":"grok","args":["agent","stdio"]}))
                .unwrap();
        assert!(Headless::of(&entry, &entry.env).is_none());
        let env = Env::from([(WORD.into(), "example-only".into())]);
        let start = Headless::of(&entry, &env).unwrap();
        assert_eq!(
            (start.args)(&entry.args, &env),
            ["--disable-web-search", "agent", "stdio"]
        );
        let mut cache = AgentCache::new("");
        assert!(start.auth(&cache).is_err());
        cache.auth_methods.push(json!({"id":"xai.api_key"}));
        assert_eq!(
            start.auth(&cache).unwrap(),
            json!({"methodId":"xai.api_key","_meta":{"headless":true}})
        );
    }

    #[test]
    fn grok_uses_one_model_for_the_conversation_and_its_summary() {
        let url = "http://127.0.0.1:9";
        let home = tempfile::tempdir().unwrap();
        let mut env = Env::from([
            (WORD.into(), "only-in-memory".into()),
            ("GROK_MODELS_BASE_URL".into(), "other".into()),
        ]);
        let input = [Speaks::Responses, Speaks::Messages, Speaks::Chat].map(|speaks| Model {
            id: format!("maker/{speaks:?}.*"),
            speaks,
            sees: true,
            ..example()
        });
        let rows = prepare(home.path(), &env, url, &input).unwrap();
        let first = alias(&rows[0]);
        launch(&mut env, home.path().display().to_string(), &rows[0], url);
        assert_eq!(env["XAI_API_KEY"], env[WORD]);
        assert_eq!(env["GROK_DEFAULT_MODEL"], first);
        assert_eq!(env["GROK_TITLE_REFRESH"], "0");
        assert_eq!(env["GROK_TURN_SUMMARY"], "0");
        assert!(!env.contains_key("GROK_MODELS_BASE_URL"));
        let raw = std::fs::read_to_string(home.path().join("config.toml")).unwrap();
        assert!(!raw.contains("only-in-memory"));
        let config: Value = toml::from_str(&raw).unwrap();
        assert_eq!(config["models"]["session_summary"], first);
        assert_eq!(config["models"]["default"], first);
        for (i, api) in ["responses", "messages", "chat_completions"]
            .iter()
            .enumerate()
        {
            let id = alias(&rows[i]);
            assert!(!id.contains('*'));
            assert_eq!(config["models"]["allowed_models"][i], id);
            let m = &config["model"][&id];
            assert_eq!(m["api_backend"], *api);
            assert_eq!(m["model"], input[i].id);
            assert_eq!(m["env_key"], WORD);
            assert_eq!(m["base_url"], "http://127.0.0.1:9/v1");
            assert_eq!(m["context_window"], 128000);
            assert_eq!(m["max_completion_tokens"], 8000);
            assert_eq!(m["vision"], false);
            assert!(!rows[i].sees);
            assert_eq!(m["supports_backend_search"], false);
            assert!(rows[i].efforts.is_empty());
        }
    }
}
