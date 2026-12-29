//! One browser per profile in use: Chromium locks the profile it runs on. This
//! keeps them apart, keeps their number under `max_browsers`, and does what is
//! done to a whole profile (clear it, remove it).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{
    Backing, CLOSE_GRACE, LAUNCH_PATIENCE, Session, SessionKind, Sessions, SharedBrowser, Tab,
    lock_if_no_tabs,
};
use crate::config::BrowserEngine;
use crate::control::{Caller, Closing};
use crate::profiles::DEFAULT_ID;

/// One profile's browser while it runs. Locked while it launches and until its
/// process is gone, so a profile never has two.
type Slot = tokio::sync::Mutex<Option<Arc<SharedBrowser>>>;

/// The running browsers by the id of their profile.
#[derive(Default)]
pub(super) struct Browsers(Mutex<HashMap<String, Arc<Slot>>>);

impl Browsers {
    pub(super) fn slot(&self, profile: &str) -> Arc<Slot> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(profile.to_string())
            .or_default()
            .clone()
    }

    fn all(&self) -> Vec<(String, Arc<Slot>)> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(id, slot)| (id.clone(), slot.clone()))
            .collect()
    }
}

/// Only Chromium has profiles beside the default one.
pub(super) fn engine_check(profile: &str, engine: BrowserEngine) -> Result<(), String> {
    if profile == DEFAULT_ID || engine == BrowserEngine::Chromium {
        return Ok(());
    }
    Err(format!(
        "browser profiles other than \"Default\" need the chromium engine; this browser runs {}",
        engine.as_str()
    ))
}

/// Which profile's browser goes to sleep when there are too many.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Candidate {
    /// Its incognito tabs would be gone for good: after the others.
    has_incognito: bool,
    last_used_ms: i64,
    profile: String,
}

