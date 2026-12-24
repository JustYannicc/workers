//! The running watches. Every second [`Watches::run`] lets time pass for each
//! one, tells what is due, and reads the folders whose turn it is: every
//! `limits.poll_interval_ms`, and at once when the folder's listener saw
//! something arrive. A folder is read once for all of its watches. A watch
//! nobody observes is read on until its grace is over; what it finds waits.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use iii_sdk::errors::Error;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::event::Outlet;
use super::folder::{Ask, Failure, Folders, Place};
use super::record::{Status, Watch};
use super::store::Store;
use crate::events::Event;
use crate::events::dispatcher::{Delivery, EventDispatcher};

/// Most watches that look at the same time.
pub const MAX_WATCHES: usize = 100;
/// How long `watch-status` still knows a watch that ended.
const KEPT_AFTER_END: Duration = Duration::days(7);
/// How long to wait before saving again after `state` refused or was away.
const SAVE_AGAIN: Duration = Duration::seconds(30);

/// What became of a request to start a watch.
pub enum Begun {
    /// It has to read its folder now. Holds the stopped watch it goes on with.
    Started(Option<Box<Watch>>),
    /// It runs already, or it is over for good.
    Known,
    /// The id belongs to a watch for something else.
    Taken,
    /// [`MAX_WATCHES`] look already.
    Full,
}

#[derive(Default)]
struct Turn {
    /// When the folder is read next; `None` for at once.
    next: Option<DateTime<Utc>>,
    reading: bool,
}

#[derive(Default)]
struct Inner {
    watches: BTreeMap<String, Watch>,
    turns: HashMap<Place, Turn>,
    /// Watches whose record in `state` is behind.
    unsaved: BTreeSet<String>,
    save_after: Option<DateTime<Utc>>,
    loaded: bool,
}

pub struct Watches {
    outlet: Arc<dyn Outlet>,
    folders: Arc<dyn Folders>,
    store: Store,
    inner: Mutex<Inner>,
    /// What `state` holds by key, as this process last read or wrote it. Held
    /// while saving, so an older record never lands on a newer one.
    saved: tokio::sync::Mutex<HashMap<String, Value>>,
}

