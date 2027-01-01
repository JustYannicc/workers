//! A call a person is asked about says what it does in one line, with names in
//! place of ids, and does that or nothing.
//!
//! A function names its describer in its metadata, as `approval_describe`. An
//! approval gate that reads it calls the describer with the arguments it holds,
//! and shows the line. The worker remembers what the line said. When the call
//! comes, it looks again, and sends nothing when the workspace, the
//! conversation, a person or a message is not what the line showed any more.
//!
//! One line is good for one call. The worker can't know which of several lines for
//! the same call was read, so the call has to agree with all of them. A call
//! without one runs as it always did, unless the worker was started with
//! `--only-described`.

mod calls;
mod content;
mod files;
pub mod handed;
mod kinds;
pub mod line;
mod links;
pub mod look;
mod messages;
mod places;
mod say;
pub mod words;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use schemars::r#gen::SchemaGenerator;
use schemars::schema::Schema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::time::{Instant, timeout_at};

pub use calls::{Asks, Request};
use handed::Why;
use line::{Line, started};
use look::{Facts, Names, Wants, look, look_at_file};
pub(crate) use messages::utc;
use say::Say;

use crate::clients::slack::{self, Credentials, Failed};
use crate::deps::Deps;
use crate::functions::Routed;
use crate::httpio::now_unix;

/// How long a line may take when the gate doesn't say how long it waits: some wait half
/// a second, their own lookups included. One that took longer may have come too late, so
/// it counts for nothing.
const WITHIN: Duration = Duration::from_millis(300);
/// How long it may take for a gate that says it waits that long. Slack alone needs about a
/// quarter of a second to answer.
const AT_MOST: Duration = Duration::from_secs(1);
/// How long a line is good for, and how many are.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const LINES: usize = 2_000;

/// The worker whose lines count, unless the start of the process names another one.
pub const GATE: &str = "approval-gate";
/// As many others who ask for lines as the log names.
const TOLD: usize = 10;
/// What the engine adds to a call.
const OF_THE_ENGINE: &str = "_caller_worker_id";
/// As long as a call waits for Slack to take requests again.
const SHORT: Duration = Duration::from_secs(5);

type Key = [u8; 32];

/// What a line said: the names in it, or why the call is refused.
type Said = Result<Facts, String>;

/// One line that was given.
#[derive(Debug, Clone)]
struct Given {
    number: u64,
    at: Instant,
    /// It may have come too late to be read: no call runs on it, and each has to
    /// agree with it, since a gate can wait longer than this worker counts on.
    late: bool,
    said: Said,
}

/// The lines that no call has used yet, by the call they are for.
#[derive(Default)]
struct Open {
    last: u64,
    lines: HashMap<Key, Vec<Given>>,
}

/// The line a call uses up, and the others that are open for it: any of them may be
/// the one that was read.
pub struct Used {
    key: Key,
    line: Given,
    others: Vec<Given>,
}

impl Used {
    /// What the lines said that this call may run on.
    fn shown(&self) -> impl Iterator<Item = &Facts> {
        let lines = std::iter::once(&self.line).chain(&self.others);
        lines.filter_map(|line| line.said.as_ref().ok())
    }
}

/// The lines that were given and not used yet, and the names that are known.
#[derive(Default)]
pub struct Lines {
    pub names: Names,
    open: Mutex<Open>,
    only_described: AtomicBool,
    gate: OnceLock<String>,
    heard: Mutex<Heard>,
}

/// Who asked for lines since the worker started.
#[derive(Debug, Clone)]
pub struct Heard {
    /// How many lines the gate asked for, late ones and refusals among them.
    pub counted: u64,
    /// When it asked for the last one, or the start: in seconds since 1970.
    pub since: i64,
    /// Who else asked before the gate did, as far as the log has their names.
    told: Vec<String>,
}

impl Default for Heard {
    fn default() -> Self {
        Self {
            counted: 0,
            since: now_unix(),
            told: Vec::new(),
        }
    }
}