/// Delete `dir` and all in it. Chromium's helpers outlive it by a moment and
/// may still write there, so a failure is tried again for a while.
async fn remove_dir(dir: &Path) -> Result<(), String> {
    const TRIES: u32 = 25;
    for attempt in 1.. {
        match tokio::fs::remove_dir_all(dir).await {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) if attempt == TRIES => {
                return Err(format!("removing {} failed: {e}", dir.display()));
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
    Ok(())
}

// Whoever launches or closes a browser holds `activate_lock`.
impl Sessions {
    pub async fn browser_running(&self) -> bool {
        for (_, slot) in self.browsers.all() {
            if slot.lock().await.is_some() {
                return true;
            }
        }
        false
    }

    pub(super) async fn running_browsers(&self) -> Vec<Arc<SharedBrowser>> {
        let mut running = Vec::new();
        for (_, slot) in self.browsers.all() {
            running.extend(slot.lock().await.clone());
        }
        running
    }

    /// What the profile's browser runs on, while it runs.
    pub(super) async fn running_engine(&self, profile: &str) -> Option<BrowserEngine> {
        let slot = self.browsers.slot(profile);
        slot.lock().await.as_ref().map(|shared| shared.engine)
    }

    fn has_live_tab(&self, profile: &str) -> bool {
        self.live_sessions()
            .iter()
            .any(|s| s.kind == SessionKind::Launched && s.tab.profile_id() == profile)
    }

    /// [`Self::shutdown_browser_if_idle`] for a caller that waits for the
    /// answer: behind somebody else's launch it is done later.
    pub(super) async fn shutdown_browser_soon(self: &Arc<Self>, profile: &str) {
        let idle = lock_if_no_tabs(&self.activate_lock, || self.has_live_tab(profile));
        match tokio::time::timeout(LAUNCH_PATIENCE, idle).await {
            Ok(Some(_activation)) => self.close_browser_if_idle(profile, None).await,
            Ok(None) => {}
            Err(_) => {
                let (sessions, profile) = (self.clone(), profile.to_string());
                tokio::spawn(
                    async move { sessions.shutdown_browser_if_idle(&profile, None).await },
                );
            }
        }
    }

    /// Close the profile's browser once none of its tabs has a page open,
    /// which also flushes the profile (cookies, storage) to disk.
    pub(super) async fn shutdown_browser_if_idle(&self, profile: &str, deadline: Option<&Arc<()>>) {
        let idle = lock_if_no_tabs(&self.activate_lock, || self.has_live_tab(profile)).await;
        if idle.is_some() {
            self.close_browser_if_idle(profile, deadline).await;
        }
    }

    /// The same for a caller that holds `activate_lock`.
    pub(super) async fn close_browser_if_idle(&self, profile: &str, deadline: Option<&Arc<()>>) {
        if self.has_live_tab(profile) {
            return;
        }
        let slot = self.browsers.slot(profile);
        let mut running = slot.lock().await;
        if let Some(shared) = running.take_if(|shared| {
            shared
                .renders
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .can_close(deadline)
        }) {
            shared.close(CLOSE_GRACE).await;
            tracing::info!(profile, "browser closed (no live tabs)");
        }
    }

    async fn close_browser(&self, profile: &str) {
        let slot = self.browsers.slot(profile);
        let mut running = slot.lock().await;
        if let Some(shared) = running.take() {
            shared.close(CLOSE_GRACE).await;
        }
    }

    pub(super) async fn close_every_browser(&self, grace: Duration) {
        let closing = self.browsers.all().into_iter().map(|(_, slot)| async move {
            let mut running = slot.lock().await;
            if let Some(shared) = running.take() {
                shared.close(grace).await;
            }
        });
        futures::future::join_all(closing).await;
    }

    /// Put other profiles to sleep, the one used longest ago first, until the
    /// browser of `profile` fits under `max_browsers`, too. Not one with a tab somebody
    /// watches or records, or that waits for a person, nor one that is drawing
    /// a PDF.
    pub(super) async fn make_room_for_browser(
        self: &Arc<Self>,
        profile: &str,
    ) -> Result<(), String> {
        let cap = self.config.load().max_browsers.max(1) as usize;
        loop {
            let mut running = Vec::new();
            for (id, slot) in self.browsers.all() {
                if id != profile
                    && let Some(shared) = slot.lock().await.clone()
                {
                    running.push((id, shared));
                }
            }
            if running.len() < cap {
                return Ok(());
            }
            let mut idle = Vec::new();
            for (id, shared) in running {
                idle.extend(self.sleep_candidate(id, &shared));
            }
            idle.sort();
            let mut made_room = false;
            for candidate in idle {
                if self.sleep_profile(&candidate.profile).await {
                    made_room = true;
                    break;
                }
            }
            if !made_room {
                return Err(format!(
                    "{cap} browser profiles are in use, which is the most at once \
                     (`max_browsers`), and somebody is busy in each; close the tabs of one, or \
                     raise max_browsers"
                ));
            }
        }
    }

    /// The profile as one that may go to sleep; None while somebody needs its
    /// browser.
    fn sleep_candidate(&self, profile: String, shared: &Arc<SharedBrowser>) -> Option<Candidate> {
        let free = shared
            .renders
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .can_close(None);
        if !free {
            return None;
        }
        let mut tabs = self.live_sessions();
        tabs.retain(
            |s| matches!(&s.backing, Backing::Shared(browser) if Arc::ptr_eq(browser, shared)),
        );
        for tab in &tabs {
            if self.held(tab) {
                return None;
            }
        }
        Some(Candidate {
            has_incognito: tabs.iter().any(|s| s.incognito),
            last_used_ms: tabs.iter().map(|s| s.last_used_ms()).max().unwrap_or(0),
            profile,
        })
    }

    /// Begin to close every tab of the profile, whatever kind it is; refused when
    /// somebody other than `by` has one. None is taken before this is dropped.
    fn close_tabs_of(
        &self,
        profile: &str,
        by: Option<&Caller>,
    ) -> Result<Vec<(Arc<Tab>, Closing)>, String> {
        let mut closing = Vec::new();
        for tab in self.list_tabs() {
            if tab.profile_id() == profile {
                let begun = tab.control.close(by)?;
                closing.push((tab, begun));
            }
        }
        Ok(closing)
    }

    /// Check the whole profile first. One busy tab means sleeping its
    /// neighbours would free no browser. Attached tabs run elsewhere.
    async fn sleep_profile(self: &Arc<Self>, profile: &str) -> bool {
        let mut live = self.live_sessions_of(profile);
        live.retain(|session| session.kind == SessionKind::Launched);
        let answers = futures::future::join_all(live.iter().map(|s| self.prepare_sleep(s))).await;
        let Some(ready) = answers.into_iter().collect::<Option<Vec<_>>>() else {
            return false;
        };
        if !ready.iter().all(|page| page.current(self)) {
            return false;
        }
        for page in ready {
            if !page.sleep(self, "make_room").await {
                return false;
            }
        }
        self.close_browser(profile).await;
        true
    }

    fn live_sessions_of(&self, profile: &str) -> Vec<Arc<Session>> {
        let mut live = self.live_sessions();
        live.retain(|s| s.tab.profile_id() == profile);
        live
    }

    /// One profile's "Clear browsing data": close its tabs' pages, quit its
    /// browser, and delete its sign-ins and downloads on disk. The tabs stay
    /// (asleep) and reopen signed out. For the default one, what the other
    /// engines keep goes too, and incognito and attached tabs are closed.
    /// Returns how many tabs were live. Refused while a person other than `by`
    /// has one of its tabs.
    pub async fn clear_browser_data(
        self: &Arc<Self>,
        profile: &str,
        by: Option<&Caller>,
    ) -> Result<usize, String> {
        // Now, and once it is this one's turn, which can take a while.
        drop(self.close_tabs_of(profile, by)?);
        let _guard = self.activate_lock.lock().await;
        let _closing = self.close_tabs_of(profile, by)?;
        if self.profiles.get(profile)?.is_none() {
            return Err("that browser profile is gone".to_string());
        }
        let live = self.live_sessions_of(profile);
        for session in &live {
            self.sleep_inner(&session.id, "stopped").await;
        }
        self.close_browser(profile).await;
        for tab in self.tabs_of(profile) {
            tab.remember(None);
        }
        if profile == DEFAULT_ID {
            for dir in [
                self.profile_dir(),
                self.downloads_dir(),
                self.lightpanda_dir(),
                self.obscura_dir(),
            ] {
                remove_dir(&dir).await?;
            }
        } else {
            remove_dir(&self.own_dir(profile)).await?;
        }
        for tab in self.tabs_of(profile) {
            tab.downloads
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
        }
        Ok(live.len())
    }

    /// Remove a profile: close its tabs, then delete its data, then its name.
    /// When its data cannot be deleted the profile stays. Returns how many tabs
    /// were closed. Refused while a person other than `by` has one of them.
    pub async fn remove_profile(
        self: &Arc<Self>,
        profile: &str,
        by: Option<&Caller>,
    ) -> Result<usize, String> {
        if profile == DEFAULT_ID {
            return Err(
                "the default browser profile cannot be removed; clear its data instead".to_string(),
            );
        }
        // Now, and once it is this one's turn, which can take a while.
        drop(self.close_tabs_of(profile, by)?);
        // Held to the end: a tab opened meanwhile waits, and then finds the
        // profile gone.
        let _guard = self.activate_lock.lock().await;
        let closing = self.close_tabs_of(profile, by)?;
        let Some(entry) = self.profiles.get(profile)? else {
            return Err("that browser profile is gone".to_string());
        };
        for (tab, _) in &closing {
            self.stop_inner(&tab.id, "stopped").await;
        }
        self.close_browser(profile).await;
        remove_dir(&self.own_dir(profile)).await.map_err(|e| {
            format!(
                "the data of browser profile \"{}\" could not be deleted, so the profile stays: \
                 {e}",
                entry.name
            )
        })?;
        self.profiles.forget(profile)?;
        Ok(closing.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Taken;

    #[test]
    fn only_chromium_has_other_profiles() {
        for engine in [BrowserEngine::Lightpanda, BrowserEngine::Obscura] {
            assert!(engine_check(DEFAULT_ID, engine).is_ok());
            let error = engine_check("a1", engine).unwrap_err();
            assert!(error.contains(engine.as_str()), "{error}");
        }
        assert!(engine_check("a1", BrowserEngine::Chromium).is_ok());
    }

    #[test]
    fn the_profile_used_longest_ago_sleeps_first_and_incognito_tabs_last() {
        let candidate = |profile: &str, last_used_ms, has_incognito| Candidate {
            has_incognito,
            last_used_ms,
            profile: profile.to_string(),
        };
        let all = [
            candidate("new", 9, false),
            candidate("private", 1, true),
            candidate("old", 5, false),
        ];
        assert_eq!(all.into_iter().min().unwrap().profile, "old");
    }

    #[tokio::test]
    async fn a_folder_that_is_not_there_counts_as_removed() {
        let dir = std::env::temp_dir().join(format!("browser-gone-{}", uuid::Uuid::new_v4()));
        assert_eq!(remove_dir(&dir).await, Ok(()));
        std::fs::create_dir_all(dir.join("chromium/Default")).unwrap();
        assert_eq!(remove_dir(&dir).await, Ok(()));
        assert!(!dir.exists());
    }

    /// A worker on this folder, with nobody on the bus and no browser.
    fn worker(data_dir: &std::path::Path) -> Arc<Sessions> {
        let config = crate::config::WorkerConfig {
            data_dir: data_dir.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let options = iii_sdk::InitOptions::default();
        let nobody = Arc::new(iii_sdk::register_worker("ws://127.0.0.1:9", options));
        let emitter = Arc::new(crate::events::Emitter::for_iii(nobody.clone()));
        Sessions::new(config.into_shared(), emitter, nobody)
    }

    #[tokio::test]
    async fn a_profile_keeps_its_sign_ins_when_a_tab_is_taken_before_its_turn_comes() {
        let dir = std::env::temp_dir().join(format!("browser-taken-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let work = worker(&dir).profiles.create("Work", true, 0).unwrap();
        // A sleeping tab in it, as an earlier worker left it.
        let tab = serde_json::json!({
            "id": "b1", "url": "https://a.test/", "title": "A", "created_ms": 1, "profile": work.id
        });
        let saved = serde_json::json!({ "next_slot": 1, "tabs": [tab] }).to_string();
        std::fs::write(dir.join("profile-tabs.json"), saved).unwrap();
        let sessions = worker(&dir);
        let tab = sessions.tab("b1").expect("the tab");
        let sign_ins = sessions.chromium_dir(&work.id).join("Cookies");
        std::fs::create_dir_all(sign_ins.parent().unwrap()).unwrap();
        std::fs::write(&sign_ins, "anna").unwrap();

        for remove in [false, true] {
            // Another tab is waking up, and holds them up.
            let waking = sessions.activate_lock.lock().await;
            let ends = async {
                if remove {
                    sessions.remove_profile(&work.id, None).await
                } else {
                    sessions.clear_browser_data(&work.id, None).await
                }
            };
            tokio::pin!(ends);
            assert!(futures::poll!(&mut ends).is_pending());
            tab.control.take(60, "desk", false);
            drop(waking);
            let why = ends.await.unwrap_err();
            assert!(why.contains("a person has control"), "{why}");
            assert!(sign_ins.exists(), "remove: {remove}");
            assert!(sessions.tab("b1").is_some(), "remove: {remove}");
            tab.control.end(tab.control.now().unwrap());
        }
        assert_eq!(sessions.clear_browser_data(&work.id, None).await, Ok(0));
        assert!(!sign_ins.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn a_tab_that_closed_is_not_held_up_by_another_ones_launch() {
        let dir = std::env::temp_dir().join(format!("browser-closed-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let tab = |id: &str| serde_json::json!({ "id": id, "url": "https://a.test/", "title": "A", "created_ms": 1 });
        let saved = serde_json::json!({ "next_slot": 2, "tabs": [tab("b1"), tab("b2")] });
        std::fs::write(dir.join("tabs.json"), saved.to_string()).unwrap();
        let sessions = worker(&dir);
        let launching = sessions.activate_lock.lock().await;
        let (stops, sleeps) = (sessions.tab("b1").unwrap(), sessions.tab("b2").unwrap());
        let person = Caller {
            from: crate::person::Caller::Other,
            holder: None,
        };
        let stop = sessions.stop_for(&person, "b1");
        let closing = sleeps.control.close(None).unwrap();
        let sleep = async {
            sessions.sleep_with(closing, &sleeps, "idle").await;
            sessions.shutdown_browser_soon(sleeps.profile_id()).await;
        };
        tokio::pin!(stop, sleep);
        // The page is gone, and only the browser waits for its turn.
        assert!(futures::poll!(&mut stop).is_pending());
        assert!(futures::poll!(&mut sleep).is_pending());
        assert!(sessions.tab("b1").is_none());
        for tab in [&stops, &sleeps] {
            assert_eq!(tab.control.take(60, "desk", false), Taken::Fresh);
        }
        drop(launching);
        assert_eq!(stop.await, Ok(true));
        sleep.await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}
