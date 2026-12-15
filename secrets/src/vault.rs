//! The vault file: `<data_dir>/vault.json`, a header plus one sealed record
//! per secret. Nothing in it is plaintext: values are XChaCha20-Poly1305
//! ciphertexts, and the hint and fingerprint reveal at most a masked prefix
//! and suffix and a keyed hash. Environment variables shared through the
//! `env` store add a grant each (who may read it), never a value.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::api::{SecretMeta, StoreKind};
use crate::crypto::{self, NONCE_LEN, Sealed};
use crate::envstore::EnvValue;
use crate::error::SecretsError;
use crate::fsutil;
use crate::names::{is_valid_name, mask, reference_for};

pub const VAULT_FILE: &str = "vault.json";
pub const VAULT_VERSION: u32 = 1;
/// The format version of a vault that holds a record whose value another
/// worker keeps. A worker that only reads version 1 refuses such a vault
/// instead of loading it and dropping the records' `backend` on its next
/// write, which would lose those values.
pub const VAULT_VERSION_WITH_BACKENDS: u32 = 2;
/// A backend index must survive every write, including one leaving no remote records.
pub const VAULT_VERSION_WITH_INDEX: u32 = 3;
pub const CIPHER: &str = "xchacha20poly1305";

/// A store identity independent of the key file. Only opaque write ids and
/// worker names are persisted here, never secret names or values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendIndex {
    pub store_id: String,
    pub pre_migration: String,
    pub record_count: usize,
    pub pending_writes: BTreeMap<String, String>,
}

/// The identity a backend attaches to a newly created item. Both ids must
/// be present before the backend can consider it for orphan removal.
#[derive(Clone, Debug)]
pub struct WriteFence {
    pub store_id: String,
    pub write_id: String,
}

impl WriteFence {
    pub fn new(store_id: &str) -> Self {
        Self {
            store_id: store_id.to_owned(),
            write_id: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub fn clear(&self, next: &mut Vault, worker: &str) -> Result<(), SecretsError> {
        let index = next
            .backend_index
            .as_mut()
            .filter(|index| {
                index.store_id == self.store_id
                    && index
                        .pending_writes
                        .get(&self.write_id)
                        .is_some_and(|name| name == worker)
            })
            .ok_or_else(|| {
                SecretsError::vault("the pending backend write no longer belongs to this store")
            })?;
        index.pending_writes.remove(&self.write_id);
        Ok(())
    }
}

fn random_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id)
        .is_ok_and(|uuid| uuid.get_version_num() == 4 && uuid.to_string() == id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub version: u32,
    /// Random, not secret: names the default key file.
    pub vault_id: String,
    pub cipher: String,
    /// `MasterKey::key_check` of the key that sealed this vault's values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_index: Option<BackendIndex>,
    pub secrets: BTreeMap<String, SecretRecord>,
    /// `env://NAME` grants. Omitted while empty, so a vault that never
    /// shared a variable keeps the original layout.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, EnvGrant>,
}

/// Who may resolve one environment variable through `env://NAME`. The value
/// stays in `.env` or the worker's environment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvGrant {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub consumers: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_resolved_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_resolved_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretRecord {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub consumers: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_resolved_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_resolved_by: Option<String>,
    /// The worker that created it with `secrets::compare-and-set`; absent
    /// when it was created with `secrets::set` or `secrets::import`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// `names::mask` of the value.
    pub hint: String,
    /// `MasterKey::fingerprint` of the value.
    pub fingerprint: String,
    /// base64 24-byte nonce. Empty when another worker keeps the value.
    pub nonce: String,
    /// base64 ciphertext + Poly1305 tag. Empty when another worker keeps the
    /// value.
    pub ciphertext: String,
    /// Set when another worker keeps the value (`backend: worker`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<RemoteValue>,
    /// The worker that kept the value until a rotation it could not take was
    /// sealed here instead; cleared when the value goes to a worker again.
    /// So `secrets::move-to-backend` can name what fell back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fell_back_from: Option<String>,
}

