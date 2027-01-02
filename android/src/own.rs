//! What an agent may use. With `own_only_minutes` only the emulator its own chat
//! opened, and none in which somebody signed in to an account: what is in there is
//! a person's then, until the device is wiped. Never one a person named in
//! `persons_devices`. A person at the page is asked nothing here.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iii_device_control::{Act, Chat, Opened};
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::emulators::{Device, Emulators};

/// Says what a yes to opening a device covers, for the person who is asked. A
/// gate that reads `approval_describe` in a function's metadata shows it.
pub const DESCRIBE: &str = "android::open::describe";

const PERSONS: &str = "this device is a person's alone: no agent uses it";
const SIGNED_IN: &str = "somebody signed in to an account on this device, or Android doesn't say \
whether. It is a person's alone until they wipe it";

const OLDER: &str = "there is no such picture or recording from the time since this chat opened \
the device";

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

/// A disk may take `pixel_7` for `Pixel_7`, so this does too.
fn is_a_persons(e: &Emulators, udid: &str) -> bool {
    let config = e.config.load();
    let mut named = config.persons_devices.iter();
    named.any(|d| d.trim().eq_ignore_ascii_case(udid))
}

fn not_a_persons(e: &Emulators, udid: &str) -> Result<(), String> {
    let named = is_a_persons(e, udid);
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

/// Refuse `session` a picture or a recording of a device it may not use, and one
/// that was made before its chat opened the device: another chat's or a person's.
pub async fn may_read(
    e: &Arc<Emulators>,
    name: &str,
    session: Option<String>,
) -> Result<(), String> {
    let Some(session) = session else {
        return Ok(());
    };
    let (udid, _) = name.split_once('/').unwrap_or_default();
    may_use(e, udid, Some(session.clone())).await?;
    if own_only(e).is_none() {
        return Ok(());
    }
    let chat = e.chats.of(session).await;
    let since = e.opened.since_ms(&Emulators::key(udid), &chat);
    let made = e.media().info(name).map(|media| media.created_ms);
    match (made, since) {
        (Some(made), Some(since)) if made >= since => Ok(()),
        _ => Err(OLDER.into()),
    }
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
    let after = own_only(e).unwrap_or_default();
    e.opened.note(&Emulators::key(udid), act.chat(), after);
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

/// The call a person is asked about. Nothing in it is taken for granted.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Held {
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Said {
    pub summary: String,
}

/// A device's name as one short line, in letters, digits and plain signs: nothing
/// that can't be seen or turns the direction of the words around it.
fn shown(name: &str) -> String {
    // Letters by their kind, and blank all the same.
    const FILLERS: [char; 4] = ['\u{115f}', '\u{1160}', '\u{3164}', '\u{ffa0}'];
    let is_seen = |c: &char| {
        c.is_ascii_graphic() || c.is_whitespace() || c.is_alphanumeric() && !FILLERS.contains(c)
    };
    let seen: String = name.chars().filter(is_seen).collect();
    let words: Vec<&str> = seen.split_whitespace().collect();
    words.join(" ").chars().take(60).collect()
}

fn describe(e: &Emulators, held: &Held) -> String {
    let udid = held.arguments["udid"].as_str().unwrap_or_default();
    let Ok(device) = e.device(udid) else {
        return "Open an Android emulator that isn't there: this will be refused.".into();
    };
    let name = shown(&device.name);
    if is_a_persons(e, udid) {
        return format!("'{name}' is a device no agent uses: this will be refused.");
    }
    match own_only(e).map(|after| after.as_secs() / 60) {
        Some(minutes) => format!(
            "Open the Android emulator '{name}'. This chat may see and use it until it's closed, \
             or until it did nothing there for {minutes} min."
        ),
        None => format!("Open the Android emulator '{name}'. Any chat may use it then."),
    }
}

pub fn register_describe(iii: &IIIClient, emulators: &Arc<Emulators>) {
    let emulators = emulators.clone();
    iii.register_function(
        DESCRIBE,
        RegisterFunction::new(move |held: Held| {
            let summary = describe(&emulators, &held);
            Ok::<_, Error>(Said { summary })
        })
        .description("Internal: says in one line what a yes to android::open or android::devices::boot covers, for the person who is asked. Starts nothing.")
        .metadata(json!({ "title": "Describe a start", "internal": true, "read_only": true })),
    );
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
