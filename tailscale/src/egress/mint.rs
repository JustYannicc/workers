//! The key a route's node joins with, made by the worker itself.
//!
//! With Tailscale connected (an admin credential from `auth::get_token`), a route whose node has
//! to join and whose key does not resolve makes one through the admin API's `/keys`, as
//! `keys::create` does: tagged with exactly the route's tag, single use, not ephemeral,
//! preauthorized, valid for `egress.key_expiry_minutes`. It goes straight into `secrets` under
//! the route's own key name, readable by this worker only, and the route signs in with it as
//! with a key a person stored. No value passes through an answer, a log or a trace.
//!
//! A key the worker made is spent once the node joins with it, once it expires, or once Tailscale
//! refuses it, and a new one is made only when the node has to join again: its state folder
//! gone, or its device removed. The secret is replaced only when it holds one of the worker's
//! own keys for the route (`tskey-auth-<id>-…` with a recorded id), only once a credential is
//! there, and only by `secrets::compare-and-set` against the value read, so a key a person
//! stores meanwhile is never lost; any other key under the name is the person's, and stays. A
//! replaced key that never joined is deleted in Tailscale. At most one attempt per route per
//! `egress.mint_every_minutes`, kept across restarts with what came of it. A key made with other
//! tags, or one that could not be stored, is never stored or used and is deleted in Tailscale,
//! a failed deletion being tried again on later passes, a few times.
//!
//! The worker keeps a list of the keys it made (`egress-keys.json` in the routes' state folder,
//! ids and tags, never a value) for `tailscale::egress::keys::list`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::config::RouteConfig;
use super::decide::Status;
use super::{Down, Egress, Phase, ReasonCode, now_unix};
use crate::api::{Api, Request, segment};
use crate::config::WorkerConfig;
use crate::functions::keys::{self, Key};
use crate::functions::policy;

/// What a key the worker makes says it is for, in the admin console.
const DESCRIPTION_PREFIX: &str = "iii egress route ";

/// Keys kept in the list; the oldest go first.
const KEEP: usize = 50;

/// How long past its expiry a key that must go is still kept in the list: an expired key adds
/// no device, and a day covers a clock that is off.
const EXPIRED_MARGIN: u64 = 24 * 60 * 60;

/// Times a key that must go is asked to be deleted in Tailscale before the worker stops asking.
pub const DELETE_TRIES: u32 = 5;

/// How often failed deletions are tried again.
const DELETE_RETRY: Duration = Duration::from_secs(60);

/// One key the worker made for a route's node. Never its value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Minted {
    pub route: String,
    pub key_id: String,
    /// The secret it was stored under (the name, without `secret://`).
    pub secret: String,
    /// The tags Tailscale made it with, as its answer gave them.
    pub tags: Vec<String>,
    /// The one tag it was asked for: the route's tag then.
    #[serde(default)]
    pub asked_tag: String,
    /// Unix seconds.
    pub minted_at: u64,
    pub expires_at: u64,
    /// When the route's node was first seen signed in after it was made: it is spent.
    #[serde(default)]
    pub joined_at: Option<u64>,
    /// A person handed the route a key of their own since (`routes::set` with `auth_key`).
    #[serde(default)]
    pub superseded: bool,
    /// The connected account it was made with; empty for the worker's own credential.
    #[serde(default)]
    pub account: String,
    /// Tailscale refused it when the node signed in: it is spent.
    #[serde(default)]
    pub refused: bool,
    /// Not as asked (other tags, reusable, ephemeral), or its store did not succeed: never to be
    /// used, and to be deleted in Tailscale.
    #[serde(default)]
    pub rejected: bool,
    /// Replaced before its node ever joined with it: to be deleted in Tailscale.
    #[serde(default)]
    pub retired: bool,
    /// Tailscale confirmed its deletion.
    #[serde(default)]
    pub deleted: bool,
    /// Deletions asked for so far.
    #[serde(default)]
    pub delete_tries: u32,
    /// The tailnet its credential named when it was made (`-`: the credential's own).
    #[serde(default)]
    pub tailnet: String,
}

impl Minted {
    /// Its node may still join with it.
    fn usable(&self, now: u64) -> bool {
        !self.refused && !self.rejected && self.joined_at.is_none() && now < self.expires_at
    }

    /// Whether `value` is this very key: Tailscale's auth keys are `tskey-auth-<id>-<secret>`.
    pub fn holds(&self, value: &str) -> bool {
        !self.key_id.is_empty()
            && value
                .trim()
                .starts_with(&format!("tskey-auth-{}-", self.key_id))
    }

    /// It must go in Tailscale and has not, and the worker still asks.
    fn to_delete(&self) -> bool {
        (self.rejected || self.retired) && !self.deleted && self.delete_tries < DELETE_TRIES
    }
}

fn record_file(settings: &WorkerConfig) -> PathBuf {
    settings.egress.state_root().join("egress-keys.json")
}

/// A route's last attempt to make its key, kept on disk so a restart neither tries again early
/// nor forgets what came of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Attempt {
    /// Unix seconds.
    at: u64,
    #[serde(default)]
    phase: Option<Phase>,
    #[serde(default)]
    code: Option<ReasonCode>,
}

