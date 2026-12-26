//! A file that another worker handed on to be sent: it lies in the one storage bucket
//! the worker was started with (`--files-from`), and a call names it by its key, its
//! checksum and its size. Its note, in the object's metadata, says what it is called,
//! where it came from and which chat it is of. Nothing is sent but the bytes that have
//! that checksum.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use iii_sdk::{CallRequest, IIIClient};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::files::size;
use super::kinds::what;
use super::line::started;

/// The largest file that is sent this way: all of it is held in memory.
const MOST: u64 = 50 * 1024 * 1024;
/// Storage answers at most 10 MiB at once.
const PIECE: u64 = 8 * 1024 * 1024;
/// A file up to this is read whole for its line. Of a larger one its two ends are: the
/// first bytes say what it is, and an archive lists what is in it at its end.
const SMALL: u64 = 1024 * 1024;
const START: u64 = 64 * 1024;
const END: u64 = 256 * 1024;
const TIMEOUT_MS: u64 = 30_000;

/// The metadata entry of an object that holds its note.
const NOTE: &str = "outgoing";
/// The worker that makes an agent's calls, and what it writes in their metadata.
const HARNESS: &str = "harness";
const SESSION: &str = "__harness_session";

pub type Answer = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;
/// A call of one of storage's functions.
pub type Ask = Arc<dyn Fn(&'static str, Value) -> Answer + Send + Sync>;

/// A file that `outgoing::put` answered, unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
pub struct FileRef {
    pub key: String,
    /// SHA-256 of the whole file, in lowercase hex.
    pub sha256: String,
    /// In bytes.
    pub size: u64,
}

/// What stands beside a file. More fields may come without another `v`.
#[derive(Debug, Deserialize)]
struct Note {
    v: u32,
    chat: String,
    filename: String,
    size: u64,
    sha256: String,
    source: Source,
    at: String,
    page: Option<String>,
}

impl Note {
    fn read(entry: &str) -> Option<Self> {
        let text = URL_SAFE_NO_PAD.decode(entry).ok()?;
        serde_json::from_slice(&text).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Attachment,
    Screenshot,
    Download,
}

/// What a line says of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Its kind and its size.
    pub about: String,
    pub source: Source,
    /// When it was attached, taken or downloaded.
    pub at: String,
    /// Host and path of the page it shows or came from. Only an attachment has none.
    pub page: Option<String>,
    /// Whether the file's name says the page's host already, and the time.
    pub name_says: (bool, bool),
}

impl Seen {
    /// `attached …`, `a picture of …, …, not shown here` or `downloaded from …, …`. The
    /// short form leaves out what the file's name and its kind say.
    pub fn origin(&self, brief: bool) -> String {
        let page = self.page.as_deref().unwrap_or_default();
        // The host is whole in any case: its start can read as another one.
        let host = host_of(page).chars().count();
        let path = if brief { 4 } else { 27 };
        let page = match brief && self.name_says.0 {
            true => "that page".into(),
            false => started(page, host + path).0,
        };
        let at = match brief && self.name_says.1 {
            true => String::new(),
            false => format!(", {}", self.at),
        };
        match self.source {
            Source::Attachment => format!("attached {}", self.at),
            Source::Screenshot => {
                let what = if brief { "of" } else { "a picture of" };
                format!("{what} {page}{at}, not shown here")
            }
            Source::Download => format!("downloaded from {page}{at}"),
        }
    }
}

fn host_of(page: &str) -> &str {
    page.split('/').next().unwrap_or_default()
}

/// Why a file isn't sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    NoBucket,
    NotHandedOn,
    TooLarge,
    Gone,
    OtherFile,
    OtherChat,
    Swapped,
    /// Storage doesn't answer, or not with a file: it may the next time.
    Away,
}

