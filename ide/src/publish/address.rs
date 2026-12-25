//! A remote's address: what of it may be shown, and which repository it names.
//!
//! An address can carry a user name, a password or a token, and git repeats it
//! in its errors. Nothing leaves this module's callers without going through
//! [`Address::shown`] or [`Address::clean`].

use once_cell::sync::Lazy;
use regex::Regex;

/// The sign-in of any address in a text.
static SIGN_IN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"([A-Za-z][A-Za-z0-9+.-]*://)[^/\s]*@").expect("static regex"));
/// Colours and cursor moves.
static ESCAPES: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").expect("static regex"));

/// `text` as it may be shown: no sign-in in any address, no terminal codes.
pub(super) fn clean(text: &str) -> String {
    let text = ESCAPES.replace_all(text, "");
    let text = SIGN_IN.replace_all(&text, "$1");
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// It has no `Debug`, which would print the sign-in.
#[derive(Clone)]
pub(super) struct Address {
    /// As git has it. Never shown, logged or sent.
    raw: String,
    pub shown: String,
    pub host: Option<String>,
    /// The repository's path on the host, such as `owner/name`.
    pub scope: Option<String>,
    sign_in: Option<String>,
    /// What of the sign-in is worth hiding wherever it stands.
    secret: Option<String>,
}

impl Address {
    pub fn read(raw: &str) -> Self {
        if let Some((scheme, rest)) = raw.split_once("://") {
            return Self::of_url(raw, scheme, rest);
        }
        let (sign_in, rest) = without_user(raw);
        match host_and_path(rest) {
            Some((host, path)) => Self {
                raw: raw.to_string(),
                shown: format!("{host}:{path}"),
                scope: scope_in(path),
                host: Some(known_host(host)),
                secret: sign_in.as_deref().and_then(password_in),
                sign_in,
            },
            None => Self {
                raw: raw.to_string(),
                shown: clean(rest),
                host: None,
                scope: None,
                secret: sign_in.as_deref().and_then(password_in),
                sign_in,
            },
        }
    }

    fn of_url(raw: &str, scheme: &str, rest: &str) -> Self {
        // First the sign-in: a password can hold a `?` or a `#` too.
        let (sign_in, rest) = without_sign_in(rest);
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let usual = match scheme.to_ascii_lowercase().as_str() {
            "http" => Some(":80"),
            "https" => Some(":443"),
            "ssh" => Some(":22"),
            "git" => Some(":9418"),
            _ => None,
        };
        let host = usual
            .and_then(|port| host.strip_suffix(port))
            .unwrap_or(host);
        // The port of ssh is not the one of the host's pages.
        let web = match host.split_once(':') {
            Some((name, _)) if scheme.eq_ignore_ascii_case("ssh") && !name.is_empty() => name,
            _ => host,
        };
        let secret = sign_in.as_deref().and_then(|sign_in| {
            // A token can stand in the place of the user name.
            password_in(sign_in).or_else(|| {
                let user = sign_in.split(':').next().unwrap_or_default();
                (scheme.to_ascii_lowercase().starts_with("http") && !user.is_empty())
                    .then(|| user.to_string())
            })
        });
        Self {
            raw: raw.to_string(),
            shown: format!("{scheme}://{host}/{path}"),
            scope: scope_in(path),
            host: (!web.is_empty()).then(|| known_host(web)),
            sign_in,
            secret,
        }
    }

    /// `text`, such as an error of git, as it may be shown.
    pub fn clean(&self, text: &str) -> String {
        let mut text = text.replace(&self.raw, &self.shown);
        if let Some(sign_in) = &self.sign_in {
            text = text.replace(&format!("{sign_in}@"), "");
        }
        if let Some(secret) = &self.secret {
            text = text.replace(secret, "***");
        }
        clean(&text)
    }

    /// As git needs it, with its sign-in. Only for git's environment, where
    /// nobody else reads it.
    pub fn for_git(&self) -> &str {
        &self.raw
    }

    /// The repository, whatever the protocol: `github.com/acme/shop`.
    pub fn place(&self) -> Option<String> {
        Some(format!("{}/{}", self.host.as_ref()?, self.scope.as_ref()?))
    }

    /// Whether both name a repository on the same host.
    pub fn is_beside(&self, other: &Self) -> bool {
        self.host.is_some()
            && self.host == other.host
            && self.scope.is_some()
            && other.scope.is_some()
    }

    /// Whether both lead to the same repository, over whichever protocol.
    pub fn is_same_place(&self, other: &Self) -> bool {
        let is_named = |place: String| other.is_at(&place);
        self.shown == other.shown || self.place().is_some_and(is_named)
    }

    /// Whether it leads to this [`Address::place`]. The hosts don't tell capital
    /// letters apart.
    pub fn is_at(&self, place: &str) -> bool {
        self.place()
            .is_some_and(|here| here.eq_ignore_ascii_case(place))
    }
}

/// `rest` of a URL without what stands before its host. A `/` in a password
/// that nobody encoded would end the host too early, so a "port" that is no
/// number is the start of a password.
fn without_sign_in(rest: &str) -> (Option<String>, &str) {
    let authority = rest.split('/').next().unwrap_or_default();
    let odd_port = !authority.contains('[')
        && authority
            .rsplit_once(':')
            .is_some_and(|(_, port)| port.parse::<u16>().is_err());
    let end = match authority.rfind('@') {
        Some(at) => Some(at),
        None if odd_port => rest.rfind('@'),
        None => None,
    };
    match end {
        Some(at) => (Some(rest[..at].to_string()), &rest[at + 1..]),
        None => (None, rest),
    }
}

/// An address that is no URL, without what stands before an `@` in its first
/// part.
fn without_user(raw: &str) -> (Option<String>, &str) {
    let end = raw.find('/').unwrap_or(raw.len());
    match raw[..end].rfind('@') {
        Some(at) => (Some(raw[..at].to_string()), &raw[at + 1..]),
        None => (None, raw),
    }
}

/// `host:path`, as ssh takes it. A `/` before the `:` makes it a folder, and
/// one letter before it a drive.
fn host_and_path(text: &str) -> Option<(&str, &str)> {
    let end = match text.find("]:") {
        Some(bracket) => bracket + 1,
        None => text.find(':')?,
    };
    let (host, path) = (&text[..end], &text[end + 1..]);
    (host.len() > 1 && !host.contains('/') && !path.starts_with(':')).then_some((host, path))
}

/// The password of `user:password`. `x-oauth-basic` says that the user is a
/// token.
fn password_in(sign_in: &str) -> Option<String> {
    let (_, password) = sign_in.split_once(':')?;
    (!password.is_empty() && password != "x-oauth-basic").then(|| password.to_string())
}

/// The hosts that take ssh over the port of https under another name.
fn known_host(host: &str) -> String {
    let host = host.to_ascii_lowercase();
    match host.as_str() {
        "ssh.github.com" => "github.com".to_string(),
        "altssh.gitlab.com" => "gitlab.com".to_string(),
        _ => host,
    }
}

fn scope_in(path: &str) -> Option<String> {
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (path.contains('/') && path.split('/').all(|part| !part.is_empty())).then(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(raw: &str) -> (String, Option<String>, Option<String>) {
        let address = Address::read(raw);
        (address.shown, address.host, address.scope)
    }

    #[test]
    fn an_address_is_shown_without_its_sign_in() {
        for (raw, shown, host, scope) in [
            (
                "https://github.com/acme/shop.git",
                "https://github.com/acme/shop.git",
                "github.com",
                "acme/shop",
            ),
            (
                "https://mona:s3cret@GitHub.com:443/acme/shop",
                "https://GitHub.com/acme/shop",
                "github.com",
                "acme/shop",
            ),
            (
                "https://s3cret@gitlab.example.com:8443/a/b/c.git?private_token=s3cret#s3cret",
                "https://gitlab.example.com:8443/a/b/c.git",
                "gitlab.example.com:8443",
                "a/b/c",
            ),
            // Not encoded, as people paste them.
            (
                "https://mona:s3/cr@et@example.com/acme/shop",
                "https://example.com/acme/shop",
                "example.com",
                "acme/shop",
            ),
            (
                "https://mona:s?3#cret@example.com/acme/shop",
                "https://example.com/acme/shop",
                "example.com",
                "acme/shop",
            ),
            (
                "mona:s3cret@example.com:acme/shop.git",
                "example.com:acme/shop.git",
                "example.com",
                "acme/shop",
            ),
            (
                "git@github.com:acme/shop.git",
                "github.com:acme/shop.git",
                "github.com",
                "acme/shop",
            ),
            (
                "ssh://git@ssh.github.com:443/acme/shop.git",
                "ssh://ssh.github.com:443/acme/shop.git",
                "github.com",
                "acme/shop",
            ),
        ] {
            assert_eq!(
                read(raw),
                (
                    shown.to_string(),
                    Some(host.to_string()),
                    Some(scope.to_string())
                ),
                "{raw}"
            );
        }
    }

    #[test]
    fn a_folder_has_no_host() {
        for raw in ["/srv/git/shop.git", "../shop.git", "./a:b/c", "C:/git/shop"] {
            assert_eq!(read(raw), (raw.to_string(), None, None));
        }
        assert_eq!(
            read("file:///srv/git/shop.git"),
            (
                "file:///srv/git/shop.git".into(),
                None,
                Some("srv/git/shop".into())
            )
        );
    }

    #[test]
    fn an_error_is_shown_without_the_sign_in() {
        let address = Address::read("https://mona:s3cret@example.com/acme/shop.git");
        for said in [
            "fatal: unable to access 'https://mona:s3cret@example.com/acme/shop.git/': no",
            "fatal: Authentication failed for 'https://mona:s3cret@example.com/x/'",
            "remote: the password s3cret is wrong",
            "fatal: could not read Password for 'https://mona@example.com'",
            "see https://other:s3cret@example.org/x",
        ] {
            let shown = address.clean(said);
            assert!(!shown.contains("s3cret"), "{shown}");
            assert!(!shown.contains("mona"), "{shown}");
        }
        let token = Address::read("https://t0ken@example.com/acme/shop.git");
        assert_eq!(
            token.clean("remote: t0ken has ended"),
            "remote: *** has ended"
        );
        assert_eq!(clean("\u{1b}[31mred\u{1b}[0m\r\nnext\u{7}"), "red\nnext");
    }

    #[test]
    fn a_place_is_the_same_over_another_protocol() {
        let fork = Address::read("git@github.com:mona/shop.git");
        for same in [
            "https://github.com/mona/shop",
            "https://token@github.com/Mona/Shop.git",
            "ssh://git@ssh.github.com:443/mona/shop.git",
        ] {
            assert!(fork.is_same_place(&Address::read(same)), "{same}");
        }
        let original = Address::read("https://github.com/acme/shop");
        assert!(fork.is_beside(&original) && !fork.is_same_place(&original));
        for other in ["https://gitlab.com/mona/shop", "/srv/mona/shop.git"] {
            let other = Address::read(other);
            assert!(!fork.is_beside(&other) && !fork.is_same_place(&other));
        }
    }
}