fn attempts_file(settings: &WorkerConfig) -> PathBuf {
    settings
        .egress
        .state_root()
        .join("egress-key-attempts.json")
}

/// The last attempts; a file that cannot be read holds nothing back (it is rewritten whole at
/// the next attempt).
fn load_attempts(path: &Path) -> std::collections::BTreeMap<String, Attempt> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_attempts(path: &Path, attempts: &std::collections::BTreeMap<String, Attempt>) {
    let text = serde_json::to_string_pretty(attempts).expect("attempts serialize");
    write_file(path, &text, "when the egress routes last made a key");
}

fn write_file(path: &Path, text: &str, what: &str) {
    if let Err(error) = write_atomic(path, text) {
        tracing::warn!(%error, "{what} was not saved");
    }
}

/// Writes `text` to a file beside `path` (readable by this user only), flushes it to disk and
/// renames it over `path`, so a reader sees the old whole file or the new one, never a part.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let folder = path.parent().unwrap_or(Path::new("."));
    super::create_private_dir(folder)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("egress");
    let temporary = folder.join(format!(".{name}.{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let written = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        // A write that did not finish leaves no file of its own behind.
        let _ = std::fs::remove_file(&temporary);
    }
    written?;
    // The rename itself is on disk once the folder is.
    #[cfg(unix)]
    std::fs::File::open(folder)?.sync_all()?;
    Ok(())
}

/// The record list. No file is no records; a file that cannot be read or parsed is an error,
/// never "no records", so nothing is decided from it.
fn load(path: &Path) -> Result<Vec<Minted>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| {
            format!("the list of keys made for egress routes does not parse: {error}")
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!(
            "the list of keys made for egress routes cannot be read: {error}"
        )),
    }
}

/// The record list, read under [`KEY_FILES`].
fn load_held(settings: &WorkerConfig) -> Result<Vec<Minted>, String> {
    let _held = key_files();
    load(&record_file(settings))
}

fn save(path: &Path, records: &[Minted]) {
    // The newest KEEP, and every older one whose deletion in Tailscale is still pending while
    // the key could still add a device: once it has expired (and a margin for clocks), it can
    // not, and its record goes like any other.
    let start = records.len().saturating_sub(KEEP);
    let now = now_unix();
    let kept: Vec<&Minted> = records
        .iter()
        .enumerate()
        .filter(|(index, m)| {
            *index >= start
                || ((m.rejected || m.retired)
                    && !m.deleted
                    && now < m.expires_at.saturating_add(EXPIRED_MARGIN))
        })
        .map(|(_, m)| m)
        .collect();
    let text = serde_json::to_string_pretty(&kept).expect("records serialize");
    write_file(path, &text, "the list of keys made for egress routes");
}

/// The worker's record of the key `value` is, for the route: any key it made for it, a rejected
/// one included (its store may have landed after all).
fn worker_record<'a>(records: &'a [Minted], route: &str, value: &str) -> Option<&'a Minted> {
    records
        .iter()
        .rev()
        .find(|m| m.route == route && !m.superseded && m.holds(value))
}

fn push_record(egress: &Egress, settings: &WorkerConfig, record: Minted) {
    let _ = update_records(egress, settings, |records| records.push(record));
}

/// Held across every read-change-write of the worker's key files (the record list and the
/// attempts), which the egress pass and function calls both make: an overlap would otherwise
/// write back a list that lacks the other's record. One worker process owns a state folder.
static KEY_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn key_files() -> std::sync::MutexGuard<'static, ()> {
    KEY_FILES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads the record list, lets `change` edit it, and writes it back, all under [`KEY_FILES`];
/// what `change` answers. A list that cannot be read is left as it is, and said.
fn update_records<T>(
    egress: &Egress,
    settings: &WorkerConfig,
    change: impl FnOnce(&mut Vec<Minted>) -> T,
) -> Result<T, String> {
    egress
        .with_state_folder(settings, |folder| {
            let _held = key_files();
            let path = folder.join("egress-keys.json");
            let mut records = egress.read_records(&path)?;
            let before = records.clone();
            let answer = change(&mut records);
            if records != before {
                save(&path, &records);
            }
            Ok(answer)
        })
        .ok_or_else(|| "the egress state folder is not held".to_string())?
}

/// The same for the attempts file.
fn update_attempts(
    egress: &Egress,
    settings: &WorkerConfig,
    change: impl FnOnce(&mut std::collections::BTreeMap<String, Attempt>),
) {
    egress.with_state_folder(settings, |folder| {
        let _held = key_files();
        let path = folder.join("egress-key-attempts.json");
        let mut attempts = load_attempts(&path);
        let before = serde_json::to_value(&attempts).ok();
        change(&mut attempts);
        // Nothing changed, nothing written: no file is made for no attempt.
        if serde_json::to_value(&attempts).ok() != before {
            save_attempts(&path, &attempts);
        }
    });
}

