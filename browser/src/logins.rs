//! The sign-in picker: which sign-in form the person is at, which logins
//! their password manager has for it, and typing the one they picked.
//!
//! - **Who:** only a person in the console or the iii app (`person`). No
//!   function an agent reaches lists, names or fills a login.
//! - **Where:** the page's top document alone, on the origin Chromium reports
//!   for it. The provider decides which logins that origin gets, at `find`
//!   and again at each release, and the page script checks it once more in
//!   the turn it types. A form in a frame is never offered anything.
//! - **What is seen:** a value goes from the provider to the page. It is in
//!   no result, log or event of this worker. While a fill runs the tab
//!   refuses every other caller but the person's live view (`guard`). What
//!   was typed is remembered, in memory alone, until the tab closes or
//!   sleeps: before every read the page is asked whether it holds it, since
//!   a page can bring it back (a form drawn again, "back"). No recording
//!   runs while it does.
//! - **What this cannot stop:** a script in the page sees what is typed into
//!   the page, whoever put it there. A caller allowed to run script on a
//!   site can plant one, so it is trusted with the logins of that site.
//!
//! The provider is a worker (`login_provider`) that serves
//! `<worker>::logins::find { origin, unlock }` and
//! `<worker>::logins::release { id, origin, parts }`; a failure is the reply
//! `{ "error": { "code", "message" } }`. It answers only the worker named
//! `browser`, and registers both unobservable. One that is locked answers
//! `find` with `{ "locked": { "title", "message" } }`, and asks the person
//! only once `unlock` says that they want it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chromiumoxide::cdp::browser_protocol::page as cdp_page;
use chromiumoxide::cdp::js_protocol::runtime as cdp_rt;
use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::time::{Instant, sleep, timeout};

use crate::functions::logins::{
    FillOutput, FindOutput, Locked, Offer, Part, Place, SignInWith, Unavailable, Why,
};
use crate::session::{Session, Sessions, now_ms};

/// Built from `ui/src/login-form` (build.rs), with DuckDuckGo's classifier.
const LOGIN_FORM_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/ui/dist/login-form.js"
));
/// The isolated world the script lives in: the page's own scripts see neither
/// it nor what it keeps.
const WORLD: &str = "iii-login-form";
/// The connections the console opens for a page: `browser:` and a random part.
const CONSOLE_PREFIX: &str = "browser:";

/// A fill is running: the tab takes no other call until it ends.
pub const FILL_RUNNING: &str = "LOGIN_FILL_RUNNING";
/// A password or code the picker typed is still in the page.
pub const LOGIN_ON_PAGE: &str = "LOGIN_ON_PAGE";
const NOT_A_PERSON: &str = "LOGIN_PERSON_ONLY";

const CALL_TIMEOUT_MS: u64 = 8_000;
/// How long a person gets to unlock their password manager.
const UNLOCK_TIMEOUT_MS: u64 = 75_000;
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// How long a fill waits for a script that was running when it began.
const SCRIPT_WITHIN: Duration = Duration::from_secs(3);
/// How long a fill waits for what has the tab to itself, such as an agent's
/// input, which waits for the page to come to rest.
const TAB_WITHIN: Duration = Duration::from_secs(8);
/// How long a page gets to begin sending a full code by itself.
const ITSELF_WITHIN: Duration = Duration::from_millis(1500);
/// How long a site gets to answer one submitted form.
const ANSWER_WITHIN: Duration = Duration::from_secs(12);
/// Looks in a row without a form before the sign-in counts as sent.
const GONE_LOOKS: u32 = 6;
/// Looks in a row that show the same next field before it is filled.
const STEADY_LOOKS: u32 = 2;
/// Most forms one sign-in goes through: the user, the password, the code.
const MOST_STEPS: usize = 4;

fn refused(code: &str, message: &str) -> Error {
    Error::Remote {
        code: code.to_string(),
        message: message.to_string(),
        stacktrace: None,
    }
}

/// How late Chromium may date a picture: one stamped this long after a login
/// was gone from the page can still show it (13 ms were seen).
const DATED_LATE: Duration = Duration::from_millis(100);
/// How often a page that keeps a login is asked again while it is viewed.
const HELD_ASK_EVERY: Duration = Duration::from_secs(1);

/// A form `find` offered logins for.
struct Seen {
    token: String,
    loader: String,
    origin: String,
    /// What each offered login does when it is picked.
    does: HashMap<String, Does>,
}

#[derive(Clone)]
enum Does {
    Fill(Vec<Part>),
    /// Press the page's own button for this provider.
    Press(String),
}

/// A password or code a fill typed, and the origin it was typed at.
struct Typed {
    origin: String,
    value: String,
    /// The origins the page itself sent it to. One of them may bring it back.
    sent_to: Vec<String>,
}

/// A tab's sign-in state (`Session::login`). It lives as long as the page.
#[derive(Default)]
pub struct State {
    seen: Mutex<Option<Seen>>,
    filling: AtomicBool,
    /// The page held a typed value when last asked: what a recording goes
    /// by, which cannot ask at every frame. `guard` asks.
    held: AtomicBool,
    typed: Mutex<Vec<Typed>>,
    /// The page has sent a request with the value typed last.
    carried: AtomicBool,
    /// When a picture of the tab last could show a typed value.
    private_ms: AtomicI64,
    /// Callers' scripts running in the document right now.
    scripts: AtomicUsize,
    /// `watch` is asking the page.
    watched: AtomicBool,
}

impl State {
    /// What the page said of holding something typed. When that has just
    /// ended, the pictures up to now, and a little on, may still show it.
    fn note(&self, held: bool) {
        let before = self.held.swap(held, Ordering::SeqCst);
        if held {
            self.private_until(now_ms());
        } else if before {
            self.private_until(now_ms() + DATED_LATE.as_millis() as i64);
        }
    }

    fn private_until(&self, ms: i64) {
        self.private_ms.fetch_max(ms, Ordering::SeqCst);
    }

    /// A login is being typed, or is still in the page: no recording then.
    pub fn is_private(&self) -> bool {
        self.filling.load(Ordering::SeqCst) || self.held.load(Ordering::SeqCst)
    }

    /// Whether a picture of the page taken then could show a login.
    pub fn pictured(&self, taken_ms: Option<i64>) -> bool {
        let private_ms = self.private_ms.load(Ordering::SeqCst);
        self.is_private() || taken_ms.is_some_and(|taken| taken <= private_ms)
    }

