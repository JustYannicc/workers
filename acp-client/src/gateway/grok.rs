//! Grok Build's unified CLI reads custom models from GROK_HOME. Its headless
//! authentication uses a process variable even with a custom inference URL.
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::profile::{Env, Kind, Pinned, program};
use super::{Model, Speaks, WORD, files};
use crate::cache::AgentCache;
use crate::config::AgentEntry;
use crate::process::{self, SpawnSpec};

pub(super) static START: Pinned = Pinned {
    kind: &Kind {
        acp_id: alias,
        ..Kind::isolated("grok", matches, prepare, launch)
    },
    args: |_, _| Vec::new(),
    by_mode: false,
};

pub(crate) fn matches(entry: &AgentEntry) -> bool {
    program(entry, "grok") && entry.args == ["agent", "stdio"]
}

// This is a global option, before the ACP subcommands.
pub(crate) fn disable_search(args: &mut Vec<String>) {
    args.insert(0, "--disable-web-search".into());
}

pub(crate) fn probing(entry: &AgentEntry, spec: &SpawnSpec<'_>) -> bool {
    program(entry, "grok")
        && spec.env.contains_key(WORD)
        && spec.env.get(WORD) != entry.env.get(WORD)
}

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

/// Check the same command in the same directory on the same PATH before
/// handing it either variable containing the word. A replacement after a
/// successful probe must pass the check again at chat startup.
pub(crate) async fn check_version(spec: &SpawnSpec<'_>) -> Result<(), String> {
    let (mut env, _) = process::env_of(spec);
    env.retain(|(name, _)| process::BASE_ENV.contains(&name.as_str()) || name.starts_with("GROK_"));
    let output = process::read_whole(
        Path::new(spec.command),
        &["--version"],
        &env,
        spec.cwd,
        4096,
        Duration::from_secs(10),
    )
    .await?;
    if !unified(&output) {
        return Err("Gateway models require Grok Build 2.x.".into());
    }
    Ok(())
}

pub(crate) fn auth(cache: &AgentCache) -> Result<Value, String> {
    if !cache.auth_methods.iter().any(|m| m["id"] == "xai.api_key") {
        return Err("Grok Build did not offer headless API key authentication.".into());
    }
    Ok(json!({"methodId":"xai.api_key","_meta":{"headless":true}}))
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
            "context_window": model.window, "max_completion_tokens": room,
            "supports_backend_search": false, "supports_reasoning_effort": false,
            "max_retries": 0
        });
        allowed.push(id);
        let mut row = model.clone();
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
        let mut cache = AgentCache::new("");
        assert!(auth(&cache).is_err());
        cache.auth_methods.push(json!({"id":"xai.api_key"}));
        assert_eq!(
            auth(&cache).unwrap(),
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
            ..example()
        });
        let rows = prepare(home.path(), &env, url, &input).unwrap();
        let first = alias(&rows[0]);
        launch(&mut env, home.path().display().to_string(), &rows[0], url);
        assert_eq!(env["XAI_API_KEY"], env[WORD]);
        assert_eq!(env["GROK_DEFAULT_MODEL"], first);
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
            assert_eq!(m["supports_backend_search"], false);
            assert!(rows[i].efforts.is_empty());
        }
    }
}