/// Which code an admin API refusal of a credential gives, if it is one.
fn credential_refusal(error: &str, tag: &str, connect: crate::connect::Row) -> Option<Down> {
    if error.starts_with("no_credentials:") {
        let code = if matches!(
            connect,
            crate::connect::Row::Refused | crate::connect::Row::NotYet
        ) {
            ReasonCode::ConnectRefused
        } else {
            ReasonCode::NoAccount
        };
        return Some(Down::coded(Phase::NeedsAccount, code, tag));
    }
    if error.starts_with("unauthorized:") {
        return Some(Down::coded(
            Phase::NeedsAccount,
            ReasonCode::AccountRefused,
            tag,
        ));
    }
    None
}

/// Asks Tailscale to delete a key; whether it is gone (deleted now, or not there any more).
async fn delete_key(api: &Api, record: &Minted) -> bool {
    match keys::delete(
        api,
        keys::KeyInput {
            key_id: record.key_id.clone(),
        },
    )
    .await
    {
        Ok(_) => true,
        // Gone, when the key was made on this very tailnet by name. With `-` the credential's
        // tailnet may have changed since, and its not_found says nothing of the key.
        Err(error)
            if error.starts_with("not_found:")
                && record.tailnet != "-"
                && !record.tailnet.is_empty()
                && record.tailnet == api.settings().tailnet =>
        {
            true
        }
        Err(error) => {
            tracing::warn!(route = %record.route, key = %record.key_id, %error, "a key that must go could not be deleted in Tailscale; it is asked again later");
            false
        }
    }
}

/// Held while the deletions are asked again; let go when dropped.
struct Flight<'a>(&'a std::sync::atomic::AtomicBool);

impl<'a> Flight<'a> {
    fn take(flag: &'a std::sync::atomic::AtomicBool) -> Option<Self> {
        use std::sync::atomic::Ordering;
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(flag))
    }
}

impl Drop for Flight<'_> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// What the store of a new key came to.
enum Stored {
    /// It is under the route's name now.
    Kept,
    /// The name holds a key of someone else's: the new key is not needed.
    Taken,
}

impl Egress {
    fn read_records(&self, path: &Path) -> Result<Vec<Minted>, String> {
        let records = load(path);
        let mut warned = self.records_warned.lock().unwrap();
        if let Err(error) = &records
            && warned.as_ref() != Some(error)
        {
            tracing::warn!(%error, "the list of keys made for egress routes was left as it is");
        }
        *warned = records.as_ref().err().cloned();
        records
    }

    /// Makes sure the route has a key its node can join with: one that resolves and is not a
    /// spent key of the worker's. Without one, makes it.
    pub(super) async fn ensure_key(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
    ) -> Result<(), Down> {
        let reference = route.key_reference(name);
        let secret = reference.strip_prefix("secret://").map(ToOwned::to_owned);
        let resolved = crate::api::secrets::resolve(&self.engine, &reference)
            .await
            .ok();
        let records = match self.read_records(&record_file(settings)) {
            Ok(records) => records,
            Err(_) => {
                // A key that resolves is used as it is (a spent one is refused at sign-in, and
                // nothing is replaced); only a route that needs a new key waits for the list.
                return match resolved {
                    Some(_) => Ok(()),
                    None => Err(Down::coded(
                        Phase::NotSetUp,
                        ReasonCode::KeyRecordsUnreadable,
                        &route.tag,
                    )),
                };
            }
        };
        // The value it holds when that is one of the worker's own keys for the route, spent.
        let replacing = match resolved {
            None => None,
            Some(value) => match worker_record(&records, name, &value) {
                None => {
                    // A key of the person's own under the route's name: it is theirs to use.
                    self.supersede(settings, name);
                    return Ok(());
                }
                Some(record) if record.usable(now_unix()) => return Ok(()),
                Some(record) => Some((value, record.clone())),
            },
        };
        let Some(secret) = secret.filter(|_| crate::api::secrets::reference(&reference).is_some())
        else {
            return Err(Down::coded(
                Phase::NotSetUp,
                ReasonCode::KeyNotMintable,
                &route.tag,
            ));
        };
        let every = settings.egress.mint_every_minutes;
        let wait = Duration::from_secs(every.saturating_mul(60));
        let attempt = self.mint_attempts.lock().unwrap().get(name).cloned();
        let remembered = attempt.is_some();
        if let Some((at, outcome)) = attempt
            && at.elapsed() < wait
        {
            return Err(outcome.unwrap_or_else(|| {
                Down::starting(format!(
                    "the route made a key {} min ago and makes the next once {every} min have passed",
                    at.elapsed().as_secs() / 60,
                ))
            }));
        }
        let now = now_unix();
        if !remembered
            && let Some(last) = load_attempts(&attempts_file(settings)).get(name).cloned()
            // A clock set back puts the attempt in the future: it holds nothing.
            && last.at <= now
            && now - last.at < wait.as_secs()
        {
            return Err(match (last.phase, last.code) {
                (Some(phase), Some(code)) => Down::coded(phase, code, &route.tag),
                _ => Down::starting(format!(
                    "the route made a key {} min ago and makes the next once {every} min have passed",
                    (now - last.at) / 60,
                )),
            });
        }
        let outcome = self.mint(settings, name, route, &secret, replacing).await;
        // Only a check that found no credential at all is not an attempt: connecting the account
        // takes effect at the next look. A refused credential waits like any other attempt.
        let no_credential = outcome.as_ref().err().is_some_and(|down| {
            matches!(
                down.code,
                Some(ReasonCode::NoAccount | ReasonCode::ConnectRefused)
            )
        });
        if !no_credential {
            let failed = outcome.clone().err();
            let attempt = Attempt {
                at: now_unix(),
                phase: failed.as_ref().map(|d| d.phase),
                code: failed.as_ref().and_then(|d| d.code),
            };
            update_attempts(self, settings, |attempts| {
                attempts.insert(name.to_string(), attempt);
            });
            self.mint_attempts
                .lock()
                .unwrap()
                .insert(name.to_string(), (Instant::now(), failed));
        }
        outcome
    }