    /// `text` without what was typed, plain or as an address or JSON writes
    /// it: for what the page logs and requests. Before it is cut to length,
    /// or the start of a value could stay.
    pub fn without_login(&self, text: &str) -> String {
        let typed = self.typed.lock().unwrap_or_else(|p| p.into_inner());
        let text = typed
            .iter()
            .flat_map(|typed| spellings(&typed.value))
            .fold(text.to_string(), |text, value| {
                text.replace(&value, "[withheld]")
            });
        // Escaped in part, as a page that builds an address by hand leaves it.
        let decoded = percent_decoded(&text);
        let hidden = |typed: &Typed| {
            decoded.contains(&typed.value) || decoded.replace('+', " ").contains(&typed.value)
        };
        if text.contains('%') && typed.iter().any(hidden) {
            return "[withheld]".to_string();
        }
        text
    }

    /// Notes a request of the page that carries what was typed: where to,
    /// and, while a fill runs, that a form has sent itself. `body` is as
    /// Chromium reports it, in base64.
    pub fn saw_request<'a>(&self, url: &str, body: impl Iterator<Item = &'a [u8]>) {
        let mut typed = self.typed.lock().unwrap_or_else(|p| p.into_inner());
        if typed.is_empty() {
            return;
        }
        let body: Vec<u8> = body
            .filter_map(|part| STANDARD.decode(part).ok())
            .flatten()
            .collect();
        let body = String::from_utf8_lossy(&body);
        let to = url::Url::parse(url).map(|url| url.origin().ascii_serialization());
        let newest = typed.len() - 1;
        for (at, typed) in typed.iter_mut().enumerate() {
            let carries = spellings(&typed.value)
                .iter()
                .any(|value| url.contains(value) || body.contains(value));
            if !carries {
                continue;
            }
            if let Ok(to) = &to
                && !typed.sent_to.contains(to)
            {
                typed.sent_to.push(to.clone());
            }
            if at == newest && self.filling.load(Ordering::SeqCst) {
                self.carried.store(true, Ordering::SeqCst);
            }
        }
    }

    fn keep(&self, origin: &str, value: &str) {
        let mut typed = self.typed.lock().unwrap_or_else(|p| p.into_inner());
        let same = typed
            .iter()
            .position(|t| t.origin == origin && t.value == value);
        // Typed before: whoever was sent it then still has it.
        let sent_to = same.map(|at| typed.remove(at).sent_to).unwrap_or_default();
        typed.push(Typed {
            origin: origin.to_string(),
            value: value.to_string(),
            sent_to,
        });
        self.carried.store(false, Ordering::SeqCst);
    }

    fn typed_any(&self) -> bool {
        !self
            .typed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    }

    /// What was typed at `origin`, or sent there by the page it was typed
    /// into, as `clear` and `holds` take it. The page of any other origin is
    /// never given it.
    fn values_at(&self, origin: &str) -> Option<Value> {
        let typed = self.typed.lock().unwrap_or_else(|p| p.into_inner());
        let values: Vec<&str> = typed
            .iter()
            .filter(|typed| typed.origin == origin || typed.sent_to.iter().any(|to| to == origin))
            .map(|typed| typed.value.as_str())
            .collect();
        (!values.is_empty()).then(|| json!({ "values": values }))
    }
}

/// `text` with its `%xx` read as bytes.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `value` as text, in an address (percent-encoded, or as a form does it)
/// and in JSON.
fn spellings(value: &str) -> Vec<String> {
    let form: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
    let percent = form.replace('+', "%20");
    // `encodeURIComponent` leaves these as they are.
    let component = [
        ("%21", "!"),
        ("%27", "'"),
        ("%28", "("),
        ("%29", ")"),
        ("%7E", "~"),
    ]
    .iter()
    .fold(percent.clone(), |text, (code, plain)| {
        text.replace(code, plain)
    });
    let json = Value::from(value).to_string();
    let mut all = vec![
        json[1..json.len() - 1].to_string(),
        value.to_string(),
        component,
        percent,
        form,
    ];
    all.dedup();
    all
}

/// A caller's script running in a tab, which no fill starts beside.
pub struct Script<'a>(&'a State);

impl Drop for Script<'_> {
    fn drop(&mut self) {
        self.0.scripts.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Marks a caller's script as running, unless a login is being typed.
pub fn script(session: &Session) -> Result<Script<'_>, Error> {
    let state = &session.login;
    state.scripts.fetch_add(1, Ordering::SeqCst);
    let script = Script(state);
    if state.filling.load(Ordering::SeqCst) {
        return Err(running());
    }
    Ok(script)
}

/// Set while a fill runs, and cleared however it ends.
struct Filling<'a>(&'a State);

impl<'a> Filling<'a> {
    fn start(state: &'a State) -> Result<Self, Error> {
        if state.filling.swap(true, Ordering::SeqCst) {
            return Err(running());
        }
        Ok(Self(state))
    }

    /// Lets a caller's script that is already running finish: none starts
    /// any more.
    async fn alone(&self) -> Result<(), Error> {
        let until = Instant::now() + SCRIPT_WITHIN;
        while self.0.scripts.load(Ordering::SeqCst) > 0 {
            if Instant::now() >= until {
                return Err(busy());
            }
            sleep(Duration::from_millis(50)).await;
        }
        Ok(())
    }
}

impl Drop for Filling<'_> {
    fn drop(&mut self) {
        self.0
            .private_until(now_ms() + DATED_LATE.as_millis() as i64);
        self.0.filling.store(false, Ordering::SeqCst);
    }
}

fn running() -> Error {
    refused(
        FILL_RUNNING,
        "the person is signing in on this tab right now; try again in a few seconds",
    )
}

fn busy() -> Error {
    refused(
        "TAB_BUSY",
        "a script or a page load is still running in this tab; try again",
    )
}

/// What a caller is about to do with a tab.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Read the document, picture it, or run script in it.
    Read,
    /// Click and type in it: could turn a password field readable.
    Act,
    /// Navigation, cookies: nothing that shows a field's value.
    Drive,
}

