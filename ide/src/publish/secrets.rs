//! Which files look like they hold a secret: by their name, or by the plain
//! sign of a private key at their start.

/// Whether a file that starts like this is a key.
pub(super) fn holds_a_secret(start: &[u8]) -> bool {
    starts_a_private_key(start) || is_service_account(start)
}

fn starts_a_private_key(start: &[u8]) -> bool {
    let start = String::from_utf8_lossy(start);
    let first = start.trim_start().lines().next().unwrap_or_default();
    (first.starts_with("-----BEGIN ") && first.contains("PRIVATE KEY"))
        || first.starts_with("PuTTY-User-Key-File")
}

/// The file a cloud's service account signs in with.
fn is_service_account(start: &[u8]) -> bool {
    let start = String::from_utf8_lossy(start);
    start.trim_start().starts_with('{')
        && start.contains("\"private_key\"")
        && start.contains("PRIVATE KEY-----")
}

/// By its name alone. A template that shows which settings there are is none.
pub(super) fn named_like_a_secret(path: &str) -> bool {
    let path = path.to_lowercase();
    if [".docker/config.json", ".kube/config"]
        .iter()
        .any(|end| path.ends_with(end))
    {
        return true;
    }
    let name = path.rsplit('/').next().unwrap_or(&path);
    let last = name.rsplit('.').next().unwrap_or_default();
    if ["example", "sample", "template", "tmpl", "dist", "pub"].contains(&last) {
        return false;
    }
    let is_a_service_account = last == "json"
        && ["service-account", "service_account", "serviceaccount"]
            .iter()
            .any(|kind| name.contains(kind));
    is_a_service_account
        || name.ends_with(".tfvars")
        || name.ends_with(".tfvars.json")
        || name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || [
            "id_rsa",
            "id_dsa",
            "id_ecdsa",
            "id_ed25519",
            ".envrc",
            ".npmrc",
            ".dockercfg",
            "kubeconfig",
            ".netrc",
            "_netrc",
            ".pgpass",
            ".pypirc",
            ".htpasswd",
            ".git-credentials",
            "credentials",
            "credentials.json",
            "credentials.yml",
            "credentials.yaml",
        ]
        .contains(&name)
        || (name.contains('.')
            && [
                "pem", "key", "p12", "pfx", "p8", "ppk", "jks", "keystore", "kdbx",
            ]
            .contains(&last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_known_by_its_name() {
        for name in [
            ".env",
            "app/.env.production",
            "prod.env",
            "keys/id_ed25519",
            "tls/server.KEY",
            "store.p12",
            ".git-credentials",
            "credentials.json",
            ".npmrc",
            "infra/.envrc",
            ".dockercfg",
            "home/.docker/config.json",
            ".kube/config",
            "kubeconfig",
            "prod.tfvars",
            "prod.auto.tfvars.json",
            "my-service-account.json",
        ] {
            assert!(named_like_a_secret(name), "{name}");
        }
        for name in [
            ".env.example",
            ".env.production.sample",
            "id_ed25519.pub",
            "src/environment.rs",
            "docs/credentials.md",
            "key",
            "src/key.rs",
            "config.json",
            "prod.tfvars.example",
            "docs/service-account.md",
        ] {
            assert!(!named_like_a_secret(name), "{name}");
        }
    }

    #[test]
    fn a_private_key_is_known_by_its_first_line() {
        let key = |kind: &str| format!("\n-----BEGIN {kind}-----\nabc\n");
        for kind in ["PRIVATE KEY", "RSA PRIVATE KEY", "OPENSSH PRIVATE KEY"] {
            assert!(starts_a_private_key(key(kind).as_bytes()), "{kind}");
        }
        assert!(!starts_a_private_key(key("CERTIFICATE").as_bytes()));
        let told = format!("How a key looks:{}", key("PRIVATE KEY"));
        assert!(!starts_a_private_key(told.as_bytes()));
        assert!(!starts_a_private_key(b"\xff\xfe\0"));
        let line = key("PRIVATE KEY").replace('\n', "\\n");
        let account = format!("{{\n  \"type\": \"x\",\n  \"private_key\": \"{line}\"\n}}");
        assert!(is_service_account(account.as_bytes()));
        assert!(!is_service_account(
            br#"{ "private_key": "from the vault" }"#
        ));
    }
}