impl Watches {
    pub fn new(outlet: Arc<dyn Outlet>, folders: Arc<dyn Folders>, store: Store) -> Self {
        Self {
            outlet,
            folders,
            store,
            inner: Mutex::default(),
            saved: tokio::sync::Mutex::default(),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Loads the stored watches, then keeps them going.
    pub async fn run(self: Arc<Self>) {
        let mut wait = std::time::Duration::from_millis(250);
        while let Err(error) = self.load().await {
            tracing::warn!(%error, "the mail watches could not be read from state; trying again");
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(std::time::Duration::from_secs(30));
        }
        let mut second = tokio::time::interval(std::time::Duration::from_secs(1));
        second.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            second.tick().await;
            self.settle(Utc::now()).await;
            for place in self.due(Utc::now()) {
                let watches = self.clone();
                tokio::spawn(async move { watches.look(&place, Utc::now()).await });
            }
        }
    }

    /// Reads the stored watches. One without an observer gets the whole grace
    /// again: its observer may be starting too.
    pub async fn load(&self) -> Result<(), Error> {
        let records = self.store.all().await?;
        let mut saved = self.saved.lock().await;
        let mut inner = self.inner();
        for record in records {
            match serde_json::from_value::<Watch>(record.clone()) {
                Ok(mut watch) => {
                    watch.unobserved_since = None;
                    saved.insert(watch.watch_id.clone(), record);
                    inner.watches.insert(watch.watch_id.clone(), watch);
                }
                Err(error) => tracing::warn!(%error, "a stored mail watch could not be read"),
            }
        }
        inner.loaded = true;
        Ok(())
    }

    pub fn loaded(&self) -> bool {
        self.inner().loaded
    }

    pub fn get(&self, watch_id: &str) -> Option<Watch> {
        self.inner().watches.get(watch_id).cloned()
    }

    /// Starts `watch`, or goes on with the one that has its id.
    pub fn begin(&self, watch: Watch) -> Begun {
        let mut inner = self.inner();
        let id = watch.watch_id.clone();
        let known = inner.watches.get(&id).cloned();
        if let Some(known) = &known {
            let place = known.account == watch.account && known.folder == watch.folder;
            if !place || known.target != watch.target {
                return Begun::Taken;
            }
            if known.looks() {
                if let Some(running) = inner.watches.get_mut(&id) {
                    running.expires_at = watch.expires_at;
                }
                inner.unsaved.insert(id);
                return Begun::Known;
            }
            if known.status != Status::Stopped {
                return Begun::Known;
            }
        }
        if inner.watches.values().filter(|other| other.looks()).count() >= MAX_WATCHES {
            return Begun::Full;
        }
        let started = match known.clone() {
            Some(mut stopped) => {
                stopped.resume(watch.expires_at);
                stopped
            }
            None => watch,
        };
        inner.watches.insert(id.clone(), started);
        inner.unsaved.insert(id);
        Begun::Started(known.map(Box::new))
    }

    /// Undoes [`Self::begin`]: `before` is what it started from.
    pub async fn undo(&self, watch_id: &str, before: Option<Box<Watch>>) {
        {
            let mut inner = self.inner();
            match before {
                Some(before) => inner.watches.insert(watch_id.to_string(), *before),
                None => inner.watches.remove(watch_id),
            };
            inner.unsaved.insert(watch_id.to_string());
        }
        // What cannot be saved now is saved later.
        let _ = self.save_one(watch_id).await;
    }

    pub fn change(&self, watch_id: &str, change: impl FnOnce(&mut Watch)) {
        let mut inner = self.inner();
        if let Some(watch) = inner.watches.get_mut(watch_id) {
            change(watch);
            inner.unsaved.insert(watch_id.to_string());
        }
    }

    /// The folder's listener saw something arrive.
    pub fn arrived(&self, account: &str, folder: &str) {
        let place = (account.to_string(), folder.to_string());
        if let Some(turn) = self.inner().turns.get_mut(&place) {
            turn.next = None;
        }
    }

    /// Lets time pass for every watch and tells what is due.
    pub async fn settle(&self, now: DateTime<Utc>) {
        let grace = Duration::minutes(self.folders.limits().await.watch_grace_minutes.into());
        let mut events = Vec::new();
        {
            let mut inner = self.inner();
            let Inner {
                watches, unsaved, ..
            } = &mut *inner;
            for (id, watch) in watches.iter_mut().filter(|(_, watch)| watch.open()) {
                let before = watch.clone();
                let observed = self.outlet.observed(&watch.possible_events());
                watch.pass_time(now, observed, grace);
                if observed {
                    events.extend(watch.next_event(now, |event| {
                        self.outlet.observed(std::slice::from_ref(event))
                    }));
                }
                if *watch != before {
                    unsaved.insert(id.clone());
                }
            }
            watches.retain(|id, watch| {
                let old = watch.ended_at.is_some_and(|at| now - at > KEPT_AFTER_END);
                if old {
                    unsaved.insert(id.clone());
                }
                !old
            });
        }
        // Saved first: a restart in between tells the same event again.
        self.save(now).await;
        for event in events {
            if self.outlet.tell(&event).await {
                self.change(&event.watch_id, |watch| watch.told(&event));
            }
        }
        self.save(now).await;
    }

    /// The folders to read now. Each one's turn is taken until
    /// [`Self::look`] is over.
    pub fn due(&self, now: DateTime<Utc>) -> Vec<Place> {
        let mut inner = self.inner();
        let Inner { watches, turns, .. } = &mut *inner;
        let places: BTreeSet<Place> = watches
            .values()
            .filter(|watch| watch.looks())
            .map(|watch| (watch.account.clone(), watch.folder.clone()))
            .collect();
        turns.retain(|place, turn| turn.reading || places.contains(place));
        let mut due = Vec::new();
        for place in places {
            let turn = turns.entry(place.clone()).or_default();
            if !turn.reading && turn.next.is_none_or(|next| next <= now) {
                turn.reading = true;
                due.push(place);
            }
        }
        due
    }

    /// Reads a folder for the watches on it. Returns what went wrong.
    pub async fn look(&self, place: &Place, now: DateTime<Utc>) -> Option<Failure> {
        let asks: Vec<Ask> = {
            let mut inner = self.inner();
            // What arrives from here on asks for another look.
            inner.turns.entry(place.clone()).or_default().next = Some(DateTime::<Utc>::MAX_UTC);
            let on_it = inner.watches.values().filter(|watch| {
                watch.looks() && watch.account == place.0 && watch.folder == place.1
            });
            on_it
                .map(|watch| Ask {
                    watch_id: watch.watch_id.clone(),
                    target: watch.target.clone(),
                    read: watch.read,
                })
                .collect()
        };
        let (found, failure) = self.folders.look(place, &asks).await;
        let interval = Duration::milliseconds(self.folders.limits().await.poll_interval_ms as i64);
        {
            let mut inner = self.inner();
            let Inner {
                watches,
                turns,
                unsaved,
                ..
            } = &mut *inner;
            let mut moved = false;
            for (watch_id, found) in found {
                let Some(watch) = watches.get_mut(&watch_id) else {
                    continue;
                };
                // Somebody ended it, or started it anew, meanwhile.
                let ask = asks.iter().find(|ask| ask.watch_id == watch_id);
                if ask.is_none_or(|ask| ask.read != watch.read) {
                    continue;
                }
                if watch.read != Some(found.read) {
                    moved = true;
                    unsaved.insert(watch_id);
                }
                watch.found(found, now);
            }
            let mut failures = 0;
            if let Some(Failure { code, .. }) = &failure {
                tracing::warn!(account = %place.0, folder = %place.1, code, "a look for watched mail failed");
                for ask in asks.iter().filter(|_| !moved) {
                    if let Some(watch) = watches.get_mut(&ask.watch_id) {
                        watch.failed(code, now);
                        failures = failures.max(watch.failures);
                        unsaved.insert(ask.watch_id.clone());
                    }
                }
            }
            let turn = turns.entry(place.clone()).or_default();
            turn.reading = false;
            // Unless something arrived during the look.
            if turn.next.is_some() {
                turn.next = Some(now + interval * (1 << failures.min(5)));
            }
        }
        self.save(now).await;
        failure
    }

    /// Writes what changed. What `state` does not take now is written later.
    async fn save(&self, now: DateTime<Utc>) {
        let unsaved: Vec<String> = {
            let inner = self.inner();
            if inner.save_after.is_some_and(|after| now < after) {
                return;
            }
            inner.unsaved.iter().cloned().collect()
        };
        for id in unsaved {
            if let Err(error) = self.save_one(&id).await {
                tracing::warn!(%error, "mail watches could not be saved in state; trying again");
                self.inner().save_after = Some(now + SAVE_AGAIN);
                return;
            }
        }
        self.inner().save_after = None;
    }

    pub async fn save_one(&self, watch_id: &str) -> Result<(), Error> {
        let mut saved = self.saved.lock().await;
        let record = {
            let mut inner = self.inner();
            inner.unsaved.remove(watch_id);
            inner
                .watches
                .get(watch_id)
                .map_or(Value::Null, |w| json!(w))
        };
        let before = saved.get(watch_id).cloned().unwrap_or_default();
        if before == record {
            return Ok(());
        }
        if let Err(error) = self.store.put(watch_id, &before, &record).await {
            self.inner().unsaved.insert(watch_id.to_string());
            return Err(error);
        }
        match record {
            Value::Null => saved.remove(watch_id),
            record => saved.insert(watch_id.to_string(), record),
        };
        Ok(())
    }
}

/// Passes on to `next` what the listeners announce, and tells the watches that
/// something arrived: they read the folder at once instead of at their next
/// turn.
pub struct Arrivals {
    pub next: Arc<dyn EventDispatcher>,
    pub watches: Arc<Watches>,
}

#[async_trait]
impl EventDispatcher for Arrivals {
    async fn dispatch(&self, event: Event) -> Delivery {
        self.watches.arrived(&event.account, &event.folder);
        self.next.dispatch(event).await
    }
    async fn observers_known(&self) {
        self.next.observers_known().await;
    }
    fn observed(&self) -> bool {
        self.next.observed()
    }
}