/// The worker that makes the call being served, by the engine's word and not its own.
fn calling_worker() -> Option<String> {
    iii_sdk::current_invocation()?.caller?.worker_name
}

impl Lines {
    /// Only the lines that `worker` asks for count, in place of [`GATE`]'s.
    pub fn described_for(&self, worker: String) {
        let _ = self.gate.set(worker);
    }

    /// The worker whose lines count.
    pub fn gate(&self) -> &str {
        self.gate.get().map_or(GATE, String::as_str)
    }

    /// Whether a line for the call being served counts. Anybody else reads the same line,
    /// and leaves nothing behind that permits a call or stands in the way of one.
    fn counts(&self) -> bool {
        let worker = calling_worker();
        let counts = worker.as_deref() == Some(self.gate());
        let caller = worker.as_deref().unwrap_or("nobody the engine names");
        if self.hear(caller, counts) {
            tracing::warn!(
                caller,
                counts = self.gate(),
                "a call was described for a worker whose lines don't count, and none was yet for the one whose do; if the caller is the approval gate, name it with --described-for"
            );
        }
        counts
    }

    /// Whether the log should say that `caller` asked: each name once, up to [`TOLD`] of
    /// them, and only while no line has counted.
    fn hear(&self, caller: &str, counts: bool) -> bool {
        let mut heard = self
            .heard
            .lock()
            .unwrap_or_else(|broken| broken.into_inner());
        if counts {
            heard.counted += 1;
            heard.since = now_unix();
        }
        let is_new = heard.told.len() < TOLD && heard.told.iter().all(|told| told != caller);
        let tell = heard.counted == 0 && is_new;
        if tell {
            heard.told.push(caller.to_string());
        }
        tell
    }

    pub fn heard(&self) -> Heard {
        let heard = self.heard.lock();
        heard.unwrap_or_else(|broken| broken.into_inner()).clone()
    }

    /// From now on nothing runs without a line of its own.
    pub fn only_described(&self) {
        self.only_described.store(true, Ordering::Relaxed);
    }

    pub fn is_only_described(&self) -> bool {
        self.only_described.load(Ordering::Relaxed)
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open
            .lock()
            .unwrap_or_else(|broken| broken.into_inner())
    }

    fn give(&self, key: Key, said: Said, late: bool) {
        let mut open = self.open();
        open.lines.retain(|_, lines| {
            lines.retain(|line| line.at.elapsed() < DAY);
            !lines.is_empty()
        });
        if open.lines.values().map(Vec::len).sum::<usize>() >= LINES {
            let oldest = open.lines.iter().min_by_key(|(_, lines)| lines[0].number);
            if let Some(oldest) = oldest.map(|(key, _)| *key) {
                open.lines.remove(&oldest);
            }
        }
        open.last += 1;
        let line = Given {
            number: open.last,
            at: Instant::now(),
            late,
            said,
        };
        open.lines.entry(key).or_default().push(line);
    }

    /// Take a line for exactly this call, and see the others that are open for it.
    /// When one of them is a refusal, it may be the one that was read: then it is
    /// the refusal, and all of them are used up. None when there are only late ones.
    fn take(&self, key: Key) -> Option<Used> {
        let mut open = self.open();
        let mut lines = open.lines.remove(&key)?;
        lines.retain(|line| line.at.elapsed() < DAY);
        if let Some(refusal) = lines.iter().position(|line| line.said.is_err()) {
            let line = lines.swap_remove(refusal);
            let others = Vec::new();
            return Some(Used { key, line, others });
        }
        let good = lines.iter().position(|line| !line.late);
        let line = good.map(|good| lines.remove(good));
        let others = lines.clone();
        if !lines.is_empty() {
            open.lines.insert(key, lines);
        }
        let line = line?;
        Some(Used { key, line, others })
    }

