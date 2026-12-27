use std::collections::BTreeMap;
use std::fmt;
use std::net::IpAddr;

use crate::Secret;

/// What a cookie says about requests from other sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    /// The cookie says nothing, or something unknown. It has to stay that way:
    /// guessing `None` would send it along with more requests.
    Unspecified,
    None,
    Lax,
    Strict,
}

/// A cookie of a picked site, as its browser holds it.
pub struct Cookie {
    /// Without a leading dot.
    pub host: String,
    /// Only for `host` itself, not for hosts below it. It has to be written
    /// without a domain: naming one would widen it.
    pub host_only: bool,
    pub name: Secret,
    pub value: Secret,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    /// Seconds since the Unix epoch; `None` ends with the browser.
    pub expires: Option<i64>,
    pub same_site: SameSite,
}

impl Cookie {
    /// The address the cookie is set for.
    #[must_use]
    pub fn url(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        let bare_ipv6 = self.host.contains(':') && !self.host.starts_with('[');
        if bare_ipv6 {
            format!("{scheme}://[{}]{}", self.host, self.path)
        } else {
            format!("{scheme}://{}{}", self.host, self.path)
        }
    }

    /// The domain to name when setting it: `None` for a host-only cookie.
    #[must_use]
    pub fn domain(&self) -> Option<String> {
        (!self.host_only).then(|| format!(".{}", self.host))
    }

    #[must_use]
    pub fn site(&self) -> String {
        site_of(&self.host)
    }
}

/// Nothing of a cookie, not its host or path either: a path can carry an id.
impl fmt::Debug for Cookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cookie([hidden])")
    }
}

/// Why a cookie stays behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftOut {
    /// Counts only inside another site. Without that part it would count
    /// everywhere.
    Partitioned,
    /// Of a Firefox container or a private window, which are apart on purpose.
    Container,
    /// Encrypted with a key that isn't at hand.
    Locked,
    Expired,
    /// Not text, or with characters no cookie has.
    Damaged,
}

/// A site in a profile. Carries no cookie, only how many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    /// How many can be copied, as far as can be told without decrypting them.
    pub cookies: usize,
    /// How many can't.
    pub left_out: usize,
}

/// The cookies of one picked site, and what of it stays behind.
#[derive(Debug)]
pub struct SiteCookies {
    pub site: String,
    pub cookies: Vec<Cookie>,
    pub left_out: BTreeMap<LeftOut, usize>,
}

impl SiteCookies {
    pub(crate) fn new(site: &str) -> Self {
        Self {
            site: site.to_string(),
            cookies: Vec::new(),
            left_out: BTreeMap::new(),
        }
    }

    /// The entry of the site `host` belongs to, made when it is the first.
    pub(crate) fn of<'a>(sites: &'a mut BTreeMap<String, Self>, host: &str) -> &'a mut Self {
        let site = site_of(host);
        sites
            .entry(site.clone())
            .or_insert_with(|| Self::new(&site))
    }

    pub(crate) fn leave_out(&mut self, why: LeftOut) {
        *self.left_out.entry(why).or_default() += 1;
    }
}

/// A cookie seen while counting: its host as stored, and whether it stays
/// behind anyway.
pub(crate) struct Seen {
    pub host: String,
    pub left_out: Option<LeftOut>,
}

/// A name or a value as text. Never repaired: with a byte replaced it would be
/// another one, and a control character is a sign of a wrong key.
pub(crate) fn text(bytes: &[u8]) -> Option<Secret> {
    let text = std::str::from_utf8(bytes).ok()?;
    let clean = !text.chars().any(|c| c.is_control() && c != '\t');
    clean.then(|| Secret::new(text.to_string()))
}

/// The host without the dot that marks a cookie for the hosts below it too.
pub(crate) fn bare_host(host: &str) -> &str {
    host.strip_prefix('.').unwrap_or(host)
}

/// The site a cookie's host belongs to: `accounts.example.co.uk` is part of
/// `example.co.uk`. An address, `localhost` and a public suffix stand alone.
#[must_use]
pub fn site_of(host: &str) -> String {
    let host = bare_host(host).to_ascii_lowercase();
    let address = host.trim_start_matches('[').trim_end_matches(']');
    if address.parse::<IpAddr>().is_ok() {
        return host;
    }
    match psl::domain_str(&host) {
        Some(domain) => domain.to_string(),
        None => host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(host: &str, host_only: bool, secure: bool) -> Cookie {
        Cookie {
            host: host.to_string(),
            host_only,
            name: Secret::new("made-up-name".to_string()),
            value: Secret::new("made-up-value".to_string()),
            path: "/made-up-path".to_string(),
            secure,
            http_only: true,
            expires: None,
            same_site: SameSite::Lax,
        }
    }

    #[test]
    fn hosts_group_by_registrable_domain() {
        for (host, site) in [
            (".example.com", "example.com"),
            ("accounts.example.co.uk", "example.co.uk"),
            ("Shop.Example.com", "example.com"),
            ("someone.github.io", "someone.github.io"),
            ("localhost", "localhost"),
            ("192.168.1.20", "192.168.1.20"),
            ("[::1]", "[::1]"),
        ] {
            assert_eq!(site_of(host), site, "{host}");
        }
    }

    #[test]
    fn a_host_only_cookie_names_no_domain() {
        assert_eq!(cookie("example.test", true, true).domain(), None);
        assert_eq!(
            cookie("example.test", false, true).domain().as_deref(),
            Some(".example.test")
        );
    }

    #[test]
    fn the_address_follows_secure_and_brackets_ipv6() {
        assert_eq!(
            cookie("example.test", true, true).url(),
            "https://example.test/made-up-path"
        );
        assert_eq!(
            cookie("::1", true, false).url(),
            "http://[::1]/made-up-path"
        );
    }

    #[test]
    fn debug_shows_nothing_of_a_cookie() {
        let mut site = SiteCookies::new("example.test");
        site.cookies
            .push(cookie("secret-host.example.test", true, true));
        let printed = format!("{site:?}");
        assert!(!printed.contains("made-up"), "{printed}");
        assert!(!printed.contains("secret-host"), "{printed}");
    }
}