/// Refuses `what` while a login is being typed. While the page holds one, it
/// refuses reading to everyone and input to all but the person.
pub async fn guard(session: &Session, what: Use) -> Result<(), Error> {
    let filling = || session.login.filling.load(Ordering::SeqCst);
    if filling() {
        return Err(running());
    }
    let closed = match what {
        Use::Read => true,
        Use::Act => person().is_err(),
        Use::Drive => false,
    };
    if closed && holds(session).await {
        return Err(on_page());
    }
    // One may have begun while the page was asked.
    if filling() { Err(running()) } else { Ok(()) }
}

/// A read of the page under way. `guard` lets it begin; a login typed before
/// it ends could be in what it read.
pub struct Reading(i64);

impl Reading {
    pub fn begin(session: &Session) -> Self {
        Self::of(&session.login)
    }

    fn of(state: &State) -> Self {
        Self(state.private_ms.load(Ordering::SeqCst))
    }

    /// Whether the page was free of a login all along. Every end of a fill,
    /// and every look that finds a login on the page, moves the mark.
    fn undisturbed(&self, state: &State) -> bool {
        state.private_ms.load(Ordering::SeqCst) == self.0
    }

    /// Refuses what was read when the page held a login meanwhile, also one
    /// that is gone again. Asked as soon as the page has answered, before
    /// anything of the answer is kept.
    pub async fn done(self, session: &Session) -> Result<(), Error> {
        guard(session, Use::Read).await?;
        if self.undisturbed(&session.login) {
            Ok(())
        } else {
            Err(running())
        }
    }
}

/// Refuses the live picture of the tab to all but the person while it may
/// show what was typed. `taken_ms` is when the newest one was.
pub async fn guard_picture(session: &Session, taken_ms: Option<i64>) -> Result<(), Error> {
    if person().is_ok() {
        return Ok(());
    }
    guard(session, Use::Read).await?;
    if session.login.pictured(taken_ms) {
        return Err(on_page());
    }
    Ok(())
}

/// When the page looked like `frame`: Chromium's own time for it, or that of
/// its publishing, which is later.
pub fn taken_ms(frame: &cdp_page::EventScreencastFrame, published_ms: i64) -> i64 {
    let painted = frame.metadata.timestamp.as_ref();
    painted.map_or(published_ms, |at| {
        ((*at.inner() * 1000.0) as i64).min(published_ms)
    })
}

fn on_page() -> Error {
    refused(
        LOGIN_ON_PAGE,
        "the page holds a login the person had filled in; read it once they have moved on from \
         this page, or load it again with browser::history reload",
    )
}

/// The page may be another one, or one brought back: asks it again whether it
/// holds what was typed.
/// Never waited for: the page may be busy loading.
pub fn navigated(sessions: &Arc<Sessions>, session: &Arc<Session>) {
    if session.login.typed_any() {
        session.login.held.store(true, Ordering::SeqCst);
        let (sessions, session) = (sessions.clone(), session.clone());
        tokio::spawn(async move {
            if !holds(&session).await {
                picture_anew(&sessions, &session);
            }
        });
    }
}

/// Whether the page holds something typed at its origin, by asking it now. A
/// page that does not answer counts as holding it.
async fn holds(session: &Session) -> bool {
    let state = &session.login;
    if !state.typed_any() {
        return false;
    }
    let held = match document(session).await {
        Err(_) => true,
        Ok(doc) => match state.values_at(&doc.origin) {
            None => false,
            Some(values) => ask_page(session, &doc, "holds", values)
                .await
                .unwrap_or(true),
        },
    };
    state.note(held);
    held
}

/// Has a new picture of the page taken once none of before a login was gone
/// can pass for it: a page at rest sends no other by itself.
pub fn picture_anew(sessions: &Arc<Sessions>, session: &Arc<Session>) {
    let (sessions, session) = (sessions.clone(), session.clone());
    tokio::spawn(async move {
        sleep(DATED_LATE).await;
        sessions.expect_fresh_frame(&session, true);
    });
}

/// For each new picture that may show a login the page keeps: asks the page
/// again, so that recordings and pictures go on once it is gone, though
/// nobody reads the page and it does not navigate. Asks once a second at
/// most, and always once after the last picture. A fill asks by itself.
pub fn watch(sessions: &Arc<Sessions>, session: &Arc<Session>, taken_ms: i64) {
    let state = &session.login;
    if state.filling.load(Ordering::SeqCst)
        || !state.pictured(Some(taken_ms))
        || state.watched.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let (sessions, session) = (sessions.clone(), session.clone());
    tokio::spawn(async move {
        let state = &session.login;
        // The tab closes, or sleeps and wakes as another session: what was typed goes with this one.
        let live = || {
            let now = sessions.get(&session.id);
            now.is_some_and(|now| Arc::ptr_eq(&now, &session))
        };
        while live() {
            let seen = session.pictures();
            if !holds(&session).await {
                state.watched.store(false, Ordering::SeqCst);
                picture_anew(&sessions, &session);
                return;
            }
            sleep(HELD_ASK_EVERY).await;
            state.watched.store(false, Ordering::SeqCst);
            // One that came while this was still set asked for nothing.
            if session.pictures() == seen || state.watched.swap(true, Ordering::SeqCst) {
                return;
            }
        }
    });
}

/// The page's top document, by what Chromium says of it.
struct Document {
    context: cdp_rt::ExecutionContextId,
    loader: String,
    origin: String,
}

async fn document(session: &Session) -> Result<Document, String> {
    let tree = session
        .page
        .execute(cdp_page::GetFrameTreeParams::default())
        .await
        .map_err(|e| e.to_string())?;
    let frame = &tree.result.frame_tree.frame;
    let world = cdp_page::CreateIsolatedWorldParams::builder()
        .frame_id(frame.id.clone())
        .world_name(WORLD)
        .build()?;
    let made = session
        .page
        .execute(world)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Document {
        context: made.result.execution_context_id,
        loader: frame.loader_id.inner().clone(),
        origin: frame.security_origin.clone(),
    })
}

