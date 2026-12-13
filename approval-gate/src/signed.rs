//! Decisions signed by a decider's own device.
//!
//! `deciders` admits a caller by the name the engine stamps on its
//! connection, and any process that reaches the engine may choose that name.
//! With `decider_keys` set, a decision also needs an OpenSSH signature
//! (SSHSIG, namespace [`NAMESPACE`]) by one of those keys over exactly that
//! decision: the decider asks for a challenge (`approval::challenge`), signs
//! its message on the device that holds the key (`ssh-keygen -Y sign`, with a
//! key kept in a Secure Enclave or on a FIDO2 token), and sends the signature
//! and the challenge's nonce with the decision. A challenge is taken once and
//! lasts [`CHALLENGE_TTL_MS`]; its message binds the decision function, the
//! request (by digest), and, for a decision on a held call, the gate's own
//! copy of that call (its function, namespace and arguments digest), so a
//! signature cannot be spent on another call, another request, or twice.
//!
//! With `decider_keys` empty, nothing here applies: decisions need only a
//! decider's name, as before.

use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ssh_key::{Algorithm, PublicKey, SshSig};

/// The SSHSIG namespace a decision is signed in (`ssh-keygen -Y sign -n`).
pub const NAMESPACE: &str = "approval";
/// How long a challenge may be answered.
pub const CHALLENGE_TTL_MS: u64 = 120_000;
/// Challenges kept at once: an older one is dropped first.
pub const CHALLENGE_LIMIT: usize = 1_000;

/// The request fields a signed decision carries beside its own.
pub const SIGNATURE_FIELD: &str = "signature";
pub const NONCE_FIELD: &str = "nonce";

/// FIDO2 signature flags (the byte before the counter in an `sk-` signature).
const FLAG_USER_PRESENT: u8 = 0x01;
const FLAG_USER_VERIFIED: u8 = 0x04;

fn yes() -> bool {
    true
}

/// A public key whose signature a decision needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeciderKey {
    /// A name for the key, shown in logs (`laptop`, `token`).
    pub id: String,
    /// The OpenSSH public key line (`ecdsa-sha2-nistp256 AAAA… comment`).
    /// Ed25519, ECDSA P-256 (a Secure Enclave key), and their FIDO2 forms
    /// (`sk-ssh-ed25519@openssh.com`, `sk-ecdsa-sha2-nistp256@openssh.com`).
    pub public_key: String,
    /// For a FIDO2 key: the signature must say the person was verified (PIN
    /// or biometric, `ssh-keygen -O verify-required`), not only present.
    /// User presence is always required. Default true.
    #[serde(default = "yes")]
    pub user_verification: bool,
}

const ALLOWED: [Algorithm; 4] = [
    Algorithm::Ed25519,
    Algorithm::SkEd25519,
    Algorithm::Ecdsa {
        curve: ssh_key::EcdsaCurve::NistP256,
    },
    Algorithm::SkEcdsaSha2NistP256,
];

fn parse_key(key: &DeciderKey) -> Result<PublicKey, String> {
    let parsed = PublicKey::from_openssh(key.public_key.trim())
        .map_err(|e| format!("key {:?} is not an OpenSSH public key: {e}", key.id))?;
    if !ALLOWED.contains(&parsed.algorithm()) {
        return Err(format!(
            "key {:?} is {}; a decider key is Ed25519 or ECDSA P-256, plain or FIDO2",
            key.id,
            parsed.algorithm()
        ));
    }
    Ok(parsed)
}

/// Why `keys` cannot be used as written, if they cannot: each parses, has an
/// allowed algorithm, and has a distinct, non-empty id.
pub fn check_keys(keys: &[DeciderKey]) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    for key in keys {
        if key.id.trim().is_empty() {
            return Err("every key needs an id".into());
        }
        if !ids.insert(key.id.as_str()) {
            return Err(format!("key id {:?} is given twice", key.id));
        }
        parse_key(key)?;
    }
    Ok(())
}

/// What a decision on a held call is bound to: the gate's own copy of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeldBinding {
    pub function_id: String,
    pub namespace: Option<String>,
    pub arguments_digest: String,
}

#[derive(Debug, Clone)]
struct Challenge {
    function_id: String,
    request_digest: String,
    held: Option<HeldBinding>,
    expires_at: u64,
    issued: u64,
}

/// A challenge as the decider receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Issued {
    pub nonce: String,
    pub expires_at: u64,
    /// The SSHSIG namespace to sign in.
    pub namespace: String,
    /// The exact text to sign.
    pub message: String,
}

/// The request without the two fields a signed decision adds.
pub fn unsigned(request: &Value) -> Value {
    let mut out = request.clone();
    if let Some(fields) = out.as_object_mut() {
        fields.remove(SIGNATURE_FIELD);
        fields.remove(NONCE_FIELD);
    }
    out
}