impl Why {
    /// For whoever made the call. Storage's own words stay here: they name the bucket.
    pub fn words(self) -> &'static str {
        match self {
            Self::NoBucket => {
                "This worker was started without a place for such files: give content or content_base64."
            }
            Self::NotHandedOn => {
                "This isn't a file from outgoing::put. Call that first and pass on its answer unchanged."
            }
            Self::TooLarge => "The file is larger than 50 MB, and no larger one is sent.",
            Self::Gone => {
                "The file is gone. Files stay about a day, or until they were sent. Call outgoing::put again."
            }
            Self::OtherFile => {
                "The call doesn't match the file. Pass on the answer of outgoing::put unchanged, filename included."
            }
            Self::OtherChat => "This file belongs to another chat, so it can't be sent from here.",
            Self::Swapped => {
                "The file was changed after it was handed on. Call outgoing::put again."
            }
            Self::Away => "The files can't be reached right now. Make the same call again later.",
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_hex(text: &str) -> bool {
    text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

impl FileRef {
    /// Why no file can be this one, before anybody is asked about it.
    pub fn refused(&self) -> Option<Why> {
        if self.chat().is_none() || self.sha256.len() != 64 || !is_hex(&self.sha256) {
            return Some(Why::NotHandedOn);
        }
        (self.size > MOST).then_some(Why::TooLarge)
    }

    /// The chat in `chats/<its digest>/<uuid>`.
    fn chat(&self) -> Option<&str> {
        let (chat, id) = self.key.strip_prefix("chats/")?.split_once('/')?;
        let parts: Vec<_> = id.split('-').collect();
        let is_id = parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
            && parts.iter().all(|part| is_hex(part));
        (chat.len() == 64 && is_hex(chat) && is_id).then_some(chat)
    }

    /// Whether the call comes from the chat the file is of, by what the harness says of
    /// the call. That only ever refuses: it stands in for nobody's yes.
    pub fn is_of_this_chat(&self) -> Result<(), Why> {
        let call = iii_sdk::current_invocation();
        let session = call.and_then(|call| {
            let by = call.caller?.worker_name?;
            let session = call.metadata?[SESSION].as_str()?.to_string();
            (by == HARNESS && !session.is_empty()).then_some(session)
        });
        let chat = session.map(|session| hex(session.as_bytes()));
        match chat.is_some() && chat.as_deref() == self.chat() {
            true => Ok(()),
            false => Err(Why::OtherChat),
        }
    }
}

/// `2026-12-26T13:05:09.120Z` as `2026-12-26 13:05 UTC`.
fn minute(at: &str) -> Option<String> {
    let form = "0000-00-00T00:00:00";
    let start = at.get(..form.len())?;
    let fits = start.bytes().zip(form.bytes()).all(|(c, form)| match form {
        b'0' => c.is_ascii_digit(),
        form => c == form,
    });
    let rest = at[form.len()..].strip_suffix('Z')?;
    let is_part = |c: char| c == '.' || c.is_ascii_digit();
    (fits && rest.chars().all(is_part)).then(|| format!("{} {} UTC", &at[..10], &at[11..16]))
}

/// A file by its checksum, and the name a call gives it.
type Named = (FileRef, String);

/// When more files than this are remembered, they are looked at anew.
const KEPT: usize = 1_000;

/// The bucket that files are handed on in, and what is known of files from before. That
/// is only for a line that has no time to ask: a call looks again before it sends.
pub struct Files {
    bucket: String,
    ask: Ask,
    seen: Mutex<HashMap<Named, Seen>>,
    /// What a file is by all of its bytes.
    kinds: Mutex<HashMap<Named, String>>,
}

fn keep<T>(all: &Mutex<HashMap<Named, T>>, file: &FileRef, filename: &str, value: T) {
    let mut all = all.lock().unwrap_or_else(|broken| broken.into_inner());
    if all.len() >= KEPT {
        all.clear();
    }
    all.insert((file.clone(), filename.to_string()), value);
}

fn kept<T: Clone>(all: &Mutex<HashMap<Named, T>>, file: &FileRef, filename: &str) -> Option<T> {
    let all = all.lock().unwrap_or_else(|broken| broken.into_inner());
    all.get(&(file.clone(), filename.to_string())).cloned()
}

impl Files {
    pub fn new(bucket: String, ask: Ask) -> Self {
        Self {
            bucket,
            ask,
            seen: Mutex::default(),
            kinds: Mutex::default(),
        }
    }

    /// The same over the engine.
    pub fn on(iii: IIIClient, bucket: String) -> Self {
        let ask: Ask = Arc::new(move |id, payload| {
            let iii = iii.clone();
            Box::pin(async move {
                let request = CallRequest {
                    function_id: id.into(),
                    payload,
                    action: None,
                    timeout_ms: Some(TIMEOUT_MS),
                };
                let answer = iii.call(request).await;
                answer.map_err(|error| error.to_string())
            })
        });
        Self::new(bucket, ask)
    }

    async fn ask(&self, id: &'static str, file: &FileRef, more: Value) -> Result<Value, Why> {
        let mut payload = json!({ "bucket": self.bucket, "key": file.key });
        if let (Some(all), Value::Object(more)) = (payload.as_object_mut(), more) {
            all.extend(more);
        }
        let answer = (self.ask)(id, payload).await;
        answer.map_err(|error| {
            // Its code stands in the words of the error.
            let is = |code: &str| error.contains(code);
            if is("OBJECT_NOT_FOUND") {
                return Why::Gone;
            }
            // The object ends before the file does.
            if is("INVALID_RANGE") {
                return Why::Swapped;
            }
            tracing::debug!(function = id, "storage gave no file");
            Why::Away
        })
    }

    /// The note, once it says the same as the call.
    async fn note(&self, file: &FileRef, filename: &str) -> Result<(Note, String), Why> {
        let head = self.ask("storage::headObject", file, Value::Null).await?;
        let note = head["metadata"][NOTE].as_str().and_then(Note::read);
        // Nobody could say of which page it is.
        let is_whole = |note: &Note| {
            let has_page = note
                .page
                .as_ref()
                .is_some_and(|page| !page.trim().is_empty());
            note.source == Source::Attachment || has_page
        };
        let note =
            note.filter(|note| note.v == 1 && Some(&*note.chat) == file.chat() && is_whole(note));
        let note = note.ok_or(Why::NotHandedOn)?;
        let at = minute(&note.at).ok_or(Why::NotHandedOn)?;
        let is_it =
            note.sha256 == file.sha256 && note.size == file.size && note.filename == filename;
        match is_it {
            true => Ok((note, at)),
            false => Err(Why::OtherFile),
        }
    }

    async fn piece(&self, file: &FileRef, offset: u64, length: u64) -> Result<Vec<u8>, Why> {
        let range = json!({ "offset": offset, "length": length });
        let answer = self.ask("storage::getObject", file, range).await?;
        let body = answer["body_base64"].as_str().ok_or(Why::Away)?;
        STANDARD.decode(body).map_err(|_| Why::Away)
    }

    /// All of the file, if it is the one the call names.
    async fn whole(&self, file: &FileRef) -> Result<Vec<u8>, Why> {
        let mut bytes = Vec::with_capacity(usize::try_from(file.size).unwrap_or_default());
        while (bytes.len() as u64) < file.size {
            let piece = self.piece(file, bytes.len() as u64, PIECE).await?;
            bytes.extend_from_slice(&piece);
            if piece.is_empty() || bytes.len() as u64 > file.size {
                return Err(Why::Swapped);
            }
        }
        match hex(&bytes) == file.sha256 {
            true => Ok(bytes),
            false => Err(Why::Swapped),
        }
    }

    /// Enough of a file to say what it is.
    async fn sample(&self, file: &FileRef) -> Result<Vec<u8>, Why> {
        if file.size <= SMALL {
            return self.whole(file).await;
        }
        let ends = (
            self.piece(file, 0, START),
            self.piece(file, file.size - END, END),
        );
        let (start, end) = tokio::join!(ends.0, ends.1);
        let (mut start, end) = (start?, end?);
        if (start.len() as u64, end.len() as u64) != (START, END) {
            return Err(Why::Swapped);
        }
        // A letter that a cut went through is no sign of anything.
        if let Err(error) = std::str::from_utf8(&start)
            && error.error_len().is_none()
        {
            start.truncate(error.valid_up_to());
        }
        let is_rest = |byte: &&u8| (0x80..0xc0).contains(*byte);
        let cut = end.iter().take(3).take_while(is_rest).count();
        start.extend_from_slice(&end[cut..]);
        Ok(start)
    }

    /// What a line says of the file.
    pub async fn look(&self, file: &FileRef, filename: &str) -> Result<Seen, Why> {
        let (note, bytes) = tokio::join!(self.note(file, filename), self.sample(file));
        let ((note, at), bytes) = (note?, bytes?);
        // The two ends of a large file can say something else than all of it.
        let kind = kept(&self.kinds, file, filename);
        let host = note.page.as_deref().map(host_of).unwrap_or_default();
        let time = note.at[..19].replace(':', "-");
        let seen = Seen {
            about: kind.unwrap_or_else(|| about(filename, &bytes, file)),
            source: note.source,
            at,
            name_says: (
                !host.is_empty() && filename.starts_with(&format!("{host} ")),
                filename.contains(&time),
            ),
            page: note.page,
        };
        keep(&self.seen, file, filename, seen.clone());
        Ok(seen)
    }

    /// What it was when somebody looked before.
    pub fn known(&self, file: &FileRef, filename: &str) -> Option<Seen> {
        kept(&self.seen, file, filename)
    }

    /// The bytes to send, and what they are.
    pub async fn read(&self, file: &FileRef, filename: &str) -> Result<(Vec<u8>, String), Why> {
        self.note(file, filename).await?;
        let bytes = self.whole(file).await?;
        let about = about(filename, &bytes, file);
        keep(&self.kinds, file, filename, about.clone());
        Ok((bytes, about))
    }

    /// Slack has it. A file that stays all the same goes with the others after a day.
    pub async fn delete(&self, file: &FileRef) {
        let _ = self.ask("storage::deleteObject", file, Value::Null).await;
    }
}

fn about(filename: &str, bytes: &[u8], file: &FileRef) -> String {
    let long = usize::try_from(file.size).unwrap_or(usize::MAX);
    what(filename, bytes, &size(long), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_key_of_the_form_is_looked_for() {
        let chat = "a".repeat(64);
        let file = |key: String| FileRef {
            key,
            sha256: "0".repeat(64),
            size: 5,
        };
        let id = "0b9f7f0e-3f0c-4a55-9d3e-1c1d2f3a4b5c";
        assert_eq!(file(format!("chats/{chat}/{id}")).refused(), None);
        for key in [
            String::new(),
            format!("chats/{chat}"),
            format!("chats/{chat}/{id}/x"),
            format!("chats/{chat}/../{id}"),
            format!("/chats/{chat}/{id}"),
            format!("chats/{}/{id}", "A".repeat(64)),
            format!("chats/{}/{id}", "a".repeat(63)),
            format!("chats/{chat}/{}", id.replace('-', "")),
            format!("other/{chat}/{id}"),
        ] {
            assert_eq!(file(key.clone()).refused(), Some(Why::NotHandedOn), "{key}");
        }
        let mut large = file(format!("chats/{chat}/{id}"));
        large.size = MOST + 1;
        assert_eq!(large.refused(), Some(Why::TooLarge));
        large.sha256 = "x".into();
        assert_eq!(large.refused(), Some(Why::NotHandedOn));
    }

    /// As `outgoing` writes them: an entry a line.
    #[test]
    fn the_notes_of_the_worker_that_hands_files_on_are_read() {
        let notes = include_str!("../../tests/golden/handed-notes.txt");
        let notes = notes.lines().map(|entry| Note::read(entry).unwrap());
        let notes: Vec<_> = notes
            .map(|note| {
                assert_eq!((note.v, note.chat), (1, hex(b"s_1")));
                assert_eq!(minute(&note.at).as_deref(), Some("2026-12-26 13:05 UTC"));
                (note.source, note.filename, note.size, note.page)
            })
            .collect();
        let plan = "Übersicht „Plan“ 計画.pdf".to_string();
        assert_eq!(notes[0], (Source::Attachment, plan, 10, None));
        let (source, name, size, page) = &notes[1];
        assert_eq!((*source, *size), (Source::Screenshot, 9));
        assert_eq!(name, "example.org 2026-12-26T13-05-09Z.jpg");
        assert_eq!(page.as_deref(), Some("example.org/plan"));
        let (source, _, _, page) = &notes[2];
        assert_eq!(*source, Source::Download);
        let page = page.as_deref().unwrap();
        assert!(page.starts_with("files.example.org/pp") && page.ends_with("p…"));
        assert_eq!(notes.len(), 3);
    }

    #[test]
    fn a_time_is_said_to_the_minute_or_there_is_none() {
        for at in ["2026-12-26T13:05:09.120Z", "2026-12-26T13:05:09Z"] {
            assert_eq!(minute(at).as_deref(), Some("2026-12-26 13:05 UTC"));
        }
        for at in [
            "",
            "yesterday",
            "2026-12-26",
            "2026-12-26T13:05:09",
            "2026-12-26T13:05:09+01:00",
            "2026-12-26 13:05:09Z",
            "2026-12-26T13:05:09 or soZ",
            "2026-12-26T1é:05:09Z",
        ] {
            assert_eq!(minute(at), None, "{at}");
        }
    }

    #[test]
    fn where_a_file_is_from_has_its_host_whole() {
        let seen = |source, page: Option<&str>, name_says| Seen {
            about: String::new(),
            source,
            at: "at".into(),
            page: page.map(str::to_string),
            name_says,
        };
        let page = "accounts.example.com.evil.test/a/very/long/path/to/some/page";
        let none = (false, false);
        let picture = seen(Source::Screenshot, Some(page), none);
        assert_eq!(
            picture.origin(false),
            r#"a picture of "accounts.example.com.evil.test/a/very/long/path/to/som…", at, not shown here"#
        );
        assert_eq!(
            picture.origin(true),
            r#"of "accounts.example.com.evil.test/…", at, not shown here"#
        );
        // Only the short form leaves out what stands in the name beside it.
        let picture = seen(Source::Screenshot, Some("example.org/plan"), (true, true));
        assert_eq!(
            picture.origin(false),
            r#"a picture of "example.org/plan", at, not shown here"#
        );
        assert_eq!(picture.origin(true), "of that page, not shown here");
        let from = seen(Source::Download, Some("example.com/plan.pdf"), none);
        assert_eq!(
            from.origin(false),
            r#"downloaded from "example.com/plan.pdf", at"#
        );
        let attached = seen(Source::Attachment, None, (false, true));
        assert_eq!(attached.origin(true), "attached at");
    }
}
