//! Antigravity selects from its own catalog. A gateway cannot add names to it.
use std::path::Path;

use serde_json::{Value, json};

use super::profile::{Env, Kind, program};
use super::{Model, WORD, files};
use crate::cache::AgentCache;
use crate::wire::Wire;

/// Antigravity 1.6.7 uses this model for a separate request alongside a turn.
pub(super) const SIDE: &str = "gemini-3.1-flash-lite";

pub(super) static PROFILE: Kind = Kind {
    gemini: true,
    ..Kind::isolated(
        "antigravity",
        |entry| program(entry, "agy") && entry.args == ["acp"],
        prepare,
        launch,
    )
};

impl Kind {
    pub(crate) fn antigravity(&self) -> bool {
        self.name == PROFILE.name
    }
}

/// Only for the disposable probe and the gateway session. Never fall back
/// to an account login when the installed agent lacks key authentication.
pub(super) fn login(cache: &AgentCache, wire: Wire) -> Result<(&'static str, Value), String> {
    const KEY: &str = "gemini-api-key";
    let offered = cache.auth_methods.iter().any(|m| {
        m.get("methodId")
            .or_else(|| m.get("id"))
            .and_then(Value::as_str)
            == Some(KEY)
    });
    if !offered {
        return Err("Antigravity did not offer Gemini API key authentication.".into());
    }
    let method = match wire {
        Wire::V1 => "authenticate",
        Wire::V2 => "auth/login",
    };
    Ok((method, json!({"methodId":KEY})))
}

fn prepare(home: &Path, env: &Env, _: &str, models: &[Model]) -> Result<Vec<Model>, String> {
    let models: Vec<_> = models
        .iter()
        .filter(|m| {
            m.id.starts_with("gemini-")
                && m.id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
        .cloned()
        .collect();
    if models.is_empty() {
        return Ok(models);
    }
    let gemini = home.join(".gemini");
    let profile = gemini.join("antigravity-cli");
    files::directory(home, env.get("HOME").map(Path::new)).map_err(|e| e.to_string())?;
    files::directory(&gemini, env.get("GEMINI_HOME").map(Path::new)).map_err(|e| e.to_string())?;
    files::directory(&profile, None).map_err(|e| e.to_string())?;
    let settings = json!({"auth":{"type":"gemini-api-key"},"modelProvider":"gemini"});
    files::replace(&profile, "settings.json", settings.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(models)
}

fn launch(env: &mut Env, root: String, _: &Model, url: &str) {
    let word = env[WORD].clone();
    env.retain(|key, _| {
        let name = key.to_ascii_uppercase();
        !["GEMINI_", "GOOGLE_", "AGY_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    });
    env.insert("HOME".into(), root.clone());
    env.insert("USERPROFILE".into(), root.clone());
    for (key, folder) in [
        ("GEMINI_HOME", ".gemini"),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_DATA_HOME", ".local/share"),
    ] {
        env.insert(key.into(), format!("{root}/{folder}"));
    }
    env.insert("GEMINI_API_KEY".into(), word);
    env.insert("GOOGLE_GEMINI_BASE_URL".into(), url.into());
    env.insert("AGY_CLI_DISABLE_AUTO_UPDATE".into(), "true".into());
    env.insert("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".into(), "1".into());
    env.insert("AGY_ACP_FORCE_FILE_STORAGE".into(), "1".into());
    env.insert("DO_NOT_TRACK".into(), "1".into());
    env.insert("OTEL_SDK_DISABLED".into(), "true".into());
    env.insert("BROWSER".into(), "false".into());
}

/// Older ACP lists also encode effort in model IDs. Collapse an alias only
/// when both sides explicitly offer that level on the base model.
pub(super) fn distinct_models(list: &mut Vec<Model>) {
    let aliases: std::collections::HashSet<_> = list
        .iter()
        .flat_map(|m| {
            m.efforts
                .iter()
                .map(move |level| format!("{}-{level}", m.id))
        })
        .collect();
    list.retain(|m| !aliases.contains(&m.id));
}

#[test]
fn a_suffix_alone_never_promises_an_effort() {
    let model = |id: &str| Model {
        id: id.into(),
        efforts: vec![],
        ..super::profile::example()
    };
    let mut base = model("gemini-example");
    base.efforts.push("low".into());
    let mut rows = vec![
        model("gemini-example-low"),
        base.clone(),
        model("gemini-example-high"),
        model("gemini-other-low"),
    ];
    distinct_models(&mut rows);
    assert_eq!(
        rows,
        [
            base,
            model("gemini-example-high"),
            model("gemini-other-low")
        ]
    );
}