    async fn mint(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
        secret: &str,
        replacing: Option<(String, Minted)>,
    ) -> Result<(), Down> {
        let tag = route.tag.as_str();
        let api = self.api_for(route);
        // Nothing is replaced or asked for until a credential is there.
        if let Err(error) = api.token_ready().await {
            return Err(self.mint_refusal(&api, name, &error, tag).await);
        }
        if replacing.is_none()
            && let Err(error) = crate::api::secrets::ensure_free(&self.engine, secret).await
        {
            return Err(self.mint_refusal(&api, name, &error, tag).await);
        }
        let expiry = settings.egress.key_expiry_minutes.saturating_mul(60);
        let mut body = keys::auth_key_body(false, false, true, &[tag.to_string()]);
        body["description"] = json!(format!("{DESCRIPTION_PREFIX}{name}"));
        body["expirySeconds"] = json!(expiry);
        let (key, value) = match keys::mint(&api, body).await {
            Ok(minted) => minted,
            Err(error) => return Err(self.mint_refusal(&api, name, &error, tag).await),
        };
        let minted_at = now_unix();
        let record = Minted {
            route: name.to_string(),
            key_id: key.id.clone(),
            secret: secret.to_string(),
            tags: key.tags.clone(),
            asked_tag: tag.to_string(),
            minted_at,
            expires_at: minted_at.saturating_add(expiry),
            joined_at: None,
            superseded: false,
            account: route.account.clone(),
            refused: false,
            rejected: false,
            retired: false,
            deleted: false,
            delete_tries: 0,
            tailnet: api.settings().tailnet,
        };
        if key.tags != [tag] || key.reusable || key.ephemeral || !key.preauthorized {
            // Never stored: a key that is not exactly what was asked for is deleted at once.
            tracing::warn!(route = name, key = %key.id, tags = ?key.tags, "a key made for the route was not as asked; deleting it");
            drop(value);
            self.reject(settings, &api, record).await;
            return Err(Down::coded(Phase::NotSetUp, ReasonCode::MintFailed, tag));
        }
        let stored = match &replacing {
            None => crate::api::secrets::store(&self.engine, secret, value.expose(), &[])
                .await
                .map(|_| Stored::Kept)
                .or_else(|error| {
                    if error.starts_with("secret_exists:") {
                        Ok(Stored::Taken)
                    } else {
                        Err(error)
                    }
                }),
            Some((old, _)) => self.replace(secret, old, value.expose()).await,
        };
        match stored {
            Ok(Stored::Kept) => {}
            Ok(Stored::Taken) => {
                // Someone put a key there meanwhile: it is theirs, and the new key goes.
                drop(value);
                tracing::info!(route = name, key = %key.id, "the route's name took a key of someone else's meanwhile; the new key goes");
                self.reject(settings, &api, record).await;
                self.supersede(settings, name);
                return Ok(());
            }
            Err(error) => {
                // The store failed, or did not say. Kept after all: it is the route's key.
                let landed =
                    crate::api::secrets::resolve(&self.engine, &format!("secret://{secret}"))
                        .await
                        .is_ok_and(|now| record.holds(&now));
                drop(value);
                if landed {
                    // Its code only: the error never carries the value, but say no more of it.
                    let code = error.split(':').next().unwrap_or("unknown");
                    tracing::warn!(route = name, key = %key.id, store_error = %code, "storing the route's new key answered an error, but it was kept");
                } else {
                    // Not kept: the key would stay valid in Tailscale with nobody holding it. Its
                    // record stays, so a store that lands later is still known as the worker's.
                    tracing::warn!(route = name, key = %key.id, "the route's new key could not be stored; deleting it");
                    self.reject(settings, &api, record).await;
                    return Err(self.mint_refusal(&api, name, &error, tag).await);
                }
            }
        }
        tracing::info!(route = name, key = %key.id, "made the route's auth key");
        let replaced = replacing.map(|(_, old)| old);
        push_record(self, settings, record);
        if let Some(old) = replaced.filter(|old| old.joined_at.is_none()) {
            // Its node never joined with it: it could still add a device, so it goes.
            let _ = update_records(self, settings, |records| {
                if let Some(entry) = records.iter_mut().find(|m| m.key_id == old.key_id) {
                    entry.retired = true;
                }
            });
            self.retry_deletes(settings, true).await;
        }
        Ok(())
    }