/// Where another worker keeps a secret's value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteValue {
    /// The worker that serves `<worker>::secrets::get`.
    pub worker: String,
    /// That worker's id for the value; opaque here.
    pub reference: String,
}

impl Default for Vault {
    fn default() -> Self {
        Self::new()
    }
}

impl Vault {
    pub fn new() -> Self {
        Self {
            version: VAULT_VERSION,
            vault_id: uuid::Uuid::new_v4().to_string(),
            cipher: CIPHER.to_owned(),
            key_check: None,
            backend_index: None,
            secrets: BTreeMap::new(),
            env: BTreeMap::new(),
        }
    }

    /// `Ok(None)` when the file does not exist yet. A file that exists but
    /// cannot be parsed is an error, never an empty vault: the next write
    /// would otherwise destroy every stored value.
    pub fn load(path: &Path) -> Result<Option<Self>, SecretsError> {
        fsutil::check_path(path)
            .map_err(|_| SecretsError::vault("expected a regular vault in a real directory"))?;
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            _ => return Err(SecretsError::vault("vault must be a regular file")),
        }
        let raw =
            std::fs::read(path).map_err(|_| SecretsError::vault("vault could not be read"))?;
        let vault: Self = serde_json::from_slice(&raw).map_err(|error| {
            SecretsError::vault(format!(
                "vault {} is not valid ({:?} error at line {}); fix or move it aside",
                path.display(),
                error.classify(),
                error.line()
            ))
        })?;
        vault.validate(path)?;
        if let Err(error) = fsutil::tighten(path, fsutil::FILE_MODE) {
            tracing::warn!(path = %path.display(), error = %error, "could not narrow vault permissions");
        }
        Ok(Some(vault))
    }

    /// Whether any record's value is kept by a worker.
    pub fn holds_worker_values(&self) -> bool {
        self.secrets.values().any(|record| record.backend.is_some())
    }

    /// Upgrade an old index once, without changing the key identity or any item.
    pub fn initialize_backend_index(&mut self, pre_migration: String) {
        if self.backend_index.is_none() {
            self.backend_index = Some(BackendIndex {
                store_id: uuid::Uuid::new_v4().to_string(),
                pre_migration,
                record_count: self.secrets.len(),
                pending_writes: BTreeMap::new(),
            });
            self.version = VAULT_VERSION_WITH_INDEX;
        }
    }

    /// Once upgraded, never silently drop the store identity or pending writes.
    pub fn format_version(&self) -> u32 {
        if self.backend_index.is_some() {
            VAULT_VERSION_WITH_INDEX
        } else if self.holds_worker_values() {
            VAULT_VERSION_WITH_BACKENDS
        } else {
            VAULT_VERSION
        }
    }

    fn encoded(&self, path: &Path) -> Result<Vec<u8>, SecretsError> {
        self.validate(path)?;
        let mut json = serde_json::to_vec_pretty(self)
            .map_err(|_| SecretsError::vault("vault could not be serialized"))?;
        json.push(b'\n');
        Ok(json)
    }

    pub fn create(&self, path: &Path) -> Result<(), SecretsError> {
        match fsutil::create_private_exclusive(path, &self.encoded(path)?) {
            Ok(true) => Ok(()),
            Err(error) if fsutil::link_failed(&error) => {
                Err(SecretsError::vault(fsutil::HARD_LINK_REQUIRED))
            }
            _ => Err(SecretsError::vault(
                "could not create a new vault exclusively",
            )),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), SecretsError> {
        self.stage(path)?
            .publish()
            .map_err(|_| SecretsError::vault("vault replacement failed"))?;
        fsutil::sync_parent(path).map_err(|_| SecretsError::vault("vault directory sync failed"))
    }

    pub(crate) fn stage(&self, path: &Path) -> Result<fsutil::StagedFile, SecretsError> {
        fsutil::StagedFile::new(path, &self.encoded(path)?)
            .map_err(|_| SecretsError::vault("vault could not be staged"))
    }

    fn validate(&self, path: &Path) -> Result<(), SecretsError> {
        match (self.version, &self.backend_index) {
            (VAULT_VERSION | VAULT_VERSION_WITH_BACKENDS, None) => {}
            (VAULT_VERSION_WITH_INDEX, Some(index))
                if random_id(&index.store_id)
                    && index.record_count == self.secrets.len()
                    && index.pending_writes.iter().all(|(id, worker)| {
                        random_id(id) && crate::backend::valid_owner(worker)
                    }) => {}
            (VAULT_VERSION..=VAULT_VERSION_WITH_INDEX, _) => {
                return Err(SecretsError::vault("incomplete backend index"));
            }
            _ => {
                return Err(SecretsError::vault(format!(
                    "vault {} has unsupported version {} (this worker reads versions 1 through 3)",
                    path.display(),
                    self.version
                )));
            }
        }
        if self.cipher != CIPHER {
            return Err(SecretsError::vault(format!(
                "vault {} uses unsupported cipher {}",
                path.display(),
                self.cipher
            )));
        }
        if self.vault_id.trim().is_empty() || self.vault_id.contains(['/', '\\']) {
            return Err(SecretsError::vault(format!(
                "vault {} has an invalid vault_id",
                path.display()
            )));
        }
        let names = self
            .secrets
            .iter()
            .map(|(key, record)| (key, &record.name))
            .chain(self.env.iter().map(|(key, grant)| (key, &grant.name)));
        for (key, name) in names {
            if key != name || !is_valid_name(key) {
                return Err(SecretsError::vault(format!(
                    "vault {} has a record whose name does not match its key",
                    path.display()
                )));
            }
        }
        Ok(())
    }
}