/// Calls a function of the page script in `doc`. It fails, and nothing runs
/// anywhere else, once that document is gone: its world goes with it. An
/// error never quotes `arg`.
async fn ask_page<T: DeserializeOwned>(
    session: &Session,
    doc: &Document,
    name: &str,
    arg: Value,
) -> Result<T, String> {
    let argument = |value| cdp_rt::CallArgument {
        value: Some(value),
        unserializable_value: None,
        object_id: None,
    };
    let call = cdp_rt::CallFunctionOnParams::builder()
        .function_declaration(
            "function (name, arg) { const form = globalThis.__iiiLoginForm; \
             return form ? { answer: form[name](arg) } : null }",
        )
        .execution_context_id(doc.context)
        .argument(argument(json!(name)))
        .argument(argument(arg))
        .return_by_value(true)
        .build()?;
    for _ in 0..2 {
        let out = session
            .page
            .execute(call.clone())
            .await
            .map_err(|_| format!("the page did not answer {name}"))?;
        if out.result.exception_details.is_some() {
            return Err(format!("{name} failed in the page"));
        }
        if let Some(answer) = out
            .result
            .result
            .value
            .as_ref()
            .and_then(|v| v.get("answer"))
        {
            return serde_json::from_value(answer.clone())
                .map_err(|_| format!("{name} answered something else"));
        }
        let install = cdp_rt::EvaluateParams::builder()
            .expression(format!(
                "{LOGIN_FORM_JS};globalThis.__iiiLoginForm = iiiLoginForm;0"
            ))
            .context_id(doc.context)
            .return_by_value(true)
            .build()?;
        session
            .page
            .execute(install)
            .await
            .map_err(|_| "the sign-in script did not start".to_string())?;
    }
    Err(format!("{name} is not there"))
}

/// The page script's `look`.
#[derive(Debug, Deserialize)]
struct Look {
    captcha: bool,
    /// The offer whose form was clicked in and not filled yet.
    clicked: Option<String>,
    fields: Vec<Part>,
    focus: Option<Place>,
    origin: String,
    /// The accounts the page has a sign-in button for.
    providers: Vec<String>,
    /// The form was submitted since it was last filled.
    sent: bool,
    stopped: bool,
    /// Why nothing may be typed: `several`, `more` or `password`.
    unclear: Option<String>,
    /// A field that was filled in is still in view.
    waiting: bool,
}

/// Whether the SDK keeps payloads out of traces: a release carries a password.
fn payloads_off() -> bool {
    std::env::var("III_DISABLE_TRACE_PAYLOADS")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Refuses a caller that is not the console or the iii app, by the name the
/// engine stamped on the call: an agent's comes from the harness or an MCP
/// door. A name is what a connection says it is, so this holds as far as only
/// trusted programs reach the engine's port.
pub fn person() -> Result<(), Error> {
    let named = iii_sdk::current_invocation()
        .and_then(|call| call.caller)
        .and_then(|caller| caller.worker_name);
    if is_person(named.as_deref()) {
        return Ok(());
    }
    Err(refused(
        NOT_A_PERSON,
        "only the person looking at the tab picks a login",
    ))
}

fn is_person(worker: Option<&str>) -> bool {
    worker.is_some_and(|name| name.starts_with(CONSOLE_PREFIX))
}

/// One call to the provider. Its message is shown to the person; what does
/// not parse is dropped, since it may hold a value.
async fn ask_provider<T: DeserializeOwned>(
    iii: &IIIClient,
    provider: &str,
    op: &str,
    payload: Value,
    within_ms: u64,
) -> Result<T, Unavailable> {
    let away = |code: &str, message: &str| Unavailable {
        code: code.to_string(),
        message: message.to_string(),
    };
    if !payloads_off() {
        return Err(away(
            "TRACE_PAYLOADS_ON",
            "Set III_DISABLE_TRACE_PAYLOADS=1 on the browser worker first: a login must not end \
             up in a trace.",
        ));
    }
    let reply = iii
        .call(CallRequest {
            function_id: format!("{provider}::logins::{op}"),
            payload,
            action: None,
            timeout_ms: Some(within_ms),
        })
        .await
        .map_err(|_| {
            away(
                "PROVIDER_UNREACHABLE",
                "Your password manager did not answer. Type the login yourself.",
            )
        })?;
    if let Some(error) = reply.get("error") {
        let text = |key| error.get(key).and_then(Value::as_str).unwrap_or_default();
        return Err(away(text("code"), text("message")));
    }
    serde_json::from_value(reply).map_err(|_| {
        away(
            "PROVIDER_ANSWER",
            "The password manager's answer was not understood.",
        )
    })
}

/// An origin worth asking about. Which are safe is the provider's to say.
fn is_web(origin: &str) -> bool {
    origin.starts_with("https://") || origin.starts_with("http://")
}

/// The logins for the sign-in field that has the focus, if one has.
pub async fn find(iii: &IIIClient, session: &Session, provider: &str, unlock: bool) -> FindOutput {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Found {
        Locked { locked: Locked },
        Logins { logins: Vec<Login> },
    }
    let nothing = || FindOutput {
        provider: true,
        ..FindOutput::default()
    };
    if provider.is_empty() {
        return FindOutput::default();
    }
    if session.login.filling.load(Ordering::SeqCst) {
        return nothing();
    }
    let Ok(doc) = document(session).await else {
        return nothing();
    };
    if !is_web(&doc.origin) {
        return nothing();
    }
    // Names the offer to the page too: it keeps the form that was clicked in for this one alone.
    let token = uuid::Uuid::new_v4().simple().to_string();
    let pick = json!({ "pick": token });
    let Ok(look) = ask_page::<Look>(session, &doc, "look", pick).await else {
        return nothing();
    };
    let Some(place) = look.focus.filter(|_| look.origin == doc.origin) else {
        return nothing();
    };
    let here = |origin: &str| FindOutput {
        place: Some(place),
        origin: Some(origin.to_string()),
        ..nothing()
    };
    let away = |unavailable| FindOutput {
        unavailable: Some(unavailable),
        ..here(&doc.origin)
    };
    // Said before the person unlocks anything for a form that gets nothing. Where the page has
    // its own button for another account, a login may still press that.
    if let Some(message) = look.unclear.as_deref().map(unclear_words)
        && look.providers.is_empty()
    {
        return away(Unavailable {
            code: "FORM_UNCLEAR".to_string(),
            message: message.to_string(),
        });
    }
    let asked = json!({ "origin": doc.origin, "unlock": unlock });
    let within = if unlock {
        UNLOCK_TIMEOUT_MS
    } else {
        CALL_TIMEOUT_MS
    };
    let found = match ask_provider::<Found>(iii, provider, "find", asked, within).await {
        Ok(Found::Logins { logins }) => logins,
        Ok(Found::Locked { locked }) => {
            return FindOutput {
                locked: Some(locked),
                ..here(&doc.origin)
            };
        }
        Err(unavailable) => return away(unavailable),
    };
    let logins: Vec<Offer> = found
        .into_iter()
        .filter_map(|login| offer(login, &look))
        .collect();
    if logins.is_empty() {
        if let Some(message) = look.unclear.as_deref().map(unclear_words) {
            return away(Unavailable {
                code: "FORM_UNCLEAR".to_string(),
                message: message.to_string(),
            });
        }
        // They unlocked it for this: silence would look like a failure.
        return if unlock {
            away(Unavailable {
                code: "NO_LOGIN".to_string(),
                message: "No saved login fits this site.".to_string(),
            })
        } else {
            nothing()
        };
    }
    let seen = Seen {
        token: token.clone(),
        loader: doc.loader,
        origin: doc.origin.clone(),
        does: logins
            .iter()
            .filter_map(|login| Some((login.id.clone(), does(login)?)))
            .collect(),
    };
    *session.login.seen.lock().unwrap_or_else(|p| p.into_inner()) = Some(seen);
    FindOutput {
        place: Some(place),
        form: Some(token),
        origin: Some(doc.origin),
        logins,
        ..nothing()
    }
}

/// A login as the provider lists it.
#[derive(Deserialize)]
struct Login {
    id: String,
    title: String,
    #[serde(default)]
    username: Option<String>,
    parts: Vec<Part>,
    #[serde(default)]
    sign_in_with: Option<SignInWith>,
}

/// What a login does at this form, if it is of use there: it fills it, or,
/// having no password, presses the page's button for the account it is signed
/// in with. One that lacks something the form asks for is only shown.
fn offer(login: Login, look: &Look) -> Option<Offer> {
    let fields = look.fields.as_slice();
    let has_password = login.parts.contains(&Part::Password);
    let press = if has_password || fields == [Part::Code] {
        None
    } else {
        match (&login.sign_in_with, look.providers.as_slice()) {
            (Some(with), on_page) => on_page
                .iter()
                .find(|name| same_provider(name, &with.provider))
                .cloned(),
            // It does not say which account: only a page with one button leaves no doubt.
            (None, [only]) => Some(only.clone()),
            (None, _) => None,
        }
    };
    let fills = press.is_none() && look.unclear.is_none() && whole(fields, &login.parts).is_ok();
    let reminds = fields != [Part::Code] && (!has_password || look.unclear.is_none());
    (fills || press.is_some() || reminds).then_some(Offer {
        id: login.id,
        title: login.title,
        username: login.username,
        parts: login.parts,
        sign_in_with: login.sign_in_with,
        fills,
        press,
    })
}

/// Whether a login has all that a form asks for. A form is only sent whole,
/// so one that lacks a part of it is the person's.
fn whole(asked: &[Part], parts: &[Part]) -> Result<(), Why> {
    match asked.iter().find(|part| !parts.contains(part)) {
        _ if asked.is_empty() => Err(Why::PageChanged),
        None => Ok(()),
        Some(Part::Code) => Err(Why::Code),
        Some(_) => Err(Why::Missing),
    }
}

fn same_provider(on_page: &str, noted: &str) -> bool {
    on_page.eq_ignore_ascii_case(noted) || (on_page == "X" && noted.eq_ignore_ascii_case("Twitter"))
}

fn does(login: &Offer) -> Option<Does> {
    match &login.press {
        Some(provider) => Some(Does::Press(provider.clone())),
        None => login.fills.then(|| Does::Fill(login.parts.clone())),
    }
}

fn unclear(why: &str) -> Why {
    match why {
        "several" => Why::SeveralForms,
        "more" => Why::AsksMore,
        _ => Why::PasswordField,
    }
}

fn unclear_words(why: &str) -> &'static str {
    match unclear(why) {
        Why::SeveralForms => "This page has several sign-in forms. Click a field of the right one.",
        Why::AsksMore => "This form asks for more than a saved login has. Type it yourself.",
        _ => "It isn't clear which field is for the password. Type it yourself.",
    }
}

