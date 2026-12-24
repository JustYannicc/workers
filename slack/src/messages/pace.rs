//! How often one Slack method may be asked in one workspace.
//!
//! Slack counts requests per method, workspace and app, and publishes two
//! limits for `conversations.history` and `conversations.replies`: 50 or more
//! a minute for an app made inside its own workspace or approved for the Slack
//! Marketplace, and 1 a minute with at most 15 messages for any other app
//! (<https://docs.slack.dev/apis/web-api/rate-limits/>). Nothing tells an app
//! which of the two it has, except the first refusal.

use std::time::{Duration, Instant};

/// 20 a minute: under half of the higher limit, so a chat that reads the same
/// workspace is not refused because of this worker.
const NORMAL: Duration = Duration::from_secs(3);
/// After a refusal. More than the minute of the lower limit, so there is room
/// for a chat to read what it was told about.
const SLOW: Duration = Duration::from_secs(90);
/// How long a refusal keeps the pace slow.
const SLOW_FOR: Duration = Duration::from_secs(3600);

#[derive(Debug, Default)]
pub struct Pace {
    next: Option<Instant>,
    slow_until: Option<Instant>,
}

impl Pace {
    pub fn ready(&self, now: Instant) -> bool {
        self.next.is_none_or(|next| now >= next)
    }

    pub fn asked(&mut self, now: Instant) {
        let slow = self.slow_until.is_some_and(|until| now < until);
        self.next = Some(now + if slow { SLOW } else { NORMAL });
    }

    /// Slack refused and said to wait `retry_after`.
    pub fn refused(&mut self, now: Instant, retry_after: Duration) {
        self.slow_until = Some(now + SLOW_FOR);
        self.next = Some(now + retry_after.max(SLOW));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn requests_keep_their_distance() {
        let (mut pace, now) = (Pace::default(), Instant::now());
        assert!(pace.ready(now));
        pace.asked(now);
        assert!(!pace.ready(now + 2 * SECOND));
        assert!(pace.ready(now + 3 * SECOND));
    }

    #[test]
    fn a_refusal_waits_as_long_as_slack_says_and_slows_down_for_an_hour() {
        let (mut pace, now) = (Pace::default(), Instant::now());
        pace.refused(now, 300 * SECOND);
        assert!(!pace.ready(now + 299 * SECOND));
        let again = now + 300 * SECOND;
        assert!(pace.ready(again));
        pace.asked(again);
        assert!(
            !pace.ready(again + 89 * SECOND),
            "at most one in 90 seconds"
        );
        assert!(pace.ready(again + 90 * SECOND));
        let later = now + 3601 * SECOND;
        pace.asked(later);
        assert!(pace.ready(later + 3 * SECOND));
    }

    #[test]
    fn a_short_retry_after_still_slows_down() {
        let (mut pace, now) = (Pace::default(), Instant::now());
        pace.refused(now, SECOND);
        assert!(!pace.ready(now + 60 * SECOND));
    }
}
