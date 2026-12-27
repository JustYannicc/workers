// Ported from T3 Code. Copyright (c) 2026 T3 Tools Inc. MIT License, see NOTICE.

//! What can be asked about a profile: its sites, and the cookies of some.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cookie::{Seen, Site, SiteCookies, site_of};
use crate::database::with_copy;
use crate::host::Host;
use crate::keys::{KeyError, KeyRequest, KeyStore};
use crate::sources::{self, Blocked, Browser, Engine};
use crate::{chromium, firefox, running, safari};

/// Why a profile couldn't be read. Never quotes what was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// That browser isn't here.
    UnknownBrowser,
    /// That profile isn't one of the browser's.
    UnknownProfile,
    Blocked(Blocked),
    /// The browser runs, or something else holds its file.
    InUse,
    Key(KeyError),
    Unreadable,
    NoTemporaryFolder,
    /// The copy of the database couldn't be removed.
    CopyLeft(PathBuf),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownBrowser => f.write_str("That browser isn't here any more."),
            Self::UnknownProfile => f.write_str("That profile isn't there any more."),
            Self::Blocked(why) => why.fmt(f),
            Self::InUse => f.write_str("The browser is running and holds its file."),
            Self::Key(why) => why.fmt(f),
            Self::Unreadable => f.write_str("Its cookies can't be read."),
            Self::NoTemporaryFolder => {
                f.write_str("There is no room for a copy of its cookies in the temporary folder.")
            }
            Self::CopyLeft(path) => write!(
                f,
                "The copy of its cookies couldn't be removed. Please delete {}.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ReadError {}

/// The sites of a profile, by name, with how many cookies each has. Asks for
/// no key and decrypts nothing.
pub fn sites(host: &Host, browser: &str, profile: &Path) -> Result<Vec<Site>, ReadError> {
    let found = Found::new(host, browser, profile)?;
    let mut sites: BTreeMap<String, Site> = BTreeMap::new();
    for cookie in found.seen(host, now())? {
        let name = site_of(&cookie.host);
        let site = sites.entry(name.clone()).or_insert(Site {
            name,
            cookies: 0,
            left_out: 0,
        });
        match cookie.left_out {
            None => site.cookies += 1,
            Some(_) => site.left_out += 1,
        }
    }
    Ok(sites.into_values().collect())
}

/// The cookies of the `picked` sites, one entry for each of them, also for one
/// without cookies. Nothing of another site is read beyond its host, and the
/// key is asked for only when a picked cookie needs it, after the copy of the
/// database is gone.
pub fn read(
    host: &Host,
    keys: &dyn KeyStore,
    browser: &str,
    profile: &Path,
    picked: &BTreeSet<String>,
) -> Result<Vec<SiteCookies>, ReadError> {
    let found = Found::new(host, browser, profile)?;
    let now = now();
    let mut sites: BTreeMap<String, SiteCookies> = picked
        .iter()
        .map(|site| (site.clone(), SiteCookies::new(site)))
        .collect();

    // From one state of the database: what is counted is what is read.
    match found.browser.engine {
        Engine::Chromium => {
            let (seen, rows) = with_copy(&host.temp, &found.file, |copy| {
                let seen = chromium::seen(copy, now)?;
                let rows = chromium::rows(copy, &hosts_of(&seen, picked), now)?;
                Ok((seen, rows))
            })?;
            count_left_out(&mut sites, &seen);
            let request = KeyRequest {
                os: host.os,
                browser: found.browser.name,
                keychain: found.browser.keychain,
                application: found.browser.keyring_application,
            };
            chromium::decrypt_into(&mut sites, rows, keys, &request)?;
        }
        Engine::Firefox => {
            let seen = with_copy(&host.temp, &found.file, |copy| {
                let seen = firefox::seen(copy, now)?;
                firefox::read_into(&mut sites, copy, &hosts_of(&seen, picked), now)?;
                Ok(seen)
            })?;
            count_left_out(&mut sites, &seen);
        }
        Engine::Safari => {
            let file = safari::load(&found.file)?;
            let seen = safari::seen(&file, now)?;
            safari::read_into(&mut sites, &file, &hosts_of(&seen, picked), now)?;
            count_left_out(&mut sites, &seen);
        }
    }
    Ok(sites.into_values().collect())
}

/// The hosts, as stored, that belong to a picked site.
fn hosts_of(seen: &[Seen], picked: &BTreeSet<String>) -> Vec<String> {
    let hosts: BTreeSet<&String> = seen.iter().map(|cookie| &cookie.host).collect();
    hosts
        .into_iter()
        .filter(|host| picked.contains(&site_of(host)))
        .cloned()
        .collect()
}

fn count_left_out(sites: &mut BTreeMap<String, SiteCookies>, seen: &[Seen]) {
    for cookie in seen {
        if let Some(why) = cookie.left_out
            && let Some(site) = sites.get_mut(&site_of(&cookie.host))
        {
            site.leave_out(why);
        }
    }
}

/// A profile that was looked up just now, and the file with its cookies.
struct Found {
    browser: &'static Browser,
    file: PathBuf,
}

impl Found {
    /// The path has to be one the browser lists at this moment, so a caller
    /// can't lead this to a file elsewhere.
    fn new(host: &Host, browser: &str, profile: &Path) -> Result<Self, ReadError> {
        let source = Browser::by_id(browser)
            .and_then(|browser| sources::source(host, browser))
            .ok_or(ReadError::UnknownBrowser)?;
        if let Some(why) = source.blocked {
            return Err(ReadError::Blocked(why));
        }
        let profile = source
            .profiles
            .iter()
            .find(|listed| listed.directory == profile)
            .ok_or(ReadError::UnknownProfile)?;
        if running::is_running(host, source.browser, &profile.directory) {
            return Err(ReadError::InUse);
        }
        let file = source
            .browser
            .cookie_file(&profile.directory)
            .ok_or(ReadError::UnknownProfile)?;
        Ok(Self {
            browser: source.browser,
            file,
        })
    }

    fn seen(&self, host: &Host, now: i64) -> Result<Vec<Seen>, ReadError> {
        match self.browser.engine {
            Engine::Chromium => with_copy(&host.temp, &self.file, |copy| chromium::seen(copy, now)),
            Engine::Firefox => with_copy(&host.temp, &self.file, |copy| firefox::seen(copy, now)),
            Engine::Safari => safari::seen(&safari::load(&self.file)?, now),
        }
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0)
}