/// The text a decider signs: one line of JSON, keys in one order, so the
/// device signs what the gate checks byte for byte.
pub fn message(
    function_id: &str,
    request_digest: &str,
    held: Option<&HeldBinding>,
    nonce: &str,
    expires_at: u64,
) -> String {
    // Built by the gate on both sides (when it issues the challenge and when
    // it checks the signature), and the device signs the text it was sent.
    json!({
        "v": 1,
        "decision": function_id,
        "request": request_digest,
        "held": held,
        "nonce": nonce,
        "expires_at": expires_at,
    })
    .to_string()
}

fn fresh_nonce() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("no randomness for a challenge: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The challenges issued and not yet taken.
#[derive(Debug, Default)]
pub struct Challenges {
    inner: Mutex<HashMap<String, Challenge>>,
    counter: std::sync::atomic::AtomicU64,
}

impl Challenges {
    /// Issue a challenge for `function_id` with `request` (its unsigned form
    /// is digested), bound to `held` when the decision is on a held call.
    pub fn issue(
        &self,
        function_id: &str,
        request: &Value,
        held: Option<HeldBinding>,
        now: u64,
    ) -> Result<Issued, String> {
        let nonce = fresh_nonce()?;
        let expires_at = now + CHALLENGE_TTL_MS;
        let request_digest = crate::receipts::arguments_digest(&unsigned(request));
        let text = message(
            function_id,
            &request_digest,
            held.as_ref(),
            &nonce,
            expires_at,
        );
        let issued = self
            .counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut inner = self.inner.lock().expect("challenges lock");
        inner.retain(|_, c| c.expires_at > now);
        if inner.len() >= CHALLENGE_LIMIT
            && let Some(oldest) = inner
                .iter()
                .min_by_key(|(_, c)| c.issued)
                .map(|(k, _)| k.clone())
        {
            inner.remove(&oldest);
        }
        inner.insert(
            nonce.clone(),
            Challenge {
                function_id: function_id.to_string(),
                request_digest,
                held,
                expires_at,
                issued,
            },
        );
        Ok(Issued {
            nonce,
            expires_at,
            namespace: NAMESPACE.to_string(),
            message: text,
        })
    }

    /// Take the challenge `nonce` names (it is gone whether or not the rest
    /// holds) and check that `signature` is one of `keys` over the message it
    /// issued for this same decision, request and held call.
    #[allow(clippy::too_many_arguments)]
    pub fn verify(
        &self,
        function_id: &str,
        request: &Value,
        held: Option<&HeldBinding>,
        nonce: &str,
        signature: &str,
        keys: &[DeciderKey],
        now: u64,
    ) -> Result<String, String> {
        let challenge = self
            .inner
            .lock()
            .expect("challenges lock")
            .remove(nonce)
            .ok_or("no such challenge: ask approval::challenge again")?;
        if challenge.expires_at <= now {
            return Err("the challenge expired: ask approval::challenge again".into());
        }
        if challenge.function_id != function_id {
            return Err(format!(
                "the challenge was for {}, not {function_id}",
                challenge.function_id
            ));
        }
        let request_digest = crate::receipts::arguments_digest(&unsigned(request));
        if challenge.request_digest != request_digest {
            return Err("the request is not the one the challenge was for".into());
        }
        if challenge.held.as_ref() != held {
            return Err("the held call is not the one the challenge was for".into());
        }
        let text = message(
            function_id,
            &challenge.request_digest,
            challenge.held.as_ref(),
            nonce,
            challenge.expires_at,
        );
        let sig = SshSig::from_pem(signature.trim())
            .map_err(|e| format!("the signature is not an SSHSIG: {e}"))?;
        for key in keys {
            let Ok(public) = parse_key(key) else { continue };
            if public.verify(NAMESPACE, text.as_bytes(), &sig).is_ok() {
                sk_flags_hold(&sig, key)?;
                return Ok(key.id.clone());
            }
        }
        Err("the signature is by no decider key".into())
    }
}

/// For a FIDO2 signature: the person was present, and verified when the key
/// asks for it. A plain key carries no flags; its device decides.
fn sk_flags_hold(sig: &SshSig, key: &DeciderKey) -> Result<(), String> {
    let algorithm = sig.algorithm();
    if algorithm != Algorithm::SkEd25519 && algorithm != Algorithm::SkEcdsaSha2NistP256 {
        return Ok(());
    }
    let bytes = sig.signature().as_bytes();
    // flags (1 byte) then counter (4 bytes) end an `sk-` signature.
    let flags = bytes
        .len()
        .checked_sub(5)
        .and_then(|at| bytes.get(at))
        .copied()
        .ok_or("the FIDO2 signature has no flags")?;
    if flags & FLAG_USER_PRESENT == 0 {
        return Err(format!(
            "key {:?}: the token signed without the person touching it",
            key.id
        ));
    }
    if key.user_verification && flags & FLAG_USER_VERIFIED == 0 {
        return Err(format!(
            "key {:?}: the token signed without verifying the person (PIN or biometric); create the key with -O verify-required, or set user_verification: false",
            key.id
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::Signer;
    use sha2::{Digest, Sha256};
    use ssh_key::private::Ed25519Keypair;
    use ssh_key::public::{Ed25519PublicKey, KeyData, SkEd25519};
    use ssh_key::{HashAlg, LineEnding, PrivateKey, Signature};

    const SEED: [u8; 32] = [7; 32];
    const OTHER_SEED: [u8; 32] = [9; 32];
    const P384: &str = "ecdsa-sha2-nistp384 AAAAE2VjZHNhLXNoYTItbmlzdHAzODQAAAAIbmlzdHAzODQAAABhBMAsCqTObtJLE8XCtTb4vikuGBjvYTvqcIfwDAbJDpDsWOQ3Iye65X0WVvYx8jRLjIplzHkIIgv3uZF+YWfEBuGYNK9e6jWikpNhiFbDMsVQwG+CrpzOE2mleLVKeD4muA== test-p384";

    fn private(seed: [u8; 32]) -> PrivateKey {
        PrivateKey::from(Ed25519Keypair::from_seed(&seed))
    }

    fn key(id: &str, seed: [u8; 32]) -> DeciderKey {
        DeciderKey {
            id: id.into(),
            public_key: private(seed).public_key().to_openssh().unwrap(),
            user_verification: true,
        }
    }

    fn sign(seed: [u8; 32], message: &str) -> String {
        private(seed)
            .sign(NAMESPACE, HashAlg::Sha512, message.as_bytes())
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap()
    }

    /// A FIDO2 (`sk-ssh-ed25519`) signature with these flags, made as a token
    /// makes it: over sha256(application) || flags || counter || sha256(signed data).
    fn sign_sk(seed: [u8; 32], message: &str, flags: u8) -> (DeciderKey, String) {
        let signing = ed25519_dalek::SigningKey::from_bytes(&seed);
        let public = SkEd25519::new(Ed25519PublicKey(signing.verifying_key().to_bytes()), "ssh:");
        let signed = SshSig::signed_data(NAMESPACE, HashAlg::Sha512, message.as_bytes()).unwrap();
        let mut data = Sha256::digest(b"ssh:").to_vec();
        data.push(flags);
        data.extend([0, 0, 0, 1]);
        data.extend(Sha256::digest(&signed));
        let mut blob = signing.sign(&data).to_bytes().to_vec();
        blob.push(flags);
        blob.extend([0, 0, 0, 1]);
        let sig = SshSig::new(
            KeyData::SkEd25519(public.clone()),
            NAMESPACE,
            HashAlg::Sha512,
            Signature::new(Algorithm::SkEd25519, blob).unwrap(),
        )
        .unwrap();
        let line = PublicKey::from(KeyData::SkEd25519(public))
            .to_openssh()
            .unwrap();
        (
            DeciderKey {
                id: "token".into(),
                public_key: line,
                user_verification: true,
            },
            sig.to_pem(LineEnding::LF).unwrap(),
        )
    }

    fn request() -> Value {
        json!({ "session_id": "s_1", "function_call_id": "c_1", "decision": "allow" })
    }

    fn held() -> HeldBinding {
        HeldBinding {
            function_id: "pay::send".into(),
            namespace: None,
            arguments_digest: "sha256:abc".into(),
        }
    }

    #[test]
    fn keys_are_checked() {
        assert!(check_keys(&[key("laptop", SEED)]).is_ok());
        assert!(
            check_keys(&[key("a", SEED), key("a", OTHER_SEED)])
                .unwrap_err()
                .contains("twice")
        );
        let bad = DeciderKey {
            id: "x".into(),
            public_key: "not a key".into(),
            user_verification: true,
        };
        assert!(
            check_keys(&[bad])
                .unwrap_err()
                .contains("not an OpenSSH public key")
        );
        let p384 = DeciderKey {
            id: "x".into(),
            public_key: P384.into(),
            user_verification: true,
        };
        assert!(
            check_keys(&[p384])
                .unwrap_err()
                .contains("Ed25519 or ECDSA P-256")
        );
        let blank = DeciderKey {
            id: " ".into(),
            ..key("y", SEED)
        };
        assert!(check_keys(&[blank]).is_err());
    }

    #[test]
    fn a_signed_decision_passes_once() {
        let challenges = Challenges::default();
        let issued = challenges
            .issue("approval::resolve", &request(), Some(held()), 1_000)
            .unwrap();
        assert_eq!(issued.namespace, NAMESPACE);
        assert!(issued.message.contains(&issued.nonce));
        let signature = sign(SEED, &issued.message);
        let keys = [key("laptop", SEED)];
        let mut signed = request();
        signed["signature"] = json!(signature);
        signed["nonce"] = json!(issued.nonce);
        assert_eq!(
            challenges
                .verify(
                    "approval::resolve",
                    &signed,
                    Some(&held()),
                    &issued.nonce,
                    &signature,
                    &keys,
                    2_000
                )
                .unwrap(),
            "laptop"
        );
        // Taken: the same signature again is refused.
        assert!(
            challenges
                .verify(
                    "approval::resolve",
                    &signed,
                    Some(&held()),
                    &issued.nonce,
                    &signature,
                    &keys,
                    2_000
                )
                .unwrap_err()
                .contains("no such challenge")
        );
    }

    #[test]
    fn a_signature_fits_only_its_own_decision() {
        let keys = [key("laptop", SEED)];
        let challenges = Challenges::default();
        let attempt = |function_id: &str,
                       request: Value,
                       held: Option<HeldBinding>,
                       now: u64,
                       seed: [u8; 32]| {
            let issued = challenges
                .issue(
                    "approval::resolve",
                    &self::request(),
                    Some(self::held()),
                    1_000,
                )
                .unwrap();
            let signature = sign(seed, &issued.message);
            challenges
                .verify(
                    function_id,
                    &request,
                    held.as_ref(),
                    &issued.nonce,
                    &signature,
                    &keys,
                    now,
                )
                .unwrap_err()
        };
        assert!(
            attempt(
                "approval::resolve",
                request(),
                Some(held()),
                1_000 + CHALLENGE_TTL_MS,
                SEED
            )
            .contains("expired")
        );
        assert!(
            attempt("approval::set-mode", request(), Some(held()), 2_000, SEED)
                .contains("was for approval::resolve")
        );
        let mut deny = request();
        deny["decision"] = json!("deny");
        assert!(
            attempt("approval::resolve", deny, Some(held()), 2_000, SEED)
                .contains("not the one the challenge was for")
        );
        let other_call = HeldBinding {
            arguments_digest: "sha256:other".into(),
            ..held()
        };
        assert!(
            attempt(
                "approval::resolve",
                request(),
                Some(other_call),
                2_000,
                SEED
            )
            .contains("held call is not")
        );
        assert!(
            attempt(
                "approval::resolve",
                request(),
                Some(held()),
                2_000,
                OTHER_SEED
            )
            .contains("no decider key")
        );
        // A signature over another text from the same key is no signature of this one.
        let issued = challenges
            .issue("approval::resolve", &request(), Some(held()), 1_000)
            .unwrap();
        let wrong = sign(SEED, "something else");
        assert!(
            challenges
                .verify(
                    "approval::resolve",
                    &request(),
                    Some(&held()),
                    &issued.nonce,
                    &wrong,
                    &keys,
                    2_000
                )
                .unwrap_err()
                .contains("no decider key")
        );
    }

    #[test]
    fn a_fido2_signature_needs_the_person_present_and_verified() {
        let challenges = Challenges::default();
        let run = |flags: u8, verification: bool| {
            let issued = challenges
                .issue("approval::resolve", &request(), None, 1_000)
                .unwrap();
            let (mut key, signature) = sign_sk(SEED, &issued.message, flags);
            key.user_verification = verification;
            challenges.verify(
                "approval::resolve",
                &request(),
                None,
                &issued.nonce,
                &signature,
                &[key],
                2_000,
            )
        };
        assert_eq!(
            run(FLAG_USER_PRESENT | FLAG_USER_VERIFIED, true).unwrap(),
            "token"
        );
        assert!(
            run(FLAG_USER_PRESENT, true)
                .unwrap_err()
                .contains("without verifying the person")
        );
        assert_eq!(run(FLAG_USER_PRESENT, false).unwrap(), "token");
        assert!(
            run(FLAG_USER_VERIFIED, false)
                .unwrap_err()
                .contains("without the person touching it")
        );
    }

    #[test]
    fn challenges_are_bounded() {
        let challenges = Challenges::default();
        let first = challenges
            .issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        for _ in 0..CHALLENGE_LIMIT {
            challenges
                .issue("approval::resolve", &request(), None, 1_000)
                .unwrap();
        }
        let signature = sign(SEED, &first.message);
        assert!(
            challenges
                .verify(
                    "approval::resolve",
                    &request(),
                    None,
                    &first.nonce,
                    &signature,
                    &[key("k", SEED)],
                    2_000
                )
                .unwrap_err()
                .contains("no such challenge")
        );
    }

    #[test]
    fn the_request_is_signed_without_its_signature() {
        let mut signed = request();
        signed["signature"] = json!("x");
        signed["nonce"] = json!("y");
        assert_eq!(unsigned(&signed), request());
    }
}
