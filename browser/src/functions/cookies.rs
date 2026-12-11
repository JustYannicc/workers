//! `browser::cookies::list` / `set` / `clear` — the session's cookies, the
//! way a browser's cookie manager and "import cookies" work. Import accepts a
//! parsed list (the console reads a JSON or Netscape file into it); list reads
//! the cookies visible to the current page, or to the URLs the caller names;
//! clear deletes the same set.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One cookie as read from or written to the session. A subset of the CDP
/// cookie shape: what a person setting a cookie actually provides.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
pub struct CookieSpec {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Seconds since the Unix epoch; omitted for a session cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_only: Option<bool>,
    /// `Strict`, `Lax`, or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_site: Option<String>,
}

/// Most URLs one `urls` list may name.
pub const MAX_URLS: usize = 32;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CookiesListInput {
    pub session_id: String,
    /// The http(s) URLs whose cookies to list: every cookie a request to one
    /// of them would send, including cookies scoped to another path or host
    /// of the site than the current page's. Omitted: the cookies of the
    /// current page and its frames. At most 32; no credentials in them.
    #[serde(default)]
    #[schemars(length(min = 1, max = 32))]
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CookiesListOutput {
    pub cookies: Vec<CookieSpec>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CookiesSetInput {
    pub session_id: String,
    /// Cookies to set. A cookie without a domain is scoped to the current
    /// page's URL.
    pub cookies: Vec<CookieSpec>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CookiesSetOutput {
    pub ok: bool,
    /// How many cookies were sent.
    pub count: usize,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CookiesClearInput {
    pub session_id: String,
    /// The http(s) URLs whose cookies to delete, as in
    /// `browser::cookies::list`. Omitted: the cookies of the current page and
    /// its frames. At most 32; no credentials in them.
    #[serde(default)]
    #[schemars(length(min = 1, max = 32))]
    pub urls: Option<Vec<String>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CookiesClearOutput {
    pub ok: bool,
}

/// Check a caller's `urls` before they reach `Network.getCookies`: a
/// non-empty list of at most [`MAX_URLS`] absolute http(s) URLs with a host
/// and no userinfo. Errors name the entry by index and never repeat it, since
/// a URL can carry a token.
pub fn check_urls(urls: Option<Vec<String>>) -> Result<Option<Vec<String>>, String> {
    let Some(urls) = urls else {
        return Ok(None);
    };
    if urls.is_empty() {
        return Err("urls is empty; omit it for the current page's cookies".to_string());
    }
    if urls.len() > MAX_URLS {
        return Err(format!(
            "urls names {} URLs; at most {MAX_URLS} are accepted",
            urls.len()
        ));
    }
    urls.iter()
        .enumerate()
        .map(|(i, raw)| {
            let target = crate::ssrf::parse_target(raw).map_err(|e| format!("urls[{i}]: {e}"))?;
            if !target.url.username().is_empty() || target.url.password().is_some() {
                return Err(format!("urls[{i}]: credentials in a URL are not accepted"));
            }
            Ok(target.url.to_string())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(list: &[&str]) -> Option<Vec<String>> {
        Some(list.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn omitted_urls_mean_the_current_page() {
        assert_eq!(check_urls(None), Ok(None));
    }

    #[test]
    fn http_and_https_urls_pass() {
        let checked = check_urls(urls(&[
            "https://example.com/auth/refresh",
            "http://127.0.0.1:8080/",
            "https://api.example.com",
        ]))
        .expect("valid");
        assert_eq!(
            checked,
            urls(&[
                "https://example.com/auth/refresh",
                "http://127.0.0.1:8080/",
                "https://api.example.com/",
            ])
        );
    }

    #[test]
    fn an_empty_or_oversized_list_is_refused() {
        assert!(check_urls(Some(Vec::new())).is_err());
        let many = vec!["https://example.com/".to_string(); MAX_URLS + 1];
        assert!(check_urls(Some(many)).is_err());
        let most = vec!["https://example.com/".to_string(); MAX_URLS];
        assert!(check_urls(Some(most)).is_ok());
    }

    #[test]
    fn other_schemes_and_bad_urls_are_refused() {
        for bad in [
            "file:///etc/passwd",
            "chrome://settings",
            "javascript:alert(1)",
            "data:text/plain,x",
            "/relative/path",
            "not a url",
        ] {
            assert!(check_urls(urls(&[bad])).is_err(), "{bad} passed");
        }
    }

    /// Errors name the entry, never its text: a URL can carry a token.
    #[test]
    fn errors_never_repeat_the_url() {
        for bad in [
            "https://user:hunter2@example.com/",
            "https://hunter2@example.com/",
            "ftp://example.com/hunter2",
            "https://[hunter2/",
        ] {
            let err = check_urls(urls(&["https://example.com/", bad])).expect_err(bad);
            assert!(err.starts_with("urls[1]: "), "{err}");
            assert!(!err.contains("hunter2"), "{err}");
        }
    }
}
