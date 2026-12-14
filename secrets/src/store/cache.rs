//! Values a worker keeps, as read once, by the worker and its reference.
//!
//! A worker never reuses a reference and never writes over an item (the
//! backend contract), so what was read for a reference stays that item's value
//! for as long as anything points at it. A rotation or a delete points the
//! record elsewhere; the old entry is then forgotten when its item is dropped,
//! or pushed out by newer ones. So a resolve asks the worker once per item,
//! not once per call: a backend with a request limit (1Password allows an
//! Individual or Families account 1,000 requests a day) is not spent by every
//! model request, and a value already read still resolves while the backend
//! is down. Values live only in this process's memory, zeroized when dropped.
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use crate::secret::SecretString;
use crate::vault::RemoteValue;

/// How many values are kept; the oldest goes first.
pub(super) const CAPACITY: usize = 512;

type Key = (String, String);

#[derive(Default)]
pub(super) struct ValueCache {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    values: HashMap<Key, SecretString>,
    order: VecDeque<Key>,
}

fn key(remote: &RemoteValue) -> Key {
    (remote.worker.clone(), remote.reference.clone())
}

impl ValueCache {
    pub(super) fn get(&self, remote: &RemoteValue) -> Option<SecretString> {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        inner.values.get(&key(remote)).cloned()
    }

    pub(super) fn put(&self, remote: &RemoteValue, value: &SecretString) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let key = key(remote);
        if inner.values.insert(key.clone(), value.clone()).is_none() {
            inner.order.push_back(key);
        }
        while inner.values.len() > CAPACITY {
            match inner.order.pop_front() {
                Some(oldest) => {
                    inner.values.remove(&oldest);
                }
                None => break,
            }
        }
    }

    pub(super) fn forget(&self, remote: &RemoteValue) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let key = key(remote);
        if inner.values.remove(&key).is_some() {
            inner.order.retain(|kept| kept != &key);
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.inner.lock().unwrap().values.len()
    }

    /// Forget every value, so the next read asks the worker (tests).
    #[cfg(test)]
    pub(super) fn clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.values.clear();
        inner.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(reference: &str) -> RemoteValue {
        RemoteValue {
            worker: "w".into(),
            reference: reference.into(),
        }
    }

    #[test]
    fn values_are_kept_by_reference_bounded_and_forgotten() {
        let cache = ValueCache::default();
        cache.put(&at("a"), &"x-one-0000000000".into());
        assert_eq!(cache.get(&at("a")).unwrap().expose(), "x-one-0000000000");
        assert!(cache.get(&at("b")).is_none());
        cache.forget(&at("a"));
        assert!(cache.get(&at("a")).is_none());
        for n in 0..CAPACITY + 10 {
            cache.put(&at(&n.to_string()), &"x-many-000000000".into());
        }
        assert_eq!(cache.len(), CAPACITY);
        assert!(cache.get(&at("0")).is_none(), "the oldest went first");
        assert!(cache.get(&at(&(CAPACITY + 9).to_string())).is_some());
    }
}
