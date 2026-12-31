//! The key that the answer to "did a person allow this?" is signed with: its
//! public half, which a deployment gives this worker as a file. Written after
//! `person-approval`'s `receipt-key.ts`. Nothing of it is ever logged.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::OnceLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Names the key's file.
pub const KEY_ENV: &str = "APPROVAL_RECEIPT_KEY_FILE";
/// Read without it, in the folder that the worker runs in.
const KEY_FILE: &str = "approval-receipt.pub";
const BEGINS: &str = "-----BEGIN PUBLIC KEY-----";
const ENDS: &str = "-----END PUBLIC KEY-----";
/// What stands before the 32 bytes of every Ed25519 key in that form.
const ED25519_SPKI: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

/// What there is to check an answer with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReceiptKey {
    /// Nobody named a file, and there is none.
    None,
    /// There is a file, or somebody named one, and it gives no key.
    Unusable,
    Key([u8; 32]),
}

/// Read once: a deployment that changes the key starts its workers again.
pub(crate) fn receipt_key() -> &'static ReceiptKey {
    static READ: OnceLock<ReceiptKey> = OnceLock::new();
    READ.get_or_init(|| load(std::env::var_os(KEY_ENV).as_deref(), Path::new(".")))
}

/// A file that somebody named and that is not there is a mistake, never the
/// same as no key.
fn load(named: Option<&OsStr>, folder: &Path) -> ReceiptKey {
    let file = named.map_or_else(|| folder.join(KEY_FILE), |file| folder.join(file));
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text).map_or(ReceiptKey::Unusable, ReceiptKey::Key),
        Err(error) if named.is_none() && error.kind() == std::io::ErrorKind::NotFound => {
            ReceiptKey::None
        }
        Err(_) => ReceiptKey::Unusable,
    }
}

pub(crate) fn parse(text: &str) -> Option<[u8; 32]> {
    let inside = text.trim().strip_prefix(BEGINS)?.strip_suffix(ENDS)?;
    let inside: String = inside.split_whitespace().collect();
    let bytes = STANDARD.decode(inside).ok()?;
    bytes.strip_prefix(&ED25519_SPKI)?.try_into().ok()
}

/// The file of a key.
#[cfg(feature = "testing")]
pub(crate) fn pem(key: &[u8]) -> String {
    let bytes = STANDARD.encode([&ED25519_SPKI[..], key].concat());
    format!("{BEGINS}\n{bytes}\n{ENDS}\n")
}

impl ReceiptKey {
    /// What a function says of it in its metadata, so that a list of the
    /// engine's functions shows a worker without the key, or with an old one.
    pub(crate) fn say(&self, metadata: &mut Value) {
        metadata["receipt_key"] = json!(match self {
            Self::None => "none",
            Self::Unusable => "unusable",
            Self::Key(_) => "signed",
        });
        if let Self::Key(key) = self {
            metadata["receipt_key_id"] = json!(key_id(key));
        }
    }
}

/// Which key it is.
fn key_id(key: &[u8; 32]) -> String {
    let mut hash = Sha256::new();
    hash.update(ED25519_SPKI);
    hash.update(key);
    hex::encode(&hash.finalize()[..8])
}

/// Whether `signature`, in base64, is that key's over `text`. The decoder takes
/// base64 written in its one way alone.
pub(crate) fn has_signed(key: &[u8; 32], text: &str, signature: &str) -> bool {
    let Ok(bytes) = STANDARD.decode(signature) else {
        return false;
    };
    UnparsedPublicKey::new(&ED25519, key)
        .verify(text.as_bytes(), &bytes)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn examples() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/receipts.json")).unwrap()
    }

    fn the_key(examples: &Value) -> [u8; 32] {
        parse(examples["public_key"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn a_signature_of_the_other_program_is_taken_and_no_other() {
        let examples = examples();
        let key = the_key(&examples);
        assert_eq!(key_id(&key), examples["key_id"]);
        let all = examples["signed"].as_array().unwrap();
        assert!(all.len() >= 3, "{}", all.len());
        for one in all {
            let text = one["text"].as_str().unwrap();
            let signature = one["signature"].as_str().unwrap();
            assert!(has_signed(&key, text, signature));
            assert!(!has_signed(&key, &text.replace("true", "false"), signature));
            let cut = &signature[..signature.len() - 4];
            // The same bytes, with bits set that belong to none of them.
            let (start, end) = signature.split_at(signature.len() - 3);
            let last = (end.as_bytes()[0] + 1) as char;
            let loose = format!("{start}{last}==");
            for wrong in [
                "",
                "x",
                cut,
                &format!("{signature}\n"),
                &signature.replace('=', ""),
                &loose,
            ] {
                assert!(!has_signed(&key, text, wrong), "{wrong:?}");
            }
            let mut stranger = key;
            stranger[0] ^= 1;
            assert!(!has_signed(&stranger, text, signature));
        }
    }

    #[test]
    fn a_file_that_gives_no_key_is_not_the_same_as_none() {
        let folder = tempfile::tempdir().unwrap();
        let at = |named: Option<&str>| load(named.map(OsStr::new), folder.path());
        assert_eq!(at(None), ReceiptKey::None);
        assert_eq!(at(Some("not-there.pub")), ReceiptKey::Unusable);
        assert_eq!(at(Some("")), ReceiptKey::Unusable);
        let examples = examples();
        let pem = examples["public_key"].as_str().unwrap();
        let write = |text: &str| std::fs::write(folder.path().join(KEY_FILE), text).unwrap();
        write(pem);
        let key = ReceiptKey::Key(the_key(&examples));
        assert_eq!(at(None), key);
        assert_eq!(at(Some(KEY_FILE)), key);
        write(&pem.replace('\n', "\r\n"));
        assert_eq!(at(None), key);
        for wrong in [
            "",
            "not a key",
            &pem.replace("PUBLIC", "PRIVATE"),
            &pem.replace("MCow", "MCox"),
            examples["other_kind_of_key"].as_str().unwrap(),
        ] {
            write(wrong);
            assert_eq!(at(None), ReceiptKey::Unusable, "{wrong}");
        }
    }

    #[test]
    fn a_function_says_which_key_it_checks_with() {
        let said = |key: ReceiptKey| {
            let mut metadata = json!({});
            key.say(&mut metadata);
            metadata
        };
        assert_eq!(said(ReceiptKey::None), json!({ "receipt_key": "none" }));
        let unusable = said(ReceiptKey::Unusable);
        assert_eq!(unusable, json!({ "receipt_key": "unusable" }));
        let examples = examples();
        assert_eq!(
            said(ReceiptKey::Key(the_key(&examples))),
            json!({ "receipt_key": "signed", "receipt_key_id": examples["key_id"] })
        );
    }
}
