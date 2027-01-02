use super::{AgentCache, AgentEntry, Env, Kind, PINNED, WORD};
#[cfg(test)]
use super::{Model, Speaks};
use crate::process::{self, SpawnSpec};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

impl Kind {
    pub(super) fn pin(&self) -> Option<&'static Pinned> {
        PINNED.iter().copied().find(|p| p.kind.name == self.name)
    }

    pub(crate) fn fingerprint(&self, entry: &str, id: &str) -> String {
        let value = format!("{}-gateway:{entry}", self.name);
        // A restored card or Grok session can select the previous model,
        // even when the new profile names a different default.
        if self.single_at_launch() {
            format!("{value}:{:x}", Sha256::digest(id.as_bytes()))
        } else {
            value
        }
    }

    pub(super) fn single_at_launch(&self) -> bool {
        self.pin()
            .is_some_and(|p| p.by_mode || p.headless.is_some())
    }

    // A missing default can prevent an ordinary ACP startup. The card
    // profile supplies its own model, so let that process answer for itself.
    pub(crate) fn supplies_card(&self) -> bool {
        self.pin().is_some_and(|p| p.by_mode)
    }
}

/// The process selects its model at launch. Only an explicit ACP
/// acknowledgment of that selection permits a prompt.
pub(crate) struct Pinned {
    pub(crate) kind: &'static Kind,
    pub(crate) args: fn(&str, &str) -> Vec<String>,
    pub(crate) by_mode: bool,
    pub(crate) headless: Option<Headless>,
}

/// Some profiles must verify the executable before it receives a relay word,
/// then authenticate the ACP process before it can open a session.
pub(crate) struct Headless {
    pub(crate) prefix: &'static [&'static str],
    pub(crate) version_env: &'static [&'static str],
    pub(crate) accepts: fn(&str) -> bool,
    pub(crate) method: &'static str,
}

impl Headless {
    pub(crate) fn of(entry: &AgentEntry, env: &Env) -> Option<&'static Self> {
        if !env.contains_key(WORD) || env.get(WORD) == entry.env.get(WORD) {
            return None;
        }
        Kind::of(entry)?.pin()?.headless.as_ref()
    }

    pub(crate) fn args(&self, args: &[String]) -> Vec<String> {
        self.prefix
            .iter()
            .map(|s| s.to_string())
            .chain(args.iter().cloned())
            .collect()
    }

    pub(crate) async fn check_version(&self, spec: &SpawnSpec<'_>) -> Result<(), String> {
        let (mut env, _) = process::env_of(spec);
        env.retain(|(key, _)| {
            process::BASE_ENV.contains(&key.as_str()) || self.version_env.contains(&key.as_str())
        });
        let version = process::read_whole(
            Path::new(spec.command),
            &["--version"],
            &env,
            spec.cwd,
            4096,
            Duration::from_secs(10),
        )
        .await?;
        if !(self.accepts)(&version) {
            return Err(format!(
                "{} reported an unsupported version for gateway models.",
                spec.command
            ));
        }
        Ok(())
    }

    pub(crate) fn auth(&self, cache: &AgentCache) -> Result<Value, String> {
        if !cache
            .auth_methods
            .iter()
            .any(|method| method["id"] == self.method)
        {
            return Err(format!(
                "The agent did not offer {} authentication.",
                self.method
            ));
        }
        Ok(json!({"methodId":self.method,"_meta":{"headless":true}}))
    }
}

pub(crate) struct Fixed {
    pub(crate) args: Vec<String>,
    pub(crate) acp_id: String,
    pub(crate) by_mode: bool,
}

impl Fixed {
    pub(crate) fn confirmed(&self, cache: &AgentCache) -> bool {
        let listed = if self.by_mode {
            cache.mode()
        } else {
            cache.model()
        };
        listed.is_some_and(|option| {
            option.current.as_ref() == Some(&self.acp_id)
                && option.values.iter().any(|(id, _)| id == &self.acp_id)
        })
    }
}

#[cfg(test)]
pub(crate) fn example() -> Model {
    Model {
        id: "maker/example".into(),
        name: "Example".into(),
        window: 128000,
        longest: Some(8000),
        sees: true,
        efforts: vec!["low".into(), "high".into()],
        usual: Some("low".into()),
        speaks: Speaks::Chat,
        antigravity: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fallback_and_an_unlisted_model_are_not_confirmation() {
        let mut cache = AgentCache::new("");
        let mut fixed = Fixed {
            args: vec![],
            acp_id: "p/a".into(),
            by_mode: false,
        };
        cache.legacy_models =
            Some(json!({"currentModelId":"p/b","availableModels":[{"modelId":"p/a","name":"A"}]}));
        assert!(!fixed.confirmed(&cache));
        fixed.acp_id = "p/b".into();
        assert!(!fixed.confirmed(&cache));
        fixed.acp_id = "p/a".into();
        cache.legacy_models.as_mut().unwrap()["currentModelId"] = json!("p/a");
        assert!(fixed.confirmed(&cache));
        fixed.by_mode = true;
        assert!(!fixed.confirmed(&cache));
    }
}
