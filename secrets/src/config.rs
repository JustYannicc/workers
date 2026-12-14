//! The `secrets` configuration entry: where the vault lives, optionally where
//! the key file lives, and which env file the env store uses. All are paths,
//! never key material, so the entry is safe in the committed `./config`
//! folder. Each Compose namespace has its own entry, so environments and
//! namespaces can each point at their own env file.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CONFIG_ID: &str = "secrets";
pub const CONFIG_NAME: &str = "Secrets";
pub const CONFIG_DESCRIPTION: &str = "Where the encrypted vault lives, optionally the master key file (which must live outside the project), and the env file env:// references read.";
pub const DEFAULT_DATA_DIR: &str = "data/secrets";
pub const DEFAULT_ENV_FILE: &str = ".env";
/// The console, acting for the person.
pub fn default_managers() -> Vec<String> {
    vec!["ade".to_owned()]
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SecretsConfig {
    /// Folder holding vault.json. Relative paths resolve against the Compose
    /// project directory (III_COMPOSE_DIR), whose data/ tree is gitignored.
    pub data_dir: String,
    /// Master key file. Null keeps ~/.config/iii/secrets/<vault_id>.key
    /// (XDG_CONFIG_HOME respected). Must be absolute or ~/ and outside the
    /// project. Ignored when III_SECRETS_KEY is set.
    pub key_file: Option<String>,
    /// The env file env://NAME references read and the console writes to,
    /// e.g. `.env.staging` for one environment or namespace. Relative paths
    /// resolve against the Compose project directory (III_COMPOSE_DIR).
    pub env_file: String,
    /// Where new vault secrets keep their values: absent or `provider: file`
    /// encrypts them in vault.json; `provider: worker` with `worker` keeps
    /// them in that worker (`<worker>::secrets::put`, `get`, `delete`). A
    /// secret stays where it was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<crate::backend::BackendConfig>,
    /// Name patterns (`*` matches any run of characters) whose values are
    /// always sealed in vault.json, whatever `backend` says: new secrets,
    /// rotations, and `secrets::move-to-backend`, which skips them. For a
    /// secret the backend itself needs, such as its own token's key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_in_vault: Vec<String>,
    /// Worker names that may create, set, share, import and delete any
    /// secret. Any other worker writes its own with secrets::compare-and-set
    /// (itself the only consumer of a new one), and may delete a vault secret
    /// it is the only consumer of.
    pub managers: Vec<String>,
}

impl Default for SecretsConfig {
    fn default() -> Self {
        Self {
            data_dir: iii_worker_paths::default_path(DEFAULT_DATA_DIR),
            key_file: None,
            env_file: DEFAULT_ENV_FILE.to_owned(),
            backend: None,
            keep_in_vault: Vec::new(),
            managers: default_managers(),
        }
    }
}

/// `keep_in_vault` as configured, or `["*"]` (every value stays in
/// vault.json) with a warning when it is not a list of name patterns.
fn read_keep_in_vault(value: Option<Value>) -> Vec<String> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Vec::new();
    };
    serde_json::from_value::<Vec<String>>(value)
        .ok()
        .and_then(|patterns| crate::names::normalize_consumers(patterns).ok())
        .unwrap_or_else(|| {
            tracing::warn!(
                "keep_in_vault is not a list of secret name patterns; every value is kept in vault.json until it is fixed"
            );
            vec!["*".to_owned()]
        })
}

impl SecretsConfig {
    /// Parse a stored value. Blank strings fall back to the defaults; a value
    /// of the wrong shape is an error (the vault location must never change
    /// silently).
    pub fn from_json(value: &Value) -> Result<Self, String> {
        // keep_in_vault is read on its own: one that cannot be read keeps
        // every value in vault.json (and says so) rather than stopping the
        // worker or sending to the backend what was meant to stay here.
        let mut value = value.clone();
        let keep_in_vault = value
            .as_object_mut()
            .and_then(|fields| fields.remove("keep_in_vault"));
        let mut config: Self = serde_json::from_value(value)
            .map_err(|_| "secrets configuration does not match its schema".to_owned())?;
        config.keep_in_vault = read_keep_in_vault(keep_in_vault);
        if config.data_dir.trim().is_empty() {
            config.data_dir = Self::default().data_dir;
        }
        config.env_file = match config.env_file.trim() {
            "" => DEFAULT_ENV_FILE.to_owned(),
            path => path.to_owned(),
        };
        config.key_file = config
            .key_file
            .map(|path| path.trim().to_owned())
            .filter(|path| !path.is_empty());
        if let Some(backend) = &config.backend {
            backend.target()?;
        }
        config.managers = crate::names::normalize_consumers(config.managers)
            .map_err(|_| "managers must be worker names".to_owned())?;
        Ok(config)
    }

