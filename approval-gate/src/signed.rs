//! Decisions signed by a decider's own device.
//!
//! `deciders` admits a caller by the name the engine stamps on its
//! connection, and any process that reaches the engine may choose that name.
//! With `decider_keys` set, a decision also needs an OpenSSH signature
//! (SSHSIG, namespace [`NAMESPACE`]) by one of those keys over exactly that
//! decision: the decider asks for a challenge (`approval::challenge`), signs
//! its message on the device that holds the key (`ssh-keygen -Y sign`, with a
//! key kept in a Secure Enclave or on a FIDO2 token), and sends the signature
//! and the challenge's nonce with the decision. A challenge lasts
//! [`CHALLENGE_TTL_MS`] and is spent by the first decision it signs. Its
//! message shows the decision function, the request itself and, for
//! `approval::resolve`, what the call or folder request is; through the
//! nonce it binds the request and, for `approval::resolve`, the gate's own
//! copy of the call and the stored record the resolve acts on. So a
//! signature cannot be spent on another call, another request, or twice.
//!
//! The gate keeps nothing for a challenge it issues: the nonce carries its
//! expiry, on the process's own clock, and a MAC, under a secret the process
//! draws once, over what it binds. Only a decision whose signature holds is
//! recorded (until its challenge has expired), so a caller without a key can
//! neither fill the gate's memory nor spend someone else's challenge, and no
//! change of the wall clock brings one back.
//!
//! With `decider_keys` empty, nothing here applies: decisions need only a
//! decider's name, as before.

use std::collections::HashMap;
use std::io::Read;
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ssh_key::{Algorithm, PublicKey, SshSig};

/// The SSHSIG namespace a decision is signed in (`ssh-keygen -Y sign -n`).
pub const NAMESPACE: &str = "approval";
/// How long a challenge may be answered.
pub const CHALLENGE_TTL_MS: u64 = 120_000;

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
    let mut seen = Vec::new();
    for key in keys {
        if key.id.trim().is_empty() {
            return Err("every key needs an id".into());
        }
        if !ids.insert(key.id.as_str()) {
            return Err(format!("key id {:?} is given twice", key.id));
        }
        let parsed = parse_key(key)?;
        if seen.contains(parsed.key_data()) {
            return Err(format!(
                "key {:?} is a key already listed under another id",
                key.id
            ));
        }
        seen.push(parsed.key_data().clone());
    }
    Ok(())
}

/// What an `approval::resolve` is bound to: the call it names, as the gate's
/// own copy has it, and the stored record it would act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeldBinding {
    /// Shown in the message, so the device that signs can show it: the
    /// function and namespace, the record's kind and, for a folder request,
    /// the folder.
    pub shown: Value,
    /// Everything else the resolve acts on (the copy's turn, namespaces,
    /// arguments digest and when it was held; the record's fields as it
    /// stores them). Bound through the nonce's MAC and never shown: a digest
    /// of short arguments could be guessed from it.
    pub bound: Value,
}

/// A challenge as the decider receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Issued {
    pub nonce: String,
    /// When it expires, in wall-clock ms, for showing; the gate checks its
    /// own clock.
    pub expires_at: u64,
    /// The SSHSIG namespace to sign in.
    pub namespace: String,
    /// The exact text to sign.
    pub message: String,
}

/// The request without the two fields a signed decision adds, and without
/// the caller id the engine adds to every payload it delivers (which the
/// request a decider signs never holds).
pub fn unsigned(request: &Value) -> Value {
    let mut out = request.clone();
    if let Some(fields) = out.as_object_mut() {
        fields.remove(SIGNATURE_FIELD);
        fields.remove(NONCE_FIELD);
        fields.remove(crate::receipts::ENGINE_CALLER_KEY);
    }
    out
}