    /// The call didn't happen, and what was read is as true as before.
    fn give_back(&self, used: Used) {
        let mut open = self.open();
        let lines = open.lines.entry(used.key).or_default();
        lines.push(used.line);
        lines.sort_by_key(|line| line.number);
    }

    fn forget(&self, key: Key, gone: &[Given]) {
        let mut open = self.open();
        if let Some(lines) = open.lines.get_mut(&key) {
            lines.retain(|line| gone.iter().all(|gone| gone.number != line.number));
            if lines.is_empty() {
                open.lines.remove(&key);
            }
        }
    }
}

/// A call as it came. A field that the function doesn't take is left out of the
/// request in silence, so what was read is held against what was given.
pub struct Call<R> {
    pub req: R,
    given: Value,
}

impl<'de, R: DeserializeOwned> Deserialize<'de> for Call<R> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut given = Value::deserialize(from)?;
        if let Some(fields) = given.as_object_mut() {
            fields.remove(OF_THE_ENGINE);
        }
        let req = serde_json::from_value(given.clone()).map_err(serde::de::Error::custom)?;
        Ok(Self { req, given })
    }
}

/// The schema is the one of the request.
impl<R: JsonSchema> JsonSchema for Call<R> {
    fn is_referenceable() -> bool {
        R::is_referenceable()
    }
    fn schema_name() -> String {
        R::schema_name()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        R::json_schema(generator)
    }
}

impl<R: Request> Call<R> {
    /// The first field that the function doesn't take.
    fn unknown(&self) -> Option<&str> {
        let schema = crate::functions::schema_value::<R>();
        let also = R::Params::ALSO;
        let known = |name: &str| !schema["properties"][name].is_null() || also.contains(&name);
        let mut fields = self.given.as_object()?.keys();
        fields.find(|name| !known(name)).map(String::as_str)
    }

    /// Which call it is: the function and everything it was given.
    fn key(&self, id: &str) -> Key {
        let mut call = String::new();
        sorted(&json!([id, self.given]), &mut call);
        Sha256::digest(call).into()
    }
}