    /// The worker new vault secrets keep their values in, `None` for the
    /// vault. `from_json` has already refused an invalid `backend`.
    pub fn backend_target(&self) -> Option<crate::backend::Target> {
        self.backend
            .as_ref()
            .and_then(|backend| backend.target().ok().flatten())
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("secrets config serializes")
    }

    pub fn schema() -> Value {
        serde_json::to_value(schemars::schema_for!(Self)).expect("secrets schema serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_match_the_manifest() {
        assert_eq!(
            SecretsConfig::default().to_json(),
            json!({"data_dir":"data/secrets","key_file":null,"env_file":".env","managers":["ade"]})
        );
    }

    #[test]
    fn blanks_fall_back_and_bad_shapes_fail() {
        let config =
            SecretsConfig::from_json(&json!({"data_dir":" ","key_file":"  ","env_file":" "}))
                .unwrap();
        assert_eq!(config, SecretsConfig::default());
        let config = SecretsConfig::from_json(&json!({"env_file":" .env.staging "})).unwrap();
        assert_eq!(config.env_file, ".env.staging");
        let config = SecretsConfig::from_json(&json!({"key_file":"/keys/v.key"})).unwrap();
        assert_eq!(config.key_file.as_deref(), Some("/keys/v.key"));
        assert_eq!(config.data_dir, DEFAULT_DATA_DIR);
        assert!(SecretsConfig::from_json(&json!({"data_dir": 3})).is_err());
    }

    #[test]
    fn backend_is_optional_and_checked() {
        let config = SecretsConfig::from_json(&json!({})).unwrap();
        assert_eq!(
            (config.backend.clone(), config.backend_target()),
            (None, None)
        );
        assert!(
            config.to_json().get("backend").is_none(),
            "stock entries are unchanged"
        );
        let config = SecretsConfig::from_json(&json!({"backend": {"provider": "file"}})).unwrap();
        assert_eq!(config.backend_target(), None);
        let config = SecretsConfig::from_json(
            &json!({"backend": {"provider": "worker", "worker": "vault-keeper", "timeout_ms": 2000}}),
        )
        .unwrap();
        assert_eq!(
            config.backend_target(),
            Some(crate::backend::Target {
                worker: "vault-keeper".into(),
                timeout_ms: 2000
            })
        );
        for bad in [
            json!({"backend": {"provider": "worker", "worker": "a::b"}}),
            json!({"backend": {"provider": "worker", "worker": "iii-cli:vault"}}),
            json!({"backend": {"provider": "worker"}}),
            json!({"backend": {"provider": "worker", "worker": "w", "timeout_ms": 10}}),
            json!({"backend": {"provider": "cloud"}}),
            json!({"backend": {"provider": "file", "worker": "w"}}),
        ] {
            assert!(SecretsConfig::from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn keep_in_vault_is_optional_and_trimmed() {
        let config = SecretsConfig::from_json(&json!({})).unwrap();
        assert!(config.keep_in_vault.is_empty());
        assert!(
            config.to_json().get("keep_in_vault").is_none(),
            "stock entries are unchanged"
        );
        let config = SecretsConfig::from_json(
            &json!({"keep_in_vault": [" ONEPASSWORD_*_KEY ", "", "LOCAL_ONLY"]}),
        )
        .unwrap();
        assert_eq!(config.keep_in_vault, ["ONEPASSWORD_*_KEY", "LOCAL_ONLY"]);
        // One that cannot be read keeps everything local; the worker starts.
        for broken in [
            json!("A"),
            json!([1]),
            json!(["has space"]),
            json!({"a": 1}),
        ] {
            let config = SecretsConfig::from_json(&json!({"keep_in_vault": broken})).unwrap();
            assert_eq!(config.keep_in_vault, ["*"], "{broken}");
        }
        let config = SecretsConfig::from_json(&json!({"keep_in_vault": null})).unwrap();
        assert!(config.keep_in_vault.is_empty());
        assert!(SecretsConfig::schema()["properties"]["keep_in_vault"].is_object());
    }

    #[test]
    fn managers_default_to_the_console_and_are_trimmed() {
        let config = SecretsConfig::from_json(&json!({})).unwrap();
        assert_eq!(config.managers, ["ade"]);
        let config = SecretsConfig::from_json(&json!({"managers":[" ade ","","connect"]})).unwrap();
        assert_eq!(config.managers, ["ade", "connect"]);
        let config = SecretsConfig::from_json(&json!({"managers":[]})).unwrap();
        assert!(config.managers.is_empty());
        assert!(SecretsConfig::from_json(&json!({"managers":"ade"})).is_err());
    }

    #[test]
    fn schema_describes_every_field() {
        let schema = SecretsConfig::schema();
        assert!(schema["properties"]["data_dir"].is_object());
        assert!(schema["properties"]["key_file"].is_object());
        assert!(schema["properties"]["env_file"].is_object());
        assert!(schema["properties"]["managers"].is_object());
    }
}