/// The parts of a login as released. Its `Debug` says nothing.
#[derive(Deserialize)]
struct Released(serde_json::Map<String, Value>);

fn name_of(part: Part) -> &'static str {
    match part {
        Part::Username => "username",
        Part::Password => "password",
        Part::Code => "code",
    }
}

/// How a fill ended, before what it means for the page is settled.
type Ended = Result<(), Why>;

/// Types the login the person picked into the form they picked it at, sends
/// it, and goes on through the site's next forms (a password after the user,
/// a one-time code). Each is typed once: a site that asks again gets the
/// person, never a second try.
pub async fn fill(
    iii: &IIIClient,
    session: &Session,
    provider: &str,
    form: &str,
    login: &str,
) -> Result<FillOutput, Error> {
    if session.login.filling.load(Ordering::SeqCst) {
        return Err(running());
    }
    // A script an agent started may still be running in the page. The offer is
    // used up only after this: the person can pick from it again.
    let Ok(_navigation) = timeout(TAB_WITHIN, session.navigation_lock.lock()).await else {
        return Err(busy());
    };
    let seen = session
        .login
        .seen
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    let Some((seen, does)) = seen
        .filter(|seen| seen.token == form)
        .and_then(|seen| seen.does.get(login).cloned().map(|does| (seen, does)))
    else {
        return Ok(ended(Err(Why::PageChanged), Vec::new()));
    };
    let filling = Filling::start(&session.login)?;
    filling.alone().await?;
    let mut typed = Vec::new();
    let how = match &does {
        Does::Fill(parts) => steps(iii, session, provider, &seen, login, parts, &mut typed).await,
        Does::Press(account) => Err(press(session, &seen, account).await),
    };
    // What the person would only find in their way does not stay in the
    // page. A captcha is the exception: they solve it and press the button.
    // After a sent form nothing is touched: the site may still need it.
    if !matches!(how, Ok(()) | Err(Why::Captcha))
        && let Ok(doc) = document(session).await
        && let Some(values) = session.login.values_at(&doc.origin)
    {
        let _ = ask_page::<Value>(session, &doc, "clear", values).await;
    }
    holds(session).await;
    drop(filling);
    Ok(ended(how, typed))
}

fn ended(how: Ended, typed: Vec<Part>) -> FillOutput {
    FillOutput {
        submitted: how.is_ok(),
        needs_person: how.err(),
        typed,
    }
}