/// The same text for the same value, in whatever order its fields came.
fn sorted(value: &Value, out: &mut String) {
    match value {
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by_key(|(name, _)| *name);
            out.push('{');
            for (name, value) in fields {
                out.push_str(&format!("{}:", json!(name)));
                sorted(value, out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                sorted(item, out);
                out.push(',');
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// A held call, as an approval gate hands it over.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Held {
    pub arguments: Value,
    /// How many milliseconds the caller goes on waiting, 300 when left out and 1000 at
    /// most: a line that takes longer doesn't count as shown.
    #[serde(default)]
    pub within_ms: Option<u64>,
}

/// What a person reads before they decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Description {
    /// What the call does, in one line of at most 256 characters.
    pub summary: String,
    /// The workspace it acts in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// For whoever made the call, in one line of at most 256 characters: why it is
    /// refused whatever the person answers, and what to do instead. Absent when it is
    /// not, or when that can't be told yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// For whoever made a call that is not one: what stood in it is not repeated.
const NOT_A_CALL: &str = "The call can't be read: a field is missing or is not of its type. Make it as the function's request schema says.";

/// The line for a call of `id`, remembered for when the call comes.
pub async fn describe<R: Request>(deps: &Deps, id: &'static str, held: Held) -> Description {
    let began = Instant::now();
    let within = held.within_ms.map_or(WITHIN, Duration::from_millis);
    let within = within.min(AT_MOST);
    let refused = |why: &str, instead: Option<&str>| Description {
        summary: format!("Slack: {id}. {why} It is refused, whatever you answer."),
        account: None,
        refused: instead.map(str::to_string),
    };
    let Ok(call) = serde_json::from_value::<Call<R>>(held.arguments) else {
        return refused("The call can't be read.", Some(NOT_A_CALL));
    };
    let key = call.key(id);
    let counts = deps.said.counts();
    let give = |said: Said, late: bool| {
        if counts {
            deps.said.give(key, said, late);
        }
    };
    let params = call.req.params();
    let why = match call.unknown() {
        Some(field) => Some(format!(
            "This function doesn't know the field {}: leave it out.",
            started(field, 40).0
        )),
        None => {
            let nowhere = params.wants().file.is_some() && deps.files.get().is_none();
            let nowhere = nowhere.then(|| Why::NoBucket.words());
            params.refused().or(nowhere).map(str::to_string)
        }
    };
    if let Some(why) = why {
        let refused = refused(&why, Some(&why));
        give(Err(why), false);
        return refused;
    }
    let route = call.req.route();
    let wants = params.wants();
    // The rest is for what comes after Slack's answers.
    let until = began + within * 5 / 6;
    // The file needs no token. The look goes on after its time, for the next line.
    let file = tokio::spawn({
        let (deps, wants) = (deps.clone(), wants.clone());
        async move { look_at_file(&deps, &wants).await }
    });
    let creds = timeout_at(until, slack::credentials(deps, id, &route)).await;
    let creds = creds.ok().and_then(Result::ok).map(Arc::new);
    let (mut facts, is_all) = match &creds {
        Some(creds) => seen(deps, creds, &wants, until).await,
        None => (Facts::default(), false),
    };
    if let (Some((file, name)), Some(files)) = (&wants.file, deps.files.get()) {
        facts.file = files.known(file, name);
    }
    let found = timeout_at(until, file).await.ok().and_then(Result::ok);
    let facts = facts.with_file(found.flatten());
    let is_all = is_all && facts.is_all_of(&wants);
    if let Some(why) = facts.no_file {
        let refused = refused(why.words(), Some(why.words()));
        give(Err(why.words().to_string()), false);
        return refused;
    }
    let line = |brief: bool| {
        let say = Say {
            facts: &facts,
            route: &route,
            brief,
            lacks: facts.lacks(&wants),
        };
        Line::default().own("Slack: ").and(params.line(id, &say))
    };
    let Some(summary) = [false, true]
        .into_iter()
        .find_map(|brief| line(brief).fit())
    else {
        let why = format!(
            "Its line is {} characters too long for a person to read. {}",
            line(true).over(),
            params.shorter()
        );
        // With what is missing now, the same call may have a line the next time.
        let refused = refused(&why, is_all.then_some(why.as_str()));
        give(Err(why), false);
        return refused;
    };
    let account = facts.team.as_ref().map(|team| team.name.clone());
    let late = began.elapsed() > within;
    give(Ok(facts.folded()), late);
    Description {
        summary,
        account,
        refused: None,
    }
}

/// What Slack says by then, and what was known before of the rest; and whether Slack
/// had answered everything by then. The look goes on after that, so that the next line has the
/// names.
async fn seen(
    deps: &Deps,
    creds: &Arc<Credentials>,
    wants: &Wants,
    until: Instant,
) -> (Facts, bool) {
    let facts = Arc::new(Mutex::new(deps.said.names.known(creds, wants)));
    let task = tokio::spawn({
        let (deps, creds, facts) = (deps.clone(), creds.clone(), facts.clone());
        let wants = wants.clone();
        async move { look(&deps, &creds, &wants, &facts).await }
    });
    let looked = timeout_at(until, task).await;
    let facts = facts.lock().unwrap_or_else(|broken| broken.into_inner());
    (facts.clone(), matches!(looked, Ok(Ok(None))))
}

/// Nothing happened, and why.
fn unsent(code: &str, why: &str) -> Error {
    Error::Handler(format!("slack {code}: nothing was sent. {why}"))
}

/// Something isn't as a line said.
fn changed(why: &str) -> Error {
    let why = format!(
        "It is not as the person read it: {why}. Call it again, so that they are asked anew."
    );
    unsent("changed", &why)
}

/// Slack takes no more requests for so long.
pub fn limited(wait: Duration) -> Error {
    let why = format!(
        "Slack takes no more requests for {} seconds. Wait that long, then make the same call again.",
        wait.as_secs().max(1)
    );
    unsent("limited", &why)
}

/// What Slack says now. When it takes no more requests, once more after a short
/// wait; an error is how long a longer one is.
async fn look_now(deps: &Deps, creds: &Credentials, wants: &Wants) -> Result<Facts, Duration> {
    let mut again = true;
    loop {
        let now = Mutex::new(Facts::default());
        let (limited, file) =
            tokio::join!(look(deps, creds, wants, &now), look_at_file(deps, wants));
        match limited {
            None => {
                let now = now.into_inner();
                let now = now.unwrap_or_else(|broken| broken.into_inner());
                return Ok(now.with_file(file));
            }
            Some(wait) if again && wait <= SHORT => tokio::time::sleep(wait).await,
            Some(wait) => return Err(wait),
        }
        again = false;
    }
}

/// Look again, right before `id` does what its line said, and use the line up. An
/// error when the call may not run; then nothing was sent.
pub async fn again<R: Request>(
    deps: &Deps,
    creds: &Credentials,
    id: &str,
    call: &Call<R>,
) -> Result<Option<Used>, Error> {
    let lines = &deps.said;
    let Some(used) = lines.take(call.key(id)) else {
        return match lines.is_only_described() {
            true => Err(unsent(
                "not_described",
                &format!(
                    "This worker runs only what was described to a person first, once for each time, and since it started. Only lines that the worker \"{}\" asked for count. Call it again, so that they are asked. If it fails like this once more, after they said yes again, stop and tell them.",
                    lines.gate()
                ),
            )),
            false => Ok(None),
        };
    };
    if let Err(why) = &used.line.said {
        return Err(unsent("refused", why));
    }
    still(deps, creds, call, Some(used)).await
}

/// Whether everything is as the lines said that a call may run on. For a call that
/// takes a while, once more right before the step that others see.
pub async fn still<R: Request>(
    deps: &Deps,
    creds: &Credentials,
    call: &Call<R>,
    used: Option<Used>,
) -> Result<Option<Used>, Error> {
    let Some(used) = used else { return Ok(None) };
    let wants = call.req.params().wants();
    // An id in the call says who gets a message. Nothing in it says what a file is.
    if wants.file.is_some() && used.shown().any(|shown| shown.file.is_none()) {
        deps.said.forget(used.key, &used.others);
        return Err(changed(
            "nobody could look at the file when they were asked",
        ));
    }
    let now = match look_now(deps, creds, &wants).await {
        Ok(now) => now.folded(),
        Err(wait) => {
            deps.said.give_back(used);
            return Err(limited(wait));
        }
    };
    if let Some(why) = now.no_file {
        deps.said.forget(used.key, &used.others);
        return Err(not_sent(why));
    }
    if wants.file.is_some() && now.file.is_none() {
        deps.said.give_back(used);
        return Err(not_sent(Why::Away));
    }
    let params = call.req.params();
    let differs = used
        .shown()
        .find_map(|shown| now.differs(shown).or_else(|| params.unsaid(shown, &now)));
    match differs {
        None => Ok(Some(used)),
        Some(why) => {
            deps.said.forget(used.key, &used.others);
            Err(changed(why))
        }
    }
}

/// Why the file of a call isn't sent.
fn not_sent(why: Why) -> Error {
    let code = match why {
        Why::Away => "unavailable",
        _ => "refused",
    };
    unsent(code, why.words())
}

/// An error when no call of this chat may send `file`.
pub fn may_be_sent(deps: &Deps, file: &handed::FileRef) -> Result<(), Error> {
    let nowhere = deps.files.get().is_none().then_some(Why::NoBucket);
    if let Some(why) = nowhere.or(file.refused()) {
        return Err(not_sent(why));
    }
    file.is_of_this_chat().map_err(not_sent)
}

/// The bytes of a file that was handed on, for a call that may run. They are what its
/// lines said, where there are any.
pub async fn read_file(
    deps: &Deps,
    file: &handed::FileRef,
    filename: &str,
    used: Option<Used>,
) -> Result<(Vec<u8>, Option<Used>), Error> {
    let read = match deps.files.get() {
        Some(files) => files.read(file, filename).await,
        None => Err(Why::NoBucket),
    };
    let (bytes, about) = match read {
        Ok(read) => read,
        Err(why) => {
            if let (Why::Away, Some(used)) = (why, used) {
                deps.said.give_back(used);
            }
            return Err(not_sent(why));
        }
    };
    let Some(used) = used else {
        return Ok((bytes, None));
    };
    // Of a large file the line knew only the two ends.
    let is_shown = |facts: &Facts| facts.file.as_ref().is_some_and(|file| file.about == about);
    if used.shown().all(is_shown) {
        return Ok((bytes, Some(used)));
    }
    deps.said.forget(used.key, &used.others);
    Err(changed("the file is of another kind than the line said"))
}

/// What came of a call that used up a line. One that Slack didn't take keeps it.
pub fn came_of<T>(deps: &Deps, used: Option<Used>, sent: Result<T, Failed>) -> Result<T, Error> {
    sent.map_err(|failed| match failed {
        Failed::Limited { wait, .. } => {
            if let Some(used) = used {
                deps.said.give_back(used);
            }
            limited(wait)
        }
        failed => failed.into(),
    })
}

/// Do what the line said, or nothing.
pub async fn send<T: Asks>(
    deps: &Deps,
    id: &'static str,
    method: &str,
    call: Call<Routed<T>>,
) -> Result<Value, Error> {
    // One token for the look and the call, also when the configuration changes.
    let creds = slack::credentials(deps, method, &call.req.route()).await?;
    let used = again(deps, &creds, id, &call).await?;
    let params = serde_json::to_value(&call.req.params)
        .map_err(|error| Error::Handler(format!("serialize {method}: {error}")))?;
    let where_to_look = call.req.params.where_to_look(id);
    let sent = slack::send_with(deps, &creds, method, params, where_to_look).await;
    let sent = sent.map_err(|failed| match failed {
        // The first part of it may stand there already.
        Failed::Limited { why, .. } if call.req.params.goes_in_parts() => {
            let why = format!("Slack may post a long text in parts: {why}");
            slack::lost(method, &why, where_to_look)
        }
        failed => failed,
    });
    came_of(deps, used, sent)
}

/// The function `id` for a method of Slack that a person may be asked about, and
/// its describer.
pub fn register<T: Asks>(
    iii: &Arc<IIIClient>,
    deps: &Arc<Deps>,
    id: &'static str,
    method: &'static str,
    description: &str,
) {
    let sends = deps.clone();
    iii.register_function(
        id,
        RegisterFunction::new_async(move |call: Call<Routed<T>>| {
            let deps = sends.clone();
            async move {
                let answer = send(&deps, id, method, call).await?;
                Ok::<_, Error>(crate::response::SlackResponse::from_value(answer))
            }
        })
        .description(description)
        .metadata(metadata(id)),
    );
    register_describer::<Routed<T>>(iii, deps, id);
}

/// The metadata by which a gate finds the describer of `id`.
pub fn metadata(id: &str) -> Value {
    json!({ "approval_describe": describer(id) })
}

fn describer(id: &str) -> String {
    format!("{id}::describe")
}

pub fn register_describer<R: Request>(iii: &Arc<IIIClient>, deps: &Arc<Deps>, id: &'static str) {
    let deps = deps.clone();
    iii.register_function(
        describer(id),
        RegisterFunction::new_async(move |held: Held| {
            let deps = deps.clone();
            async move { Ok::<_, Error>(describe::<R>(&deps, id, held).await) }
        })
        .description(format!(
            "Describes a call of {id} in one line, for the person who approves it. Changes nothing in Slack."
        ))
        .metadata(json!({ "internal": true, "read_only": true })),
    );
}

#[cfg(test)]
mod tests;