    /// Puts `value` where the worker's own spent key `old` is, only if `old` is still there.
    async fn replace(&self, secret: &str, old: &str, value: &str) -> Result<Stored, String> {
        let answer = (self.engine)(
            "secrets::compare-and-set".to_string(),
            json!({ "name": secret, "expected": old, "value": value }),
        )
        .await
        .map_err(|error| {
            format!("secret_unavailable: replacing secret://{secret} failed ({error})")
        })?;
        Ok(
            if answer.get("swapped").and_then(Value::as_bool) == Some(true) {
                Stored::Kept
            } else {
                Stored::Taken
            },
        )
    }

    /// Deletes a key that is not to be used, and records it either way, so the list of keys
    /// shows it until Tailscale confirms the deletion.
    async fn reject(&self, settings: &WorkerConfig, api: &Api, mut record: Minted) {
        record.rejected = true;
        record.delete_tries = 1;
        record.deleted = delete_key(api, &record).await;
        push_record(self, settings, record);
    }

    /// Asks again for the deletion of the keys that must go and have not, a few times each;
    /// at most once a minute unless `now`.
    pub(super) async fn retry_deletes(&self, settings: &WorkerConfig, now: bool) {
        // One at a time: an overlapping pass or call leaves it to the one already asking.
        let Some(_flight) = Flight::take(&self.deleting) else {
            return;
        };
        {
            let mut last = self.last_delete_retry.lock().unwrap();
            if !now && last.is_some_and(|at| at.elapsed() < DELETE_RETRY) {
                return;
            }
            *last = Some(Instant::now());
        }
        // Key files are written only by the process that holds the state folder.
        if self.with_state_folder(settings, |_| ()).is_none() {
            return;
        }
        let Ok(records) = load_held(settings) else {
            return;
        };
        let due: Vec<Minted> = records.into_iter().filter(Minted::to_delete).collect();
        for record in due {
            let api = self.api_for(&RouteConfig {
                account: record.account.clone(),
                ..RouteConfig::default()
            });
            let deleted = delete_key(&api, &record).await;
            let _ = update_records(self, settings, |records| {
                if let Some(entry) = records.iter_mut().find(|m| m.key_id == record.key_id) {
                    entry.delete_tries += 1;
                    entry.deleted = deleted;
                }
            });
        }
    }

    /// A key supplied by the person takes precedence over keys the worker made.
    pub fn supersede(&self, settings: &WorkerConfig, route: &str) {
        let _ = update_records(self, settings, |records| {
            for record in records.iter_mut().filter(|m| m.route == route) {
                record.superseded = true;
            }
        });
    }

    /// Tailscale refused the key the node signed in with: when it is one of the worker's own,
    /// it is spent, and the next attempt makes another.
    pub(super) fn key_refused(&self, settings: &WorkerConfig, name: &str, value: &str) {
        let _ = update_records(self, settings, |records| {
            if let Some(record) = records
                .iter_mut()
                .rev()
                .find(|m| m.route == name && !m.superseded && m.holds(value))
            {
                record.refused = true;
            }
        });
    }

    /// The words for a refused key request.
    async fn mint_refusal(&self, api: &Api, name: &str, error: &str, tag: &str) -> Down {
        let connect = *self.connect_row.lock().unwrap();
        if let Some(down) = credential_refusal(error, tag, connect) {
            return down;
        }
        let coded = |code| Down::coded(Phase::NotSetUp, code, tag);
        if error.starts_with("forbidden:") {
            return coded(ReasonCode::MissingScopeAuthKeys);
        }
        if error.starts_with("invalid_request:") && error.contains("tag") {
            return coded(Self::tag_cause(api, tag).await);
        }
        if error.starts_with("secret_exists:") {
            return coded(ReasonCode::KeyUnreadable);
        }
        if error.starts_with("secret_unavailable:") {
            return coded(ReasonCode::SecretsUnavailable);
        }
        tracing::warn!(route = name, %error, "the route's key could not be made");
        coded(ReasonCode::MintFailed)
    }

    /// Whether the tag is missing from the policy's `tagOwners` or just not the credential's.
    async fn tag_cause(api: &Api, tag: &str) -> ReasonCode {
        let Ok(policy) = policy::get(api, policy::GetInput {}).await else {
            return ReasonCode::TagNotOwned;
        };
        let owned = crate::api::hujson::parse(&policy.policy)
            .ok()
            .and_then(|value| value.get("tagOwners").cloned())
            .and_then(|owners| owners.as_object().map(|o| o.contains_key(tag)));
        match owned {
            Some(false) => ReasonCode::TagNotInPolicy,
            _ => ReasonCode::TagNotOwned,
        }
    }