/// Presses the page's own button for another account. What follows, such as
/// choosing that account, is the person's.
async fn press(session: &Session, seen: &Seen, account: &str) -> Why {
    let Ok(doc) = document(session).await else {
        return Why::PageChanged;
    };
    if doc.loader != seen.loader || doc.origin != seen.origin {
        return Why::PageChanged;
    }
    let asked = json!({ "origin": doc.origin, "provider": account });
    let Ok(did) = ask_page::<Did>(session, &doc, "press", asked).await else {
        return Why::PageChanged;
    };
    let at = match allowed(did) {
        Ok(Did { at: Some(at), .. }) => at,
        Ok(_) => return Why::PageChanged,
        Err(why) => return why,
    };
    let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
    match crate::functions::dispatch_click(session, x, y, "left", 1, None).await {
        Ok(()) => Why::OtherAccount,
        Err(_) => Why::PageChanged,
    }
}

async fn steps(
    iii: &IIIClient,
    session: &Session,
    provider: &str,
    seen: &Seen,
    login: &str,
    parts: &[Part],
    typed: &mut Vec<Part>,
) -> Ended {
    let mut doc = document(session).await.map_err(|_| Why::PageChanged)?;
    if doc.loader != seen.loader || doc.origin != seen.origin {
        return Err(Why::PageChanged);
    }
    let mut look: Look = ask_page(session, &doc, "look", Value::Null)
        .await
        .map_err(|_| Why::PageChanged)?;
    // Another form was clicked in since, or the page made this one anew.
    if look.clicked.as_ref() != Some(&seen.token) {
        return Err(Why::PageChanged);
    }
    for step in 0..MOST_STEPS {
        if let Some(why) = look.unclear.as_deref() {
            return Err(unclear(why));
        }
        let offer = (step == 0).then_some(seen.token.as_str());
        let now: Vec<Part> = left(&look.fields, typed);
        whole(&now, parts)?;
        let since = type_into(iii, session, provider, &doc, login, &now, offer).await?;
        typed.extend(&now);
        if look.captcha {
            return Err(Why::Captcha);
        }
        send(session, &doc, &now, since).await?;
        match answer(session, &doc.loader, since, typed).await? {
            Some((next, seen)) => (doc, look) = (next, seen),
            None => return Ok(()),
        }
    }
    Err(Why::AskedAgain)
}

fn left(fields: &[Part], typed: &[Part]) -> Vec<Part> {
    fields
        .iter()
        .copied()
        .filter(|field| !typed.contains(field))
        .collect()
}

/// What the page script says of a fill or a submit.
#[derive(Deserialize)]
struct Did {
    #[serde(default)]
    refused: Option<String>,
    #[serde(default)]
    pressed: Option<String>,
    /// The button to click.
    #[serde(default)]
    at: Option<Place>,
}

fn allowed(did: Did) -> Result<Did, Why> {
    match did.refused.as_deref() {
        None => Ok(did),
        Some("not_secure") => Err(Why::NotSecure),
        Some("changed") => Err(Why::TypedChanged),
        Some(why @ ("several" | "more" | "password")) => Err(unclear(why)),
        Some(_) => Err(Why::PageChanged),
    }
}

/// Types `parts` of the login into the form, and says from when on.
async fn type_into(
    iii: &IIIClient,
    session: &Session,
    provider: &str,
    doc: &Document,
    login: &str,
    parts: &[Part],
    offer: Option<&str>,
) -> Result<i64, Why> {
    let asked = json!({ "id": login, "origin": doc.origin, "parts": parts });
    let Released(mut values) = ask_provider(iii, provider, "release", asked, CALL_TIMEOUT_MS)
        .await
        .map_err(|unavailable| {
            tracing::info!(code = %unavailable.code, "no login released");
            match unavailable.code.as_str() {
                "LOGIN_NOT_FOR_PAGE" | "PAGE_NOT_SAFE" => Why::OtherSite,
                "LOGIN_PART_MISSING" if parts == [Part::Code] => Why::Code,
                "LOGIN_PART_MISSING" => Why::Missing,
                _ => Why::Provider,
            }
        })?;
    // Exactly what was asked for reaches the page, and nothing beside it.
    values.retain(|name, value| {
        value.as_str().is_some_and(|value| !value.is_empty())
            && parts.iter().any(|part| name_of(*part) == name.as_str())
    });
    if values.len() != parts.len() {
        return Err(Why::Provider);
    }
    for (name, value) in &values {
        if name != "username" {
            let value = value.as_str().unwrap_or_default();
            session.login.keep(&doc.origin, value);
        }
    }
    let mut form = json!({ "origin": doc.origin, "values": values });
    if let Some(offer) = offer {
        form["offer"] = json!(offer);
    }
    let since = now_ms();
    let did = ask_page(session, doc, "fill", form)
        .await
        .map_err(|_| Why::PageChanged)?;
    allowed(did).map(|_| since)
}

async fn send(session: &Session, doc: &Document, parts: &[Part], since: i64) -> Ended {
    if parts == [Part::Code] {
        if sends_itself(session, doc, since).await {
            return Ok(());
        }
    } else {
        // A page that turns its button on once the fields are filled does so now.
        sleep(LOOK_EVERY).await;
    }
    let did = ask_page(
        session,
        doc,
        "submit",
        json!({ "fields": parts, "origin": doc.origin }),
    )
    .await;
    let did = match did {
        Ok(did) => allowed(did)?,
        // A page that sent itself while being typed into is gone by now.
        Err(_) => return Ok(()),
    };
    if did.pressed.as_deref() == Some("enter") {
        crate::functions::press_key(session, "Enter")
            .await
            .map_err(|_| Why::PageChanged)?;
    }
    Ok(())
}

/// Whether the page sends a full code by itself: it has requested something
/// with the code, its form is submitted or goes. A page that only began some
/// request gets longer. Pressing the button as well would send it twice.
async fn sends_itself(session: &Session, doc: &Document, since: i64) -> bool {
    let began = Instant::now();
    loop {
        sleep(LOOK_EVERY).await;
        if session.login.carried.load(Ordering::SeqCst) {
            return true;
        }
        match ask_page::<Look>(session, doc, "look", Value::Null).await {
            Ok(look) if !look.sent && look.fields.contains(&Part::Code) => {}
            _ => return true,
        }
        let waited = began.elapsed();
        let asking = session.pending_requests_since(since) > 0;
        if waited >= ITSELF_WITHIN && (!asking || waited >= ANSWER_WITHIN / 2) {
            return false;
        }
    }
}

