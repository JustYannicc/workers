//! What an agent may use. With `own_only_minutes` only the emulator its own chat
//! opened, and none in which somebody signed in to an account: what is in there is
//! a person's then, until the device is wiped. Never one a person named in
//! `persons_devices`. A person at the page is asked nothing here.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iii_device_control::{Act, Chat, Opened};

use crate::emulators::{Device, Emulators};

const PERSONS: &str = "this device is a person's alone: no agent uses it";
const SIGNED_IN: &str = "somebody signed in to an account on this device, or Android doesn't say \
whether. It is a person's alone until they wipe it";

/// How many accounts each user of the device has, never their names, and the
/// number Android gave the device when it was set up: another one after a wipe.
const ASK: &str = "dumpsys account 2>/dev/null </dev/null | grep -oE '^ *Accounts: [0-9]+'; \
     echo \"id=$(settings get secure android_id 2>/dev/null </dev/null)\"";

/// The accounts on the device and its number, when Android says both.
fn read(out: &str) -> Option<(u64, &str)> {
    let lines = || out.lines().map(str::trim);
    let counts: Vec<u64> = lines()
        .filter_map(|line| line.strip_prefix("Accounts: "))
        .map(|count| count.parse().ok())
        .collect::<Option<_>>()?;
    let id = lines().find_map(|line| line.strip_prefix("id="))?;
    let is_one = id.len() >= 8 && id.chars().all(|c| c.is_ascii_hexdigit());
    (is_one && !counts.is_empty()).then(|| (counts.iter().sum(), id))
}

/// For how long a device is its chat's after the last use; `None` when every chat
/// may use each.
fn own_only(e: &Emulators) -> Option<Duration> {
    let minutes = e.config.load().own_only_minutes;
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

fn not_a_persons(e: &Emulators, udid: &str) -> Result<(), String> {
    let config = e.config.load();
    let named = config.persons_devices.iter().any(|d| d.trim() == udid);
    if named { Err(PERSONS.into()) } else { Ok(()) }
}

/// Refuse `session` what isn't its chat's own. It is what
/// [`iii_device_control::calling_session`] said before anything was awaited.
pub async fn may_use(
    e: &Arc<Emulators>,
    udid: &str,
    session: Option<String>,
) -> Result<(), String> {
    let Some(session) = session else {
        return Ok(());
    };
    if own_only(e).is_none() {
        return not_a_persons(e, udid);
    }
    let chat = e.chats.of(session).await;
    may_chat_use(e, udid, &chat).await
}

/// [`may_use`] for a chat that is known.
pub async fn may_chat_use(e: &Arc<Emulators>, udid: &str, chat: &Chat) -> Result<(), String> {
    not_a_persons(e, udid)?;
    let Some(after) = own_only(e) else {
        return Ok(());
    };
    e.opened.may_use(&Emulators::key(udid), Some(chat), after)?;
    nobody_signed_in(e, udid).await
}

/// Start the device for whoever began `act`. From then on it is their chat's.
pub async fn open(
    e: &Arc<Emulators>,
    udid: &str,
    (preview, anyway): (bool, bool),
    act: &Act,
) -> Result<Device, String> {
    let by_a_chat = act.chat().is_some();
    if by_a_chat {
        not_a_persons(e, udid)?;
        if own_only(e).is_some() {
            Opened::may_open(act.chat())?;
        }
    }
    let device = e.boot(udid, preview, anyway, act).await?;
    if by_a_chat && own_only(e).is_some() {
        nobody_signed_in(e, udid).await?;
        act.check()?;
    }
    e.opened.note(&Emulators::key(udid), act.chat());
    Ok(device)
}

/// Where it is written down that somebody signed in: an account that was removed
/// again leaves things behind.
fn mark(e: &Emulators, udid: &str) -> PathBuf {
    let marks = e.config.load().data_root().join("signed-in");
    marks.join(udid)
}

async fn nobody_signed_in(e: &Arc<Emulators>, udid: &str) -> Result<(), String> {
    let (adb, port) = e.reach(udid)?;
    let out = adb.quietly(port, ASK).await?;
    let (accounts, id) = read(&out).ok_or(SIGNED_IN)?;
    let mark = mark(e, udid);
    if accounts > 0 {
        let written = std::fs::create_dir_all(mark.parent().expect("a file in a folder"))
            .and_then(|()| std::fs::write(&mark, id));
        if let Err(error) = written {
            tracing::warn!(%error, device = udid, "could not write down that somebody signed in");
        }
        return Err(SIGNED_IN.into());
    }
    match std::fs::read_to_string(&mark) {
        Ok(marked) if marked.trim() == id => Err(SIGNED_IN.into()),
        // It was wiped since.
        Ok(_) => std::fs::remove_file(&mark).map_err(|_| SIGNED_IN.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(SIGNED_IN.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_android_says_of_accounts() {
        let none = "  Accounts: 0\nid=3f1c9a77d2e4b650\n";
        assert_eq!(read(none), Some((0, "3f1c9a77d2e4b650")));
        let two_users = "  Accounts: 0\r\n  Accounts: 2\r\nid=3f1c9a77d2e4b650\r\n";
        assert_eq!(read(two_users), Some((2, "3f1c9a77d2e4b650")));
        for unsure in [
            "",
            "id=3f1c9a77d2e4b650\n",
            "  Accounts: 0\n",
            "  Accounts: 0\nid=\n",
            "  Accounts: 0\nid=null\n",
            "  Accounts: 99999999999999999999999\nid=3f1c9a77d2e4b650\n",
        ] {
            assert_eq!(read(unsure), None, "{unsure:?}");
        }
    }
}
