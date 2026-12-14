//! Signed receipts: the gate's Ed25519 signature over a consume's approved
//! answer, so a function can tell the gate's answer from one a worker that
//! took the id `approval::receipt::consume` made up.
//!
//! The key is read once at start from `--receipt-key <path>`, an Ed25519
//! private key in PKCS#8 PEM (as `openssl genpkey -algorithm ed25519` writes
//! it). A flag whose file does not load stops the gate; without the flag
//! there is no key and no answer is signed. Nothing here logs the key or any
//! part of it: [`ReceiptKey`]'s `Debug` shows the public half only.
//!
//! What is signed (see the README's "Signed receipts"): the UTF-8 bytes of
//! [`crate::receipts::canonical_json`] of [`payload`], for an approved answer
//! to a consume that sent a `nonce`. The signature travels as standard base64
//! with padding.

use base64::Engine;
use ed25519_dalek::pkcs8::spki::der::pem::LineEnding;
use ed25519_dalek::pkcs8::{DecodePrivateKey, EncodePublicKey};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};

/// The shortest and longest nonce a consume may send.
pub const NONCE_MIN: usize = 16;
pub const NONCE_MAX: usize = 128;

/// The gate's receipt key, and its public half as SPKI PEM.
pub struct ReceiptKey {
    signing: SigningKey,
    public_pem: String,
}

impl std::fmt::Debug for ReceiptKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiptKey")
            .field("public_pem", &self.public_pem)
            .finish_non_exhaustive()
    }
}

impl ReceiptKey {
    /// Read the key from `path`. The error names the path and the kind of
    /// failure, never the file's content.
    pub fn from_file(path: &str) -> Result<Self, String> {
        let pem = zeroize::Zeroizing::new(
            std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?,
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(path)
                && meta.permissions().mode() & 0o077 != 0
            {
                tracing::warn!(
                    path,
                    "the receipt key file can be read by others than its owner; make it 0600"
                );
            }
        }
        Self::from_pem(&pem).map_err(|e| format!("{path}: {e}"))
    }

    /// Parse an Ed25519 private key in PKCS#8 PEM.
    pub fn from_pem(pem: &str) -> Result<Self, String> {
        let signing = SigningKey::from_pkcs8_pem(pem)
            .map_err(|e| format!("not an Ed25519 private key in PKCS#8 PEM ({e})"))?;
        Ok(Self::from_signing(signing))
    }

    fn from_signing(signing: SigningKey) -> Self {
        let public_pem = signing
            .verifying_key()
            .to_public_key_pem(LineEnding::LF)
            .expect("an Ed25519 public key encodes as SPKI PEM");
        Self {
            signing,
            public_pem,
        }
    }

    /// The key whose secret is `seed`. For tests and fixtures.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self::from_signing(SigningKey::from_bytes(seed))
    }

    /// The public half, as SPKI PEM (`-----BEGIN PUBLIC KEY-----` …).
    pub fn public_pem(&self) -> &str {
        &self.public_pem
    }

    /// Standard base64 (with padding) of the Ed25519 signature over the
    /// UTF-8 bytes of the canonical JSON of `payload`.
    pub fn sign(&self, payload: &Value) -> String {
        let text = crate::receipts::canonical_json(payload);
        let signature = self.signing.sign(text.as_bytes());
        base64::engine::general_purpose::STANDARD.encode(signature.to_bytes())
    }
}

