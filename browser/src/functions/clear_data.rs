//! `browser::clear-data` — clear the browsing data of the site a tab is on
//! (its cookies, its storage, plus the shared cache), the way a browser's
//! per-site "Clear cookies and site data" does. `browser::clear-browser-data`
//! is the whole-profile version: every tab of the profile, every site.

use futures::future::BoxFuture;
use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::go_on_or;
use crate::control::TAKEN_MEANWHILE;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ClearDataInput {
    pub session_id: String,
    /// Delete the cookies the current page can see (its site's cookies).
    /// Default true.
    #[serde(default)]
    pub cookies: Option<bool>,
    /// Clear the HTTP cache (shared by every tab of its profile). Default true.
    #[serde(default)]
    pub cache: Option<bool>,
    /// Clear localStorage / sessionStorage / IndexedDB for the current
    /// origin. Default true.
    #[serde(default)]
    pub storage: Option<bool>,
    /// The word of whoever has control of the tab (browser::sessions::hold). An
    /// agent leaves it out.
    #[serde(default)]
    pub holder: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ClearDataOutput {
    pub ok: bool,
    /// What was cleared, for the confirmation message.
    pub cleared: Vec<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ClearBrowserDataInput {
    /// The browser profile to clear, by id or name (browser::profiles::list).
    /// Omit for the default one. The other profiles are not touched.
    #[serde(default)]
    pub profile: Option<String>,
    /// The word of whoever has control of a tab (browser::sessions::hold): it is
    /// refused while somebody else has one. An agent leaves it out.
    #[serde(default)]
    pub holder: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ClearBrowserDataOutput {
    pub ok: bool,
    /// Tabs whose page was closed to release the profile; they reopen on
    /// the next call, signed out.
    pub closed_pages: u64,
    /// The profile directory that was deleted.
    pub profile_dir: String,
}

/// Something to clear: its name, whether it was asked for (by default yes), and
/// the work, true when it cleared something.
type Clears<'a> = (
    &'static str,
    Option<bool>,
    BoxFuture<'a, Result<bool, Error>>,
);

/// Clear one after the other, and nothing more once a person took the tab: it is
/// their site by then.
pub async fn in_turn<const N: usize>(steps: [Clears<'_>; N]) -> Result<Vec<String>, Error> {
    let mut cleared = Vec::new();
    for (name, asked, clear) in steps {
        if !asked.unwrap_or(true) {
            continue;
        }
        go_on_or(TAKEN_MEANWHILE)?;
        if clear.await? {
            cleared.push(name.to_string());
        }
    }
    Ok(cleared)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use futures::FutureExt;

    use super::*;
    use crate::control::{Caller, Control, step};

    #[tokio::test]
    async fn nothing_more_is_cleared_once_a_person_took_the_tab() {
        let control = Arc::new(Control::default());
        let agent = Caller {
            from: crate::person::Caller::Agent,
            holder: None,
        };
        let (step, _) = control.begin(&agent, "browser::clear-data").unwrap();
        let wiped = AtomicBool::new(false);
        let cache = async {
            control.take(60, "desk", false);
            Ok(true)
        };
        let storage = async {
            wiped.store(true, Ordering::Relaxed);
            Ok(true)
        };
        let steps = [
            ("cache", None, cache.boxed()),
            ("storage", None, storage.boxed()),
        ];
        let cleared = step::run(Arc::new(step), in_turn(steps)).await;
        assert!(cleared.unwrap_err().to_string().contains("took control"));
        assert!(!wiped.load(Ordering::Relaxed), "the storage of their site");
    }

    #[tokio::test]
    async fn only_what_was_asked_for_is_cleared() {
        let step = |works: bool| async move { Ok(works) }.boxed();
        let steps = [
            ("cookies", Some(false), step(true)),
            ("cache", Some(true), step(true)),
            ("storage", None, step(false)),
        ];
        assert_eq!(in_turn(steps).await.unwrap(), ["cache"]);
    }
}