    /// Approves the route's own device, which waits for approval: the one whose StableID and
    /// node key the route's daemon reports, and only while it carries exactly the route's tag.
    pub(super) async fn approve(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
        status: &Status,
    ) -> Result<(), Down> {
        let tag = route.tag.as_str();
        let key = format!("{name}#approve");
        let every = Duration::from_secs(settings.egress.mint_every_minutes.saturating_mul(60));
        if let Some((at, outcome)) = self.mint_attempts.lock().unwrap().get(&key).cloned()
            && at.elapsed() < every
        {
            // Approved a moment ago: it is on its way, not waiting for a person.
            return Err(outcome
                .unwrap_or_else(|| Down::starting("the route's device was approved; it starts")));
        }
        let outcome = self
            .approve_once(&self.api_for(route), name, tag, status)
            .await;
        self.mint_attempts
            .lock()
            .unwrap()
            .insert(key, (Instant::now(), outcome.clone().err()));
        outcome
    }

    async fn approve_once(
        &self,
        api: &Api,
        name: &str,
        tag: &str,
        status: &Status,
    ) -> Result<(), Down> {
        let needed = || Down::coded(Phase::NotSetUp, ReasonCode::ApprovalNeeded, tag);
        let connect = *self.connect_row.lock().unwrap();
        let refused = |error: &str| {
            if let Some(down) = credential_refusal(error, tag, connect) {
                down
            } else if error.starts_with("forbidden:") {
                Down::coded(Phase::NotSetUp, ReasonCode::MissingScopeDevicesCore, tag)
            } else {
                tracing::warn!(route = name, %error, "the route's device was not approved");
                needed()
            }
        };
        let Some(me) = status
            .me
            .as_ref()
            .filter(|me| !me.id.is_empty() && !me.node_key.is_empty())
        else {
            return Err(needed());
        };
        let device = segment("device", &me.id).map_err(|_| needed())?;
        let answer = api
            .send(Request::get(format!("/device/{device}")).query("fields", "all"))
            .await
            .map_err(|error| refused(&error))?;
        let text = |field: &str| answer.body.get(field).and_then(Value::as_str);
        let tags = crate::functions::devices::strings(&answer.body, "tags");
        if text("nodeId") != Some(me.id.as_str())
            || text("nodeKey") != Some(me.node_key.as_str())
            || tags != [tag]
        {
            tracing::warn!(
                route = name,
                "the device waiting for approval is not the route's own node with only its tag; it is left alone"
            );
            return Err(needed());
        }
        if answer.body.get("authorized").and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        api.send(
            Request::post(
                format!("/device/{device}/authorized"),
                json!({ "authorized": true }),
            )
            .discard_body(),
        )
        .await
        .map_err(|error| refused(&error))?;
        tracing::info!(route = name, "approved the route's device");
        Ok(())
    }

    pub(super) fn made_key(
        &self,
        settings: &WorkerConfig,
        name: &str,
        value: &str,
    ) -> Option<bool> {
        self.read_records(&record_file(settings))
            .ok()
            .map(|records| worker_record(&records, name, value).is_some())
    }

    /// The route's node is signed in. A key the worker made for it is spent now; a node that
    /// joined with one stays down unless it carries exactly the route's tag.
    pub(super) fn joined(
        &self,
        settings: &WorkerConfig,
        name: &str,
        route: &RouteConfig,
        status: &Status,
        worker_key: &mut bool,
    ) -> Result<(), Down> {
        if let Ok(mine) = update_records(self, settings, |records| {
            let record = records
                .iter_mut()
                .rev()
                .find(|m| m.route == name && !m.superseded && !m.rejected)?;
            record.joined_at.get_or_insert_with(now_unix);
            Some(())
        }) {
            *worker_key = mine.is_some();
        }
        if !*worker_key {
            return Ok(());
        }
        match &status.me {
            Some(me) if me.tags != [route.tag.as_str()] => Err(Down::coded(
                Phase::NotSetUp,
                ReasonCode::TagMissing,
                &route.tag,
            )),
            _ => Ok(()),
        }
    }

    /// Moves every route's last key attempt `by` into the past, as if that time had passed.
    #[doc(hidden)]
    pub fn backdate_mint_attempts(&self, by: Duration) {
        update_attempts(self, &self.settings(), |attempts| {
            for at in attempts.values_mut() {
                at.at = at.at.saturating_sub(by.as_secs());
            }
        });
        for (at, _) in self.mint_attempts.lock().unwrap().values_mut() {
            *at = at.checked_sub(by).unwrap_or(*at);
        }
        for (at, _) in self.waiting.lock().unwrap().values_mut() {
            *at = at.checked_sub(by).unwrap_or(*at);
        }
    }

    /// Asks again at once for the deletion of every key that must go.
    #[doc(hidden)]
    pub async fn retry_deletes_now(&self) {
        self.retry_deletes(&self.settings(), true).await;
    }