/// The text a decider signs: canonical JSON (keys sorted), so the device
/// signs what the gate checks byte for byte whatever order the decider sends
/// the request's fields in. Built by the gate on both sides, when it issues
/// the challenge and when it checks the signature.
pub fn message(
    function_id: &str,
    request: &Value,
    held: Option<&HeldBinding>,
    nonce: &str,
) -> String {
    crate::receipts::canonical_json(&json!({
        "v": 2,
        "decision": function_id,
        "request": unsigned(request),
        "held": held.map(|h| &h.shown),
        "nonce": nonce,
    }))
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("no randomness for a challenge: {e}"))?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8; 32], data: &[u8]) -> [u8; 32] {
    let mut inner = Sha256::new();
    let mut outer = Sha256::new();
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for (i, k) in key.iter().enumerate() {
        ipad[i] ^= k;
        opad[i] ^= k;
    }
    inner.update(ipad);
    inner.update(data);
    outer.update(opad);
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// What a nonce's MAC covers: everything the challenge binds.
fn bound(
    function_id: &str,
    request_digest: &str,
    held: Option<&HeldBinding>,
    random: &str,
    expires_at: u64,
) -> Vec<u8> {
    json!([2, function_id, request_digest, held, random, expires_at])
        .to_string()
        .into_bytes()
}

const NO_SUCH: &str = "no such challenge: ask approval::challenge again";
const NOT_FOR_THIS: &str = "the challenge is not for this decision (its function, request, held call or stored record differs, or another gate process issued it): ask approval::challenge again";

/// Issues challenges and remembers the ones a signed decision spent, each by
/// its random part until it has expired. Times are milliseconds on the
/// process's own clock ([`Challenges::now`]): a nonce is good only in the
/// process that drew its secret, so the wall clock never enters.
#[derive(Debug, Default)]
pub struct Challenges {
    secret: OnceLock<[u8; 32]>,
    started: OnceLock<std::time::Instant>,
    spent: Mutex<HashMap<String, u64>>,
}

impl Challenges {
    fn secret(&self) -> Result<&[u8; 32], String> {
        if let Some(secret) = self.secret.get() {
            return Ok(secret);
        }
        let drawn = random::<32>()?;
        Ok(self.secret.get_or_init(|| drawn))
    }

    /// Now, in ms on the process's own clock.
    pub fn now(&self) -> u64 {
        let started = self.started.get_or_init(std::time::Instant::now);
        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Issue a challenge for `function_id` with `request` (its unsigned form
    /// is bound), bound to `held` for an `approval::resolve`. `now` is
    /// [`Challenges::now`].
    pub fn issue(
        &self,
        function_id: &str,
        request: &Value,
        held: Option<HeldBinding>,
        now: u64,
    ) -> Result<Issued, String> {
        let random = hex(&random::<16>()?);
        let expires_at = now + CHALLENGE_TTL_MS;
        let request_digest = crate::receipts::arguments_digest(&unsigned(request));
        let tag = hmac(
            self.secret()?,
            &bound(
                function_id,
                &request_digest,
                held.as_ref(),
                &random,
                expires_at,
            ),
        );
        let nonce = format!("{random}.{expires_at}.{}", hex(&tag));
        let text = message(function_id, request, held.as_ref(), &nonce);
        let wall = u64::try_from(crate::types::now_ms()).unwrap_or_default();
        Ok(Issued {
            nonce,
            expires_at: wall + CHALLENGE_TTL_MS,
            namespace: NAMESPACE.to_string(),
            message: text,
        })
    }

    /// Check that `nonce` is a challenge this process issued for this same
    /// decision, request and held call, unexpired and unspent, and that
    /// `signature` is one of `keys` over its message; then spend it. Nothing
    /// is recorded unless all of that holds. `now` is [`Challenges::now`].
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
        let mut parts = nonce.splitn(3, '.');
        let (Some(random), Some(expires), Some(tag)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(NO_SUCH.into());
        };
        let expires_at: u64 = expires
            .parse()
            .ok()
            .filter(|at: &u64| at.to_string() == expires)
            .ok_or(NO_SUCH)?;
        let Some(secret) = self.secret.get() else {
            return Err(NO_SUCH.into());
        };
        let request_digest = crate::receipts::arguments_digest(&unsigned(request));
        let want = hmac(
            secret,
            &bound(function_id, &request_digest, held, random, expires_at),
        );
        if !same(hex(&want).as_bytes(), tag.as_bytes()) {
            return Err(NOT_FOR_THIS.into());
        }
        if expires_at <= now {
            return Err("the challenge expired: ask approval::challenge again".into());
        }
        let text = message(function_id, request, held, nonce);
        let sig = SshSig::from_pem(signature.trim())
            .map_err(|e| format!("the signature is not an SSHSIG: {e}"))?;
        let mut signer = None;
        for key in keys {
            let Ok(public) = parse_key(key) else { continue };
            // The label inside an SSHSIG is the sender's to write; the
            // configured key says what kind of signature this must be.
            if sig.algorithm() != public.algorithm() {
                continue;
            }
            if public.verify(NAMESPACE, text.as_bytes(), &sig).is_ok() {
                sk_flags_hold(&sig, &public, key)?;
                signer = Some(key.id.clone());
                break;
            }
        }
        let signer = signer.ok_or("the signature is by no decider key")?;
        let mut spent = self.spent.lock().expect("spent challenges lock");
        spent.retain(|_, until| *until > now);
        if spent.insert(random.to_string(), expires_at).is_some() {
            return Err("the challenge was already used: ask approval::challenge again".into());
        }
        Ok(signer)
    }
}

/// For a FIDO2 signature: the person was present, and verified when the key
/// asks for it. A plain key carries no flags; its device decides.
fn sk_flags_hold(sig: &SshSig, public: &PublicKey, key: &DeciderKey) -> Result<(), String> {
    let algorithm = public.algorithm();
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
        sign_sk_as(seed, message, flags, Algorithm::SkEd25519)
    }

    /// The same, with the signature's algorithm label set to `label`.
    fn sign_sk_as(
        seed: [u8; 32],
        message: &str,
        flags: u8,
        label: Algorithm,
    ) -> (DeciderKey, String) {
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
            Signature::new(label, blob).unwrap(),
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
            shown: json!({ "function_id": "pay::send", "namespace": null, "kind": "function" }),
            bound: json!({ "copy": { "arguments_digest": "sha256:abc", "turn_id": "t_1" } }),
        }
    }

    #[test]
    fn the_message_shows_the_call_but_not_what_could_be_guessed() {
        let issued = Challenges::default()
            .issue("approval::resolve", &request(), Some(held()), 1_000)
            .unwrap();
        assert!(issued.message.contains("pay::send"), "{}", issued.message);
        assert!(!issued.message.contains("sha256:abc"), "{}", issued.message);
        assert!(!issued.nonce.contains("sha256:abc"), "{}", issued.nonce);
        // The request itself is in it, whatever order its fields came in.
        assert!(
            issued.message.contains(r#""decision":"allow""#),
            "{}",
            issued.message
        );
        let reordered: Value = serde_json::from_str(
            r#"{"decision":"allow","function_call_id":"c_1","session_id":"s_1"}"#,
        )
        .unwrap();
        assert_eq!(
            message(
                "approval::resolve",
                &reordered,
                Some(&held()),
                &issued.nonce
            ),
            issued.message
        );
    }

    #[test]
    fn a_nonce_is_spent_by_its_random_part() {
        let challenges = Challenges::default();
        let issued = challenges
            .issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        let signature = sign(SEED, &issued.message);
        let keys = [key("k", SEED)];
        let verify = |nonce: &str| {
            challenges.verify(
                "approval::resolve",
                &request(),
                None,
                nonce,
                &signature,
                &keys,
                2_000,
            )
        };
        // Another spelling of the same expiry is no nonce of the gate's.
        let mut parts: Vec<String> = issued.nonce.split('.').map(str::to_string).collect();
        parts[1] = format!("0{}", parts[1]);
        assert!(
            verify(&parts.join("."))
                .unwrap_err()
                .contains("no such challenge")
        );
        parts[1] = format!("+{}", &parts[1][1..]);
        assert!(
            verify(&parts.join("."))
                .unwrap_err()
                .contains("no such challenge")
        );
        assert_eq!(verify(&issued.nonce).unwrap(), "k");
        assert!(verify(&issued.nonce).unwrap_err().contains("already used"));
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
        let again = DeciderKey {
            id: "b".into(),
            user_verification: false,
            ..key("a", SEED)
        };
        assert!(
            check_keys(&[key("a", SEED), again])
                .unwrap_err()
                .contains("already listed")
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
        // Spent: the same signature again is refused.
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
                .contains("already used")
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
                .contains("not for this decision")
        );
        let mut deny = request();
        deny["decision"] = json!("deny");
        assert!(
            attempt("approval::resolve", deny, Some(held()), 2_000, SEED)
                .contains("not for this decision")
        );
        let other_call = HeldBinding {
            shown: held().shown,
            bound: json!({ "copy": { "arguments_digest": "sha256:other", "turn_id": "t_1" } }),
        };
        assert!(
            attempt(
                "approval::resolve",
                request(),
                Some(other_call),
                2_000,
                SEED
            )
            .contains("not for this decision")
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
    fn a_signature_labelled_as_another_kind_is_refused() {
        // A token signature made without the person verified, relabelled
        // so that it would not be read as a FIDO2 signature.
        let challenges = Challenges::default();
        let issued = challenges
            .issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        let (key, signature) = sign_sk_as(
            SEED,
            &issued.message,
            FLAG_USER_PRESENT,
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha256),
            },
        );
        assert!(
            challenges
                .verify(
                    "approval::resolve",
                    &request(),
                    None,
                    &issued.nonce,
                    &signature,
                    &[key],
                    2_000
                )
                .unwrap_err()
                .contains("no decider key")
        );
    }

    #[test]
    fn only_a_signed_decision_spends_a_challenge() {
        let challenges = Challenges::default();
        let keys = [key("k", SEED)];
        let first = challenges
            .issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        // However many are asked for, the gate keeps none of them.
        for _ in 0..2_000 {
            challenges
                .issue("approval::resolve", &request(), None, 1_000)
                .unwrap();
        }
        // A caller who saw the nonce but holds no key spends nothing.
        let forged = sign(OTHER_SEED, &first.message);
        let verify = |signature: &str| {
            challenges.verify(
                "approval::resolve",
                &request(),
                None,
                &first.nonce,
                signature,
                &keys,
                2_000,
            )
        };
        assert!(verify(&forged).unwrap_err().contains("no decider key"));
        assert!(verify("x").unwrap_err().contains("not an SSHSIG"));
        assert_eq!(challenges.spent.lock().unwrap().len(), 0);
        assert_eq!(verify(&sign(SEED, &first.message)).unwrap(), "k");
        assert_eq!(challenges.spent.lock().unwrap().len(), 1);
        // A spent challenge is forgotten once it has expired, when nothing
        // can answer it any more.
        let later = challenges
            .issue(
                "approval::resolve",
                &request(),
                None,
                1_000 + CHALLENGE_TTL_MS,
            )
            .unwrap();
        challenges
            .verify(
                "approval::resolve",
                &request(),
                None,
                &later.nonce,
                &sign(SEED, &later.message),
                &keys,
                2_000 + CHALLENGE_TTL_MS,
            )
            .unwrap();
        assert_eq!(challenges.spent.lock().unwrap().len(), 1);
        let late = challenges.verify(
            "approval::resolve",
            &request(),
            None,
            &first.nonce,
            &sign(SEED, &first.message),
            &keys,
            2_000 + CHALLENGE_TTL_MS,
        );
        assert!(late.unwrap_err().contains("expired"));
    }

    #[test]
    fn a_nonce_from_another_gate_or_made_up_is_no_challenge() {
        let ours = Challenges::default();
        let theirs = Challenges::default();
        ours.issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        let issued = theirs
            .issue("approval::resolve", &request(), None, 1_000)
            .unwrap();
        let signature = sign(SEED, &issued.message);
        let keys = [key("k", SEED)];
        let verify = |nonce: &str| {
            ours.verify(
                "approval::resolve",
                &request(),
                None,
                nonce,
                &signature,
                &keys,
                2_000,
            )
            .unwrap_err()
        };
        assert!(verify(&issued.nonce).contains("not for this decision"));
        assert!(verify("made-up").contains("no such challenge"));
        // A later expiry written into the nonce breaks its MAC.
        let mut parts: Vec<&str> = issued.nonce.split('.').collect();
        let stretched = (issued.expires_at + 600_000).to_string();
        parts[1] = &stretched;
        assert!(
            theirs
                .verify(
                    "approval::resolve",
                    &request(),
                    None,
                    &parts.join("."),
                    &signature,
                    &keys,
                    2_000
                )
                .unwrap_err()
                .contains("not for this decision")
        );
    }

    #[test]
    fn the_request_is_signed_without_its_signature() {
        let mut signed = request();
        signed["signature"] = json!("x");
        signed["nonce"] = json!("y");
        signed[crate::receipts::ENGINE_CALLER_KEY] = json!("1047-the-engine-s");
        assert_eq!(unsigned(&signed), request());
    }
}
