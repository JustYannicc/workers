//! Only a full lock check can allow a picture. Events can stop it sooner.

use std::process::Stdio;
use std::time::Duration;

use iii_device_control::android::lock::{self, Lock};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::time::{Instant, sleep_until, timeout};

use super::pictures::Pictures;
use crate::adb::{Adb, serial};

pub(super) const LOCKED: &str = "locked: unlock the device to watch the video";
pub(super) const UNKNOWN: &str = "locked: Android did not confirm that the device is unlocked";
const EVENTS: &str = "logcat -b events -T 1 -s wm_set_keyguard_shown power_screen_state";
/// An answer that took longer says nothing of now.
const LIMIT: Duration = Duration::from_millis(800);
/// Twice within the time a picture may go out on one answer: a late one leaves
/// room for the next.
const EVERY: Duration = Duration::from_millis(600);
/// A device that has just started answers late now and then: on a real emulator up
/// to a second in the first minute, a tenth of that later. A start asks again for
/// so long, until an answer comes in time.
const START: Duration = Duration::from_secs(8);

pub(super) struct Guard {
    pub adb: Adb,
    pub port: u16,
}

/// The output comes from the device. Limit it before looking at any of it.
pub(super) async fn query(adb: &Adb, port: u16, line: &str) -> Result<String, String> {
    const REFUSED: &str = "Android did not answer";
    let mut child = adb
        .command(&["-s", &serial(port), "shell", line])
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| REFUSED)?;
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .ok_or(REFUSED)?
        .take(8193)
        .read_to_end(&mut out)
        .await
        .map_err(|_| REFUSED)?;
    if out.len() > 8192 || !child.wait().await.is_ok_and(|status| status.success()) {
        return Err(REFUSED.into());
    }
    String::from_utf8(out).map_err(|_| REFUSED.into())
}

impl Guard {
    /// What Android says; `None` when that took too long.
    async fn ask(&self) -> Option<Result<(), String>> {
        let out = timeout(LIMIT, query(&self.adb, self.port, lock::ASK)).await;
        Some(match out.ok()?.map(|out| lock::read(&out)) {
            Ok(Lock::Open) => Ok(()),
            Ok(Lock::Locked | Lock::Dark) => Err(LOCKED.into()),
            Ok(Lock::Unsure) | Err(_) => Err(UNKNOWN.into()),
        })
    }

    pub async fn open(&self) -> Result<(), String> {
        self.ask().await.unwrap_or_else(|| Err(UNKNOWN.into()))
    }

    /// [`Self::open`] before anything is shown, so there is time to ask again.
    pub async fn open_for_a_start(&self) -> Result<(), String> {
        let until = Instant::now() + START;
        loop {
            match self.ask().await {
                Some(answer) => return answer,
                None if Instant::now() < until => {}
                None => return Err(UNKNOWN.into()),
            }
        }
    }

    pub async fn watch(&self, pictures: &Pictures) -> Result<(), String> {
        loop {
            let next = Instant::now() + EVERY;
            match self.ask().await {
                Some(answer) => answer?,
                // No picture goes out once the last answer is too old, so until
                // then there is time to ask again.
                None if pictures.fresh() => continue,
                None => return Err(UNKNOWN.into()),
            }
            pictures.checked();
            sleep_until(next).await;
        }
    }

    pub async fn events(&self) -> Result<(), String> {
        let mut child = self
            .adb
            .command(&["-s", &serial(self.port), "shell", EVENTS])
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| UNKNOWN)?;
        let mut reader = BufReader::new(child.stdout.take().ok_or(UNKNOWN)?);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = (&mut reader)
                .take(4097)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| UNKNOWN)?;
            if n == 0 || n > 4096 {
                return Err(UNKNOWN.into());
            }
            if locked(std::str::from_utf8(&line).map_err(|_| UNKNOWN)?) {
                return Err(LOCKED.into());
            }
        }
    }
}

fn locked(line: &str) -> bool {
    let value = |position| {
        let (_, fields) = line.rsplit_once('[')?;
        fields.split([',', ']']).nth(position).map(str::trim)
    };
    if line.contains("wm_set_keyguard_shown") {
        value(1) != Some("0")
    } else {
        line.contains("power_screen_state") && value(0) != Some("1")
    }
}

#[test]
fn only_a_full_check_can_allow_a_picture() {
    assert!(locked("I wm_set_keyguard_shown: [0,1,0,1]"));
    assert!(locked("I power_screen_state: [0,3,0,0,0]"));
    assert!(locked("I wm_set_keyguard_shown: ?"));
    assert!(!locked("I wm_set_keyguard_shown: [0,0,0,1]"));
    assert!(!locked("I power_screen_state: [1,0,0,0,0]"));
}