    /// Forgets when each route last looked for its key, so the next pass looks again at once.
    #[doc(hidden)]
    pub fn forget_key_waits(&self) {
        self.waiting.lock().unwrap().clear();
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct KeysListInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct KeysListOutput {
    /// Every auth key this worker made for a route's node, newest last: those in its own list,
    /// and any the tailnet holds with the description it gives them.
    pub keys: Vec<MintedKey>,
    /// Why the tailnet's own view of the keys could not be read, per account (`""` is the
    /// worker's own credential); for those the list says only what the worker recorded.
    pub api_errors: std::collections::BTreeMap<String, String>,
    /// Why the worker's own list of the keys it made could not be read; the list then shows
    /// only what the tailnet holds with the description it gives them.
    pub records_error: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MintedKey {
    /// The route it was made for.
    pub route: String,
    /// Never stored or used: not as asked, or its store did not succeed.
    pub rejected: bool,
    /// Tailscale confirmed its deletion (asked for a rejected key, and for one replaced before
    /// its node joined).
    pub deleted: bool,
    /// Tailscale refused it when the route's node signed in.
    pub refused: bool,
    /// Replaced before the route's node joined with it, so it is to be deleted in Tailscale;
    /// with `deleted` false, that deletion has not succeeded.
    pub retired: bool,
    /// The connected account it was made with; none for the worker's own credential.
    pub account: Option<String>,
    /// The key's id in the tailnet.
    pub key_id: String,
    /// Its tags, as the tailnet reports them (as recorded when the tailnet was not read).
    pub tags: Vec<String>,
    /// The tag it was meant to carry: the route's tag when it was made.
    pub route_tag: Option<String>,
    /// It carries exactly one tag, the route's.
    pub only_route_tag: bool,
    /// Usable more than once (never, for a key the worker made).
    pub reusable: bool,
    /// Devices it adds are removed once offline (never, for a key the worker made).
    pub ephemeral: bool,
    /// The tailnet still lists it; false once it was deleted, or when it was not read.
    pub in_tailnet: bool,
    /// It can no longer be used (expired, revoked or used up), as the tailnet says.
    pub invalid: Option<bool>,
    /// When it was made, Unix seconds, as recorded.
    pub minted_at: Option<u64>,
    /// When the route's node joined with it, Unix seconds.
    pub joined_at: Option<u64>,
}

/// `tailscale::egress::keys::list`.
pub async fn list(egress: &Egress, _: KeysListInput) -> KeysListOutput {
    let settings = egress.settings();
    let (records, records_error) = match load_held(&settings) {
        Ok(records) => (records, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    // Each account is read as itself: the worker's own credential, and every account a route
    // names or a recorded key was made with.
    let mut accounts: std::collections::BTreeSet<String> = records
        .iter()
        .map(|m| m.account.clone())
        .chain(settings.egress.routes.values().map(|r| r.account.clone()))
        .filter(|a| a.is_empty() || super::config::valid_account(a))
        .collect();
    accounts.insert(String::new());
    let mut listed: Vec<(String, Key)> = Vec::new();
    let mut api_errors = std::collections::BTreeMap::new();
    for account in accounts {
        let route = RouteConfig {
            account: account.clone(),
            ..RouteConfig::default()
        };
        match keys::list(&egress.api_for(&route), keys::ListInput { all: true }).await {
            Ok(found) => listed.extend(found.keys.into_iter().map(|k| (account.clone(), k))),
            Err(error) => {
                api_errors.insert(account, error);
            }
        }
    }
    let find = |account: &str, id: &str| {
        listed
            .iter()
            .find(|(a, k)| a == account && k.id == id)
            .map(|(_, k)| k)
    };
    let row = |route: String,
               account: &str,
               route_tag: Option<String>,
               key: Option<&Key>,
               record: Option<&Minted>| {
        let tags = key.map_or_else(
            || record.map(|m| m.tags.clone()).unwrap_or_default(),
            |k| k.tags.clone(),
        );
        MintedKey {
            only_route_tag: route_tag
                .as_deref()
                .is_some_and(|t| tags.len() == 1 && tags[0] == t),
            route,
            account: Some(account.to_string()).filter(|a| !a.is_empty()),
            rejected: record.is_some_and(|m| m.rejected),
            deleted: record.is_some_and(|m| m.deleted),
            refused: record.is_some_and(|m| m.refused),
            retired: record.is_some_and(|m| m.retired),
            key_id: key
                .map(|k| k.id.clone())
                .or_else(|| record.map(|m| m.key_id.clone()))
                .unwrap_or_default(),
            tags,
            route_tag,
            reusable: key.is_some_and(|k| k.reusable),
            ephemeral: key.is_some_and(|k| k.ephemeral),
            in_tailnet: key.is_some(),
            invalid: key.map(|k| k.invalid),
            minted_at: record.map(|m| m.minted_at),
            joined_at: record.and_then(|m| m.joined_at),
        }
    };
    let mut rows: Vec<MintedKey> = records
        .iter()
        .map(|m| {
            // The tag it was asked for, else (a record from before that was kept) the route's.
            let route_tag = Some(m.asked_tag.clone())
                .filter(|t| !t.is_empty())
                .or_else(|| settings.egress.routes.get(&m.route).map(|r| r.tag.clone()));
            row(
                m.route.clone(),
                &m.account,
                route_tag,
                find(&m.account, &m.key_id),
                Some(m),
            )
        })
        .collect();
    let mut seen: std::collections::HashSet<&str> =
        records.iter().map(|m| m.key_id.as_str()).collect();
    for (account, key) in &listed {
        if !seen.insert(key.id.as_str()) {
            continue;
        }
        let Some(route) = key.description.strip_prefix(DESCRIPTION_PREFIX) else {
            continue;
        };
        let route_tag = settings.egress.routes.get(route).map(|r| r.tag.clone());
        rows.push(row(route.to_string(), account, route_tag, Some(key), None));
    }
    KeysListOutput {
        keys: rows,
        api_errors,
        records_error,
    }
}

#[cfg(test)]
mod tests {
    use super::{KEEP, Minted, load, save};

    #[test]
    fn a_pending_deletion_stays_listed_until_its_key_has_been_expired_a_day() {
        let now = super::now_unix();
        let record = |id: usize| -> Minted {
            serde_json::from_value(serde_json::json!({
                "route": "home", "key_id": format!("k{id}"), "secret": "S", "tags": [],
                "minted_at": id, "expires_at": now + 3600, "deleted": false,
            }))
            .unwrap()
        };
        // The first ten are older than the newest KEEP.
        let mut records: Vec<Minted> = (0..KEEP + 10).map(record).collect();
        // Pending, its key still valid: stays, rejected or retired.
        records[0].rejected = true;
        records[1].retired = true;
        // Spent and not pending: goes, like any record past the newest KEEP.
        // records[2] as made.
        // Pending, expired an hour ago, tries left: stays until a day has passed.
        records[3].rejected = true;
        records[3].expires_at = now - 3600;
        // Pending, expired over a day ago, tries left: goes, it can add no device.
        records[4].rejected = true;
        records[4].expires_at = now - super::EXPIRED_MARGIN - 1;
        // Pending, expired over a day ago, out of tries: goes.
        records[5].retired = true;
        records[5].expires_at = 1;
        records[5].delete_tries = super::DELETE_TRIES;
        // Already deleted: goes.
        records[6].rejected = true;
        records[6].deleted = true;
        let dir = std::env::temp_dir().join(format!("ts-records-{}", std::process::id()));
        let path = dir.join("egress-keys.json");
        save(&path, &records);
        let kept = load(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let ids: Vec<&str> = kept.iter().map(|m| m.key_id.as_str()).collect();
        for stays in ["k0", "k1", "k3"] {
            assert!(ids.contains(&stays), "{stays}");
        }
        for goes in ["k2", "k4", "k5", "k6"] {
            assert!(!ids.contains(&goes), "{goes}");
        }
        assert_eq!(kept.len(), KEEP + 3);
    }

    #[test]
    fn a_reader_never_sees_part_of_the_list() {
        let dir = std::env::temp_dir().join(format!("ts-atomic-{}", std::process::id()));
        let path = dir.join("egress-keys.json");
        let record = |id: usize| -> Minted {
            serde_json::from_value(serde_json::json!({
                "route": "home", "key_id": format!("k{id}"), "secret": "S", "tags": ["tag:egress"],
                "minted_at": id, "expires_at": u64::MAX,
            }))
            .unwrap()
        };
        save(&path, &[record(0)]);
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (started, ready) = std::sync::mpsc::channel();
        let reader = {
            let (path, done) = (path.clone(), done.clone());
            std::thread::spawn(move || {
                let mut reads = 0;
                while !done.load(std::sync::atomic::Ordering::Acquire) {
                    // Every read sees a whole list, never an empty or cut one.
                    let records = load(&path).expect("a whole list");
                    assert!(!records.is_empty());
                    reads += 1;
                    if reads == 1 {
                        started.send(()).unwrap();
                    }
                }
                reads
            })
        };
        ready.recv().expect("reader started");
        for n in 1..100 {
            save(&path, &(0..n % KEEP + 1).map(record).collect::<Vec<_>>());
        }
        done.store(true, std::sync::atomic::Ordering::Release);
        let reads = reader.join().expect("the reader saw only whole lists");
        assert_eq!(load(&path).unwrap().len(), 99 % KEEP + 1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(reads > 0);
    }

    #[test]
    fn a_key_is_the_records_only_by_its_whole_id() {
        // Auth keys as Tailscale's API reference shows them: tskey-auth-<id>-<secret>.
        let record: Minted = serde_json::from_value(serde_json::json!({
            "route": "home", "key_id": "k123456CNTRL", "secret": "S", "tags": [],
            "minted_at": 0, "expires_at": 0,
        }))
        .unwrap();
        assert!(record.holds("tskey-auth-k123456CNTRL-abcdefg"));
        for not_it in [
            "tskey-auth-k123456CNTRLX-abc",
            "tskey-auth-k12345-6CNTRL-abc",
            "tskey-client-k123456CNTRL-abc",
            "something else",
        ] {
            assert!(!record.holds(not_it), "{not_it}");
        }
    }
}