/// Waits for the site's answer to a sent form: its next form (a field not
/// typed yet), or `None` once no sign-in form is left.
async fn answer(
    session: &Session,
    sent_from: &str,
    since: i64,
    typed: &[Part],
) -> Result<Option<(Document, Look)>, Why> {
    let until = Instant::now() + ANSWER_WITHIN;
    let (mut gone, mut steady, mut again) = (0, 0, 0);
    let mut asked_again = false;
    while Instant::now() < until {
        sleep(LOOK_EVERY).await;
        // Between two pages there is no answer: that says nothing either way.
        let Ok(doc) = document(session).await else {
            continue;
        };
        let Ok(look) = ask_page::<Look>(session, &doc, "look", Value::Null).await else {
            continue;
        };
        if look.stopped {
            return Err(Why::NotSecure);
        }
        if look.fields.is_empty() {
            (steady, again) = (0, 0);
            if look.captcha {
                return Err(Why::Captcha);
            }
            gone = if look.waiting { 0 } else { gone + 1 };
            // "One moment" is not the end: the site may yet ask for a code.
            if gone >= GONE_LOOKS && session.pending_requests_since(since) == 0 {
                return Ok(None);
            }
            continue;
        }
        gone = 0;
        if left(&look.fields, typed).is_empty() {
            steady = 0;
            asked_again = true;
            // The same fields in a new document: the site sent its form back.
            again = if doc.loader == sent_from {
                0
            } else {
                again + 1
            };
            if again >= STEADY_LOOKS {
                return Err(if look.captcha {
                    Why::Captcha
                } else {
                    Why::AskedAgain
                });
            }
            continue;
        }
        steady += 1;
        if steady >= STEADY_LOOKS {
            return Ok(Some((doc, look)));
        }
    }
    // A page that never stops requesting is judged by what it shows.
    if gone >= GONE_LOOKS {
        return Ok(None);
    }
    Err(if asked_again {
        Why::AskedAgain
    } else {
        Why::TimedOut
    })
}