impl SecretRecord {
    pub fn sealed(&self) -> Result<Sealed, SecretsError> {
        let corrupt = || SecretsError::vault(format!("record `{}` is corrupt", self.name));
        let nonce: [u8; NONCE_LEN] = crypto::decode(&self.nonce)
            .ok_or_else(corrupt)?
            .try_into()
            .map_err(|_| corrupt())?;
        let ciphertext = crypto::decode(&self.ciphertext).ok_or_else(corrupt)?;
        Ok(Sealed { nonce, ciphertext })
    }

    pub fn set_sealed(&mut self, sealed: &Sealed) {
        self.nonce = crypto::encode(&sealed.nonce);
        self.ciphertext = crypto::encode(&sealed.ciphertext);
    }

    pub fn meta(&self) -> SecretMeta {
        SecretMeta {
            name: self.name.clone(),
            reference: reference_for(StoreKind::Vault, &self.name),
            store: StoreKind::Vault,
            description: self.description.clone(),
            consumers: self.consumers.clone(),
            hint: self.hint.clone(),
            fingerprint: Some(self.fingerprint.clone()),
            location: None,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            last_resolved_at: self.last_resolved_at.clone(),
            last_resolved_by: self.last_resolved_by.clone(),
            backend: self.backend.as_ref().map(|backend| backend.worker.clone()),
            fell_back_from: self.fell_back_from.clone(),
            created_by: self.created_by.clone(),
        }
    }
}

impl EnvGrant {
    /// Metadata with the variable's current hint and location (`value` is
    /// `None` while it is not set).
    pub fn meta(&self, value: Option<&EnvValue>) -> SecretMeta {
        SecretMeta {
            name: self.name.clone(),
            reference: reference_for(StoreKind::Env, &self.name),
            store: StoreKind::Env,
            description: self.description.clone(),
            consumers: self.consumers.clone(),
            hint: value.map(|v| mask(v.value.expose())).unwrap_or_default(),
            fingerprint: None,
            location: value.map(|v| v.location.clone()),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            last_resolved_at: self.last_resolved_at.clone(),
            last_resolved_by: self.last_resolved_by.clone(),
            backend: None,
            fell_back_from: None,
            created_by: None,
        }
    }
}