/// Whether `nonce` is 16 to 128 characters of `[A-Za-z0-9_-]`.
pub fn valid_nonce(nonce: &str) -> bool {
    (NONCE_MIN..=NONCE_MAX).contains(&nonce.len())
        && nonce
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// What a signed answer signs: version 1, the consume's nonce, its session,
/// function, namespace (`null` when it named none) and the digest of its
/// arguments, `approved: true` and when it was consumed (ms epoch).
pub fn payload(
    nonce: &str,
    session_id: &str,
    function_id: &str,
    namespace: Option<&str>,
    arguments: &Value,
    consumed_at: i64,
) -> Value {
    json!({
        "v": 1,
        "nonce": nonce,
        "session_id": session_id,
        "function_id": function_id,
        "namespace": namespace,
        "arguments_digest": crate::receipts::arguments_digest(arguments),
        "approved": true,
        "consumed_at": consumed_at,
    })
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::pkcs8::{DecodePublicKey, EncodePrivateKey};
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    use super::*;

    /// The seed of the fixture key: bytes 0 to 31.
    const FIXTURE_SEED: [u8; 32] = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29, 30, 31,
    ];

    /// The fixture payload's canonical text. A client checks its own
    /// canonical form and verifier against this text and [`FIXTURE_SIGNATURE`].
    const FIXTURE_TEXT: &str = r#"{"approved":true,"arguments_digest":"sha256:7c56e729164a8d612635682801cc7c48cbc87bb7684483b483d4d329c68de502","consumed_at":1765400000000,"function_id":"pay::send","namespace":null,"nonce":"n0nce_fixture-0123456789","session_id":"s_1","v":1}"#;

    /// The fixture key's signature over [`FIXTURE_TEXT`].
    const FIXTURE_SIGNATURE: &str =
        "4rW8DG0FZT/jpxJf21DoG91KAzPRliHcVe6AKie8sO4VL8D6e2iJsHNiD/pVmU8hYUUdWbeYqaZZiuc4Vrc2CA==";

    fn fixture_payload() -> Value {
        payload(
            "n0nce_fixture-0123456789",
            "s_1",
            "pay::send",
            None,
            &json!({ "to": "a", "amount": 10 }),
            1_765_400_000_000,
        )
    }

    /// The fixture key's public half, the body of its SPKI PEM.
    const FIXTURE_PUBLIC: &str = "MCowBQYDK2VwAyEAA6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=";

    /// The body of the fixture key's PKCS#8 PEM as OpenSSL 3 writes it
    /// (`openssl pkey` of the same seed, a version 1 structure).
    const FIXTURE_PKCS8_BODY: &str =
        "MC4CAQAwBQYDK2VwBCIEIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";

    /// The fixture key as PKCS#8 PEM, as `openssl genpkey -algorithm
    /// ed25519` writes a key.
    fn fixture_pem() -> String {
        let label = "PRIVATE KEY";
        format!("-----BEGIN {label}-----\n{FIXTURE_PKCS8_BODY}\n-----END {label}-----\n")
    }

    #[test]
    fn the_fixture_signature_a_client_checks() {
        let key = ReceiptKey::from_pem(&fixture_pem()).unwrap();
        // The same seed in the version 2 structure (with the public key)
        // loads as the same key.
        let v2 = SigningKey::from_bytes(&FIXTURE_SEED)
            .to_pkcs8_pem(LineEnding::LF)
            .unwrap();
        assert_eq!(
            ReceiptKey::from_pem(&v2).unwrap().public_pem(),
            key.public_pem()
        );
        assert_eq!(key.public_pem().lines().nth(1), Some(FIXTURE_PUBLIC));
        assert_eq!(
            crate::receipts::canonical_json(&fixture_payload()),
            FIXTURE_TEXT
        );
        let signature = key.sign(&fixture_payload());
        assert_eq!(signature, FIXTURE_SIGNATURE);

        // Verifies against the public half the report shows, over exactly
        // the canonical text.
        let public = VerifyingKey::from_public_key_pem(key.public_pem()).unwrap();
        let bytes: [u8; 64] = base64::engine::general_purpose::STANDARD
            .decode(&signature)
            .unwrap()
            .try_into()
            .unwrap();
        let signature = Signature::from_bytes(&bytes);
        assert!(public.verify(FIXTURE_TEXT.as_bytes(), &signature).is_ok());
        assert!(
            public
                .verify(
                    FIXTURE_TEXT
                        .replace("1765400000000", "1765400000001")
                        .as_bytes(),
                    &signature
                )
                .is_err()
        );
    }

    #[test]
    fn the_public_half_is_spki_pem_and_debug_shows_no_secret() {
        let key = ReceiptKey::from_seed(&FIXTURE_SEED);
        assert!(
            key.public_pem().starts_with("-----BEGIN PUBLIC KEY-----\n"),
            "{}",
            key.public_pem()
        );
        assert!(key.public_pem().ends_with("-----END PUBLIC KEY-----\n"));
        let shown = format!("{key:?}");
        let private = fixture_pem();
        let secret_body: String = private
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .collect();
        assert!(!shown.contains(&secret_body), "{shown}");
        assert!(!shown.contains("PRIVATE"), "{shown}");
    }

    #[test]
    fn a_key_file_that_does_not_parse_is_refused() {
        for bad in [
            "",
            "not a key",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
            // A public key is no private key.
            ReceiptKey::from_seed(&FIXTURE_SEED).public_pem(),
        ] {
            let err = ReceiptKey::from_pem(bad).unwrap_err();
            assert!(err.contains("PKCS#8 PEM"), "{bad:?}: {err}");
        }
        let missing = ReceiptKey::from_file("/nonexistent/receipt-key.pem").unwrap_err();
        assert!(
            missing.starts_with("read /nonexistent/receipt-key.pem"),
            "{missing}"
        );

        let dir = std::env::temp_dir().join(format!("receipt-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("key.pem");
        std::fs::write(&path, "garbage").unwrap();
        let err = ReceiptKey::from_file(path.to_str().unwrap()).unwrap_err();
        assert!(
            !err.contains("garbage"),
            "the error names no content: {err}"
        );
        std::fs::write(&path, fixture_pem()).unwrap();
        assert!(ReceiptKey::from_file(path.to_str().unwrap()).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_nonce_is_16_to_128_url_safe_characters() {
        assert!(valid_nonce(&"a".repeat(16)));
        assert!(valid_nonce(&"Z9_-".repeat(32)));
        for bad in [
            "a".repeat(15),
            "a".repeat(129),
            format!("{}=", "a".repeat(16)),
            format!("{} ", "a".repeat(16)),
            format!("{}é", "a".repeat(15)),
            format!("{}+/", "a".repeat(16)),
            String::new(),
        ] {
            assert!(!valid_nonce(&bad), "{bad:?}");
        }
    }
}
