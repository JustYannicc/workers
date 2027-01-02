//! Which chat opened a device, for a worker that lets an agent use only what its
//! own chat opened. Opening can then be the one thing a person is asked about:
//! their yes covers what that chat does there, and no other chat.
//!
//! It keeps chats apart, not programs on this machine: a call that no chat makes
//! is a person's here as everywhere else in this crate. Nothing of it is kept over
//! a restart, so a chat asks again then.

use std::collections::HashMap;
use std::sync::{Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;

use crate::chat::Chat;
use crate::now_ms;

const NOT_YOURS: &str = "this chat didn't open this device, or did nothing there for so long that \
it counts as closed. Open it first, with this worker's `open`";
const WHOSE: &str = "it couldn't be looked up which chat makes this call, and a device is used only \
by the chat that opened it. Try again in a minute";

struct By {
    chat: String,
    since_ms: i64,
    last: Instant,
    last_ms: i64,
}

impl By {
    /// By both clocks: [`Instant`] stands still while the machine sleeps.
    fn is_over(&self, after: Duration) -> bool {
        self.last.elapsed() >= after || now_ms() - self.last_ms >= after.as_millis() as i64
    }
}

/// The chat that opened each device last, by the key of [`crate::Controls`].
#[derive(Default)]
pub struct Opened {
    by: StdMutex<HashMap<String, By>>,
}

impl Opened {
    fn by(&self) -> MutexGuard<'_, HashMap<String, By>> {
        self.by.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Refuse a chat that couldn't be told from others, before it opens anything.
    pub fn may_open(chat: Option<&Chat>) -> Result<(), String> {
        match chat {
            Some(chat) if !chat.certain => Err(WHOSE.into()),
            _ => Ok(()),
        }
    }

    /// The device is open, and `chat` opened it. A person's start gives it to no
    /// chat, and takes it from none. The chat that has it already and did something
    /// there since less than `after` goes on having it since its first time.
    pub fn note(&self, key: &str, chat: Option<&Chat>, after: Duration) {
        let Some(chat) = chat.filter(|chat| chat.certain) else {
            return;
        };
        let mut all = self.by();
        let goes_on = all
            .get(key)
            .filter(|by| by.chat == chat.id && !by.is_over(after));
        let by = By {
            chat: chat.id.clone(),
            since_ms: goes_on.map_or_else(now_ms, |by| by.since_ms),
            last: Instant::now(),
            last_ms: now_ms(),
        };
        all.insert(key.to_string(), by);
    }

    /// Since when `chat` has the device. What was made there before is not its own.
    pub fn since_ms(&self, key: &str, chat: &Chat) -> Option<i64> {
        let all = self.by();
        all.get(key)
            .filter(|by| chat.certain && by.chat == chat.id)
            .map(|by| by.since_ms)
    }

    /// Refuse every chat but the one that opened the device and did something there
    /// since less than `after`.
    pub fn may_use(&self, key: &str, chat: Option<&Chat>, after: Duration) -> Result<(), String> {
        let Some(chat) = chat else { return Ok(()) };
        Self::may_open(Some(chat))?;
        let mut all = self.by();
        let by = all.get_mut(key).filter(|by| by.chat == chat.id);
        let by = by
            .filter(|by| !by.is_over(after))
            .ok_or_else(|| NOT_YOURS.to_string())?;
        (by.last, by.last_ms) = (Instant::now(), now_ms());
        Ok(())
    }

    /// The device is off or gone.
    pub fn forget(&self, key: &str) {
        self.by().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "default/Pixel_7";
    const HOUR: Duration = Duration::from_secs(3_600);

    fn chat(id: &str) -> Chat {
        Chat {
            id: id.into(),
            name: None,
            certain: true,
        }
    }

    #[test]
    fn only_the_chat_that_opened_it_uses_it() {
        let opened = Opened::default();
        let (a, b) = (chat("a"), chat("b"));
        assert!(opened.may_use(KEY, Some(&a), HOUR).is_err(), "not open yet");
        opened.note(KEY, Some(&a), HOUR);
        assert!(opened.may_use(KEY, Some(&a), HOUR).is_ok());
        assert!(opened.may_use(KEY, Some(&b), HOUR).is_err());
        assert!(opened.may_use("default/Pixel_8", Some(&a), HOUR).is_err());
        // Opened again by another chat, it is that one's.
        opened.note(KEY, Some(&b), HOUR);
        assert!(opened.may_use(KEY, Some(&b), HOUR).is_ok());
        assert!(opened.may_use(KEY, Some(&a), HOUR).is_err());
    }

    #[test]
    fn a_person_is_never_refused_and_gives_it_to_no_chat() {
        let opened = Opened::default();
        opened.note(KEY, None, HOUR);
        assert!(opened.may_use(KEY, None, HOUR).is_ok());
        assert!(opened.may_use(KEY, Some(&chat("a")), HOUR).is_err());
        opened.note(KEY, Some(&chat("a")), HOUR);
        opened.note(KEY, None, HOUR);
        assert!(opened.may_use(KEY, Some(&chat("a")), HOUR).is_ok());
    }

    #[test]
    fn a_chat_that_is_not_known_neither_opens_nor_uses() {
        let opened = Opened::default();
        // The same id, but nobody could say whether it is part of another chat.
        let unknown = Chat::unknown("a".into());
        assert!(Opened::may_open(Some(&unknown)).is_err());
        opened.note(KEY, Some(&unknown), HOUR);
        assert!(opened.may_use(KEY, Some(&chat("a")), HOUR).is_err());
        opened.note(KEY, Some(&chat("a")), HOUR);
        assert!(opened.may_use(KEY, Some(&unknown), HOUR).is_err());
        assert!(Opened::may_open(Some(&chat("a"))).is_ok() && Opened::may_open(None).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn it_ends_with_the_device_and_after_a_time_without_use() {
        let opened = Opened::default();
        let a = chat("a");
        opened.note(KEY, Some(&a), HOUR);
        for _ in 0..3 {
            tokio::time::advance(HOUR - Duration::from_secs(1)).await;
            assert!(opened.may_use(KEY, Some(&a), HOUR).is_ok(), "used in time");
        }
        tokio::time::advance(HOUR).await;
        assert!(opened.may_use(KEY, Some(&a), HOUR).is_err());
        opened.note(KEY, Some(&a), HOUR);
        opened.forget(KEY);
        assert!(opened.may_use(KEY, Some(&a), HOUR).is_err());
    }

    #[test]
    fn it_is_a_chats_since_it_opened_it_first() {
        let opened = Opened::default();
        let (a, b) = (chat("a"), chat("b"));
        let back = |ms: i64| {
            let mut all = opened.by();
            let by = all.get_mut(KEY).unwrap();
            by.since_ms -= ms;
            by.since_ms
        };
        opened.note(KEY, Some(&a), HOUR);
        let first = back(60_000);
        opened.note(KEY, Some(&a), HOUR);
        assert_eq!(
            opened.since_ms(KEY, &a),
            Some(first),
            "the same time goes on"
        );
        assert_eq!(opened.since_ms(KEY, &b), None);
        // It was over in between, and others may have used the device.
        opened.by().get_mut(KEY).unwrap().last_ms -= HOUR.as_millis() as i64;
        opened.note(KEY, Some(&a), HOUR);
        assert!(opened.since_ms(KEY, &a).unwrap() > first);
        back(60_000);
        opened.note(KEY, Some(&b), HOUR);
        opened.note(KEY, Some(&a), HOUR);
        assert!(
            opened.since_ms(KEY, &a).unwrap() > first,
            "another chat had it"
        );
    }

    #[test]
    fn a_night_asleep_closes_it() {
        let opened = Opened::default();
        opened.note(KEY, Some(&chat("a")), HOUR);
        opened.by().get_mut(KEY).unwrap().last_ms -= HOUR.as_millis() as i64;
        assert!(opened.may_use(KEY, Some(&chat("a")), HOUR).is_err());
    }
}