/// The provider's name from the setting: a plain worker name, or none.
pub fn provider_name(setting: &str) -> Result<&str, String> {
    let name = setting.trim();
    if name.contains("::") || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("login_provider must be a worker name, without `::` or spaces".to_string());
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a login does at a form: its `fills` and `press`, or `None` when it is not offered.
    fn at(
        parts: &[Part],
        with: Option<&str>,
        fields: &[Part],
        buttons: &[&str],
    ) -> Option<(bool, Option<String>)> {
        let login = Login {
            id: "i".into(),
            title: "t".into(),
            username: None,
            parts: parts.to_vec(),
            sign_in_with: with.map(|provider| SignInWith {
                provider: provider.into(),
                account: None,
            }),
        };
        let look = json!({
            "captcha": false, "clicked": null, "fields": fields, "focus": null, "origin": "https://a.example",
            "providers": buttons, "sent": false, "stopped": false, "unclear": null,
            "waiting": false,
        });
        let look: Look = serde_json::from_value(look).expect("a look");
        offer(login, &look).map(|offer| (offer.fills, offer.press))
    }

    #[test]
    fn only_a_connection_named_as_the_console_is_a_person() {
        assert!(is_person(Some("browser:3f")));
        for other in [
            None,
            Some(""),
            Some("browser"),
            Some("harness"),
            Some("mcp-server"),
            // What a session behind rbac-proxy calls itself proves nothing.
            Some("rbac-proxy:3f:browser:3f"),
        ] {
            assert!(!is_person(other), "{other:?}");
        }
        assert!(person().is_err(), "outside any call there is no person");
    }

    #[tokio::test(start_paused = true)]
    async fn a_fill_waits_for_a_running_script_and_not_for_ever() {
        let state = State::default();
        state.scripts.fetch_add(1, Ordering::SeqCst);
        let script = Script(&state);
        let stuck = Filling::start(&state).unwrap_or_else(|_| panic!("free"));
        assert!(stuck.alone().await.is_err());
        drop(stuck);
        assert!(!state.is_private());
        let filling = Filling::start(&state).unwrap_or_else(|_| panic!("free"));
        let (ready, ()) = tokio::join!(filling.alone(), async {
            sleep(Duration::from_millis(500)).await;
            drop(script);
        });
        assert!(ready.is_ok());
        assert!(state.is_private());
        drop(filling);
        assert!(!state.is_private());
    }

    #[test]
    fn what_was_typed_is_taken_out_however_it_is_written() {
        let state = State::default();
        let plain = "a line of the page".to_string();
        assert_eq!(state.without_login(&plain), plain);
        state.keep("https://a.example", "p&ss \"w(rd)");
        for line in [
            "typed p&ss \"w(rd)",
            "https://a.example/?q=p%26ss%20%22w(rd)&x=1",
            "https://a.example/?q=p%26ss%20%22w%28rd%29",
            "https://a.example/?q=p%26ss+%22w%28rd%29",
            "{\"q\":\"p&ss \\\"w(rd)\"}",
            "https://a.example/?q=p&ss%20%22w(rd)",
        ] {
            let kept = state.without_login(line);
            assert!(
                kept.contains("[withheld]") && !kept.contains("rd"),
                "{kept}"
            );
        }
        assert_eq!(state.without_login(&plain), plain);
    }

    #[test]
    fn a_request_with_the_value_typed_last_is_noticed_while_it_is_filled_in() {
        let state = State::default();
        state.keep("https://a.example", "hunter22");
        let body = STANDARD.encode("{\"code\":\"424242\"}");
        let ask = |url: &str| state.saw_request(url, [body.as_bytes()].into_iter());
        ask("https://a.example/verify");
        assert!(!state.carried.load(Ordering::SeqCst), "no fill is running");
        let _filling = Filling::start(&state).unwrap_or_else(|_| panic!("free"));
        ask("https://a.example/verify");
        assert!(!state.carried.load(Ordering::SeqCst), "another value");
        state.keep("https://a.example", "424242");
        ask("https://a.example/verify");
        assert!(state.carried.load(Ordering::SeqCst));
        state.keep("https://a.example", "777777");
        assert!(!state.carried.load(Ordering::SeqCst));
    }

    #[test]
    fn a_page_is_only_asked_about_what_was_typed_at_its_own_origin() {
        let state = State::default();
        state.keep("https://a.example", "one1");
        state.keep("https://b.example", "two2");
        state.keep("https://a.example", "one1");
        let at = |origin| state.values_at(origin);
        assert_eq!(at("https://a.example"), Some(json!({ "values": ["one1"] })));
        assert_eq!(at("https://b.example"), Some(json!({ "values": ["two2"] })));
        assert_eq!(at("https://c.example"), None);
        // One the page itself sent it to may bring it back.
        let body = STANDARD.encode("user=sam&password=one1");
        let sent = |url: &str| state.saw_request(url, [body.as_bytes()].into_iter());
        sent("https://c.example/session?next=/");
        assert_eq!(at("https://c.example"), Some(json!({ "values": ["one1"] })));
        assert_eq!(at("https://d.example"), None);
        // Also after it was typed once more, and sent nowhere this time.
        state.keep("https://a.example", "one1");
        assert_eq!(at("https://c.example"), Some(json!({ "values": ["one1"] })));
    }

    #[test]
    fn a_picture_from_before_the_login_was_gone_is_no_ones_but_the_persons() {
        let state = State::default();
        assert!(!state.pictured(None) && !state.pictured(Some(now_ms())));
        drop(Filling::start(&state).unwrap_or_else(|_| panic!("free")));
        let ended = state.private_ms.load(Ordering::SeqCst);
        assert!(state.pictured(Some(ended)));
        assert!(!state.pictured(Some(ended + 1)));
    }

    #[test]
    fn a_read_counts_only_when_no_login_was_there_from_its_start_to_its_end() {
        let state = State::default();
        let read = Reading::of(&state);
        assert!(read.undisturbed(&state));
        // One typed, sent and gone again before the read ended.
        drop(Filling::start(&state).unwrap_or_else(|_| panic!("free")));
        assert!(!read.undisturbed(&state));
        // One the page brought back meanwhile.
        state.private_ms.store(0, Ordering::SeqCst);
        let read = Reading::of(&state);
        state.note(true);
        assert!(!read.undisturbed(&state));
    }

    #[test]
    fn a_picture_dated_just_after_the_login_was_gone_still_counts_as_showing_it() {
        let state = State::default();
        state.note(true);
        assert!(state.pictured(None), "the page holds it");
        let gone = now_ms();
        state.note(false);
        // Later than the last time the page was asked while it held it, and a little late.
        assert!(state.pictured(Some(gone)) && state.pictured(Some(gone + 13)));
        let ended = state.private_ms.load(Ordering::SeqCst);
        assert!(!state.pictured(Some(ended + 1)));
        // Asked again: it is gone for good, and nothing more is held back.
        state.note(false);
        assert_eq!(state.private_ms.load(Ordering::SeqCst), ended);
    }

    #[test]
    fn a_picture_is_as_old_as_chromium_says_and_never_newer_than_its_publishing() {
        let frame = |timestamp: Option<f64>| -> cdp_page::EventScreencastFrame {
            let mut metadata = json!({
                "offsetTop": 0.0, "pageScaleFactor": 1.0, "deviceWidth": 1.0, "deviceHeight": 1.0,
                "scrollOffsetX": 0.0, "scrollOffsetY": 0.0,
            });
            if let Some(at) = timestamp {
                metadata["timestamp"] = json!(at);
            }
            let frame = json!({ "data": "", "metadata": metadata, "sessionId": 1 });
            serde_json::from_value(frame).expect("a frame")
        };
        assert_eq!(taken_ms(&frame(Some(5.25)), 9_000), 5_250);
        assert_eq!(taken_ms(&frame(Some(9.5)), 9_000), 9_000);
        assert_eq!(taken_ms(&frame(None), 9_000), 9_000);
    }

    #[test]
    fn a_login_fills_or_presses_the_pages_button_or_reminds() {
        let both = [Part::Username, Part::Password];
        let google = Some((false, Some("Google".to_string())));
        let reminds = Some((false, None));
        assert_eq!(at(&both, None, &both, &["Google"]), Some((true, None)));
        assert_eq!(at(&both, None, &[Part::Username], &[]), Some((true, None)));
        assert_eq!(at(&both, None, &[Part::Code], &[]), None);
        // Without a password: the button of its account, or the only one there is.
        assert_eq!(at(&[], Some("google"), &both, &["Apple", "Google"]), google);
        assert_eq!(at(&[Part::Username], None, &both, &["Google"]), google);
        assert_eq!(at(&[], None, &both, &["Apple", "Google"]), reminds);
        assert_eq!(at(&[], Some("Google"), &both, &["Apple"]), reminds);
        assert_eq!(
            at(&[], Some("Twitter"), &both, &["X"]),
            Some((false, Some("X".to_string())))
        );
        assert_eq!(at(&[], Some("Google"), &[Part::Code], &["Google"]), None);
        // What a login lacks is the person's to type: no form is sent in part.
        let all = [Part::Username, Part::Password, Part::Code];
        assert_eq!(at(&[Part::Password], None, &both, &[]), reminds);
        assert_eq!(at(&both, None, &all, &[]), reminds);
        assert_eq!(at(&all, None, &all, &[]), Some((true, None)));
        // A username alone is typed where that is all the form asks for.
        assert_eq!(
            at(&[Part::Username], None, &[Part::Username], &[]),
            Some((true, None))
        );
    }

    #[test]
    fn one_fill_at_a_time_and_the_mark_goes_however_it_ends() {
        let state = State::default();
        let first = Filling::start(&state).unwrap_or_else(|_| panic!("free"));
        state.held.store(true, Ordering::SeqCst);
        assert!(Filling::start(&state).is_err());
        assert!(state.filling.load(Ordering::SeqCst));
        drop(first);
        assert!(!state.filling.load(Ordering::SeqCst));
        // Until the page is asked, it counts as holding the login.
        assert!(state.held.load(Ordering::SeqCst));
        assert!(Filling::start(&state).is_ok());
    }

    #[test]
    fn the_provider_is_a_plain_worker_name() {
        assert_eq!(provider_name(" onepassword ").unwrap(), "onepassword");
        assert_eq!(provider_name("").unwrap(), "");
        assert!(provider_name("a::b").is_err());
        assert!(provider_name("a b").is_err());
    }
}
