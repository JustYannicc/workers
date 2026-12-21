//! Only the password is generated. The existing vault key is sealed under
//! that password and held in a separate backend item, outside all snapshots.
use crate::Host;
use anyhow::{Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use hmac::{Hmac, Mac};
use iii_sdk::{CallRequest, IIIClient};
use rand::{RngCore, rngs::OsRng};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

pub struct Credentials {
    pub password: String,
    pub aws: Option<(String, String)>,
}
fn random() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    STANDARD.encode(bytes)
}

async fn request(iii: &IIIClient, op: &str, payload: Value) -> Result<Value> {
    iii.call(CallRequest {
        function_id: format!("secrets::{op}"),
        payload,
        action: None,
        timeout_ms: Some(30000),
    })
    .await
    .map_err(|_| anyhow!("secret operation failed"))
}

async fn secret(iii: &IIIClient, name: &str, initial: Option<String>) -> Result<String> {
    let worker = env::var("III_WORKER_NAME").unwrap_or_else(|_| "backup".into());
    let mut record = request(iii, "get", json!({"name":name})).await?;
    if record.is_null() {
        let value = initial.ok_or_else(|| anyhow!("missing secret"))?;
        let created = request(
            iii,
            "compare-and-set",
            json!({"name":name,"consumers":[worker],"expected":null,"value":value}),
        )
        .await?;
        ensure!(created["swapped"] == true, "secret creation failed");
        record = request(iii, "get", json!({"name":name})).await?;
    }
    ensure!(
        record["consumers"] == json!([worker]),
        "expected exclusive access"
    );
    ensure!(
        record["backend"].as_str().is_some_and(|s| !s.is_empty()),
        "recovery requires external secret storage"
    );
    let reply = request(iii, "resolve", json!({"ref":format!("secret://{name}")})).await?;
    Ok(reply["value"]
        .as_str()
        .filter(|v| !v.is_empty() && !v.contains(['\r', '\n']))
        .ok_or_else(|| anyhow!("missing value"))?
        .to_owned())
}

fn vault(path: &Path) -> Result<(String, String)> {
    let v: Value = serde_json::from_slice(&fs::read(path)?)?;
    let id = v["vault_id"]
        .as_str()
        .ok_or_else(|| anyhow!("invalid vault"))?;
    ensure!(
        id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'),
        "invalid vault id"
    );
    Ok((
        id.to_owned(),
        v["key_check"]
            .as_str()
            .ok_or_else(|| anyhow!("missing key check"))?
            .to_owned(),
    ))
}

fn verify(key: &[u8], check: &str) -> Result<()> {
    ensure!(key.len() == 32, "wrong key length");
    let mut h = <Hmac<Sha256> as Mac>::new_from_slice(key)?;
    h.update(b"iii-secrets/key-check/v1");
    let actual = format!("{:x}", h.finalize().into_bytes());
    ensure!(actual[..16] == *check, "wrong vault key");
    Ok(())
}

fn cipher(password: &str) -> XChaCha20Poly1305 {
    let mut h = Sha256::new();
    h.update(b"iii backup key v1\0");
    h.update(password);
    XChaCha20Poly1305::new(&h.finalize())
}

pub fn wrap(password: &str, id: &str, key: &[u8]) -> Result<String> {
    let mut nonce = [0; 24];
    OsRng.fill_bytes(&mut nonce);
    let sealed = cipher(password)
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: key,
                aad: id.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("cannot seal key"))?;
    Ok(STANDARD.encode([nonce.to_vec(), sealed].concat()))
}
pub fn unwrap(password: &str, id: &str, item: &str) -> Result<Vec<u8>> {
    let bytes = STANDARD.decode(item)?;
    ensure!(bytes.len() == 72, "invalid envelope");
    cipher(password)
        .decrypt(
            XNonce::from_slice(&bytes[..24]),
            Payload {
                msg: &bytes[24..],
                aad: id.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("cannot open key"))
}

pub async fn load(iii: &IIIClient, host: &Host, repo: &str) -> Result<Credentials> {
    let password = secret(iii, "BACKUP_REPOSITORY_PASSWORD", Some(random())).await?;
    ensure!(
        STANDARD.decode(&password)?.len() == 32,
        "invalid repository key"
    );
    // A vault that was moved leaves its old file and key behind. Backups would
    // hold those, and not the secrets in use.
    let path = host.project.join("data/secrets/vault.json");
    let status = request(iii, "status", json!({})).await?;
    let live = status["vault_path"]
        .as_str()
        .ok_or_else(|| anyhow!("unknown vault"))?;
    ensure!(
        host.project.join(live).canonicalize()? == path.canonicalize()?,
        "vault is not in its default place"
    );
    let (id, check) = vault(&path)?;
    let key_dir = env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        // As the secrets worker reads it.
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let file = key_dir.join("iii/secrets").join(format!("{id}.key"));
    let meta = file.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.permissions().mode() & 0o077 == 0,
        "unsafe master key permissions"
    );
    let key = STANDARD.decode(fs::read_to_string(&file)?.trim())?;
    verify(&key, &check)?;
    let envelope = secret(
        iii,
        &format!("BACKUP_VAULT_{id}"),
        Some(wrap(&password, &id, &key)?),
    )
    .await?;
    ensure!(
        unwrap(&password, &id, &envelope)? == key,
        "escrow check failed"
    );
    let aws = if repo.starts_with("s3:") {
        Some((
            secret(iii, "BACKUP_ACCESS_KEY_ID", None).await?,
            secret(iii, "BACKUP_SECRET_ACCESS_KEY", None).await?,
        ))
    } else {
        None
    };
    Ok(Credentials { password, aws })
}

// Offline only. Read the repository password and the encrypted key, on a line
// each, without echoing either one.
pub fn recover(vault_path: &Path, key_dir: &Path) -> Result<()> {
    let meta = key_dir.symlink_metadata()?;
    ensure!(
        meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
        "expected private recovery directory"
    );
    let (id, check) = vault(vault_path)?;
    let mut data = String::new();
    std::io::stdin().take(4096).read_to_string(&mut data)?;
    let mut fields = data.lines();
    let key = unwrap(
        fields.next().unwrap_or_default(),
        &id,
        fields.next().unwrap_or_default(),
    )?;
    verify(&key, &check)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(key_dir.join(format!("{id}.key")))?;
    file.write_all(STANDARD.encode(key).as_bytes())?;
    file.sync_all()?;
    Ok(())
}
