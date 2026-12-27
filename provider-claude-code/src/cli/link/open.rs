//! The Claude Code a conversation talks to over the stream, as `pane.rs` is its
//! terminal when it runs as a background session: what was sent to it, for
//! which turn of the Chat's, and what became of it.

use super::connection::{Failed, Link};
use super::message::{When, user};
use super::own_skills::{Named, named};
use super::process::Running;
use super::turns::{End, Id, Step, Turns};
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long Claude Code has to end by itself, and again after a signal.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long it has to take a Stop: a little less than the turn waits for it, so
/// the next message finds this one ending.
const STOP: Duration = Duration::from_millis(crate::cli::turns::CANCEL_GRACE_MS - 500);

/// How many messages wait at most for their line in the transcript.
const MOST_SAID: usize = 256;

/// The messages sent for a turn of the Chat's whose line in the transcript was
/// not read yet, by the id both have (seen on 2.1.358). They outlive their
/// connection: a line may be read once that ended, and another turn began.
#[derive(Debug, Default, Clone)]
pub struct Said(Arc<Mutex<VecDeque<(String, String)>>>);

impl Said {
    fn lock(&self) -> MutexGuard<'_, VecDeque<(String, String)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn note(&self, uuid: &str, turn: &str) {
        let mut said = self.lock();
        said.push_back((uuid.into(), turn.into()));
        let over = said.len().saturating_sub(MOST_SAID);
        said.drain(..over);
    }

    /// The turn the message `uuid` was sent for, once.
    pub fn take(&self, uuid: &str) -> Option<String> {
        let mut said = self.lock();
        let at = said.iter().position(|(own, _)| own == uuid)?;
        said.remove(at).map(|(_, turn)| turn)
    }
}

/// The open connections, by conversation.
#[derive(Debug, Default)]
pub struct Links {
    open: Mutex<HashMap<String, Arc<Open>>>,
    pub said: Said,
}

impl Links {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<Open>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, id: &str) -> Option<Arc<Open>> {
        self.lock().get(id).cloned()
    }

    pub fn set(&self, id: &str, open: Arc<Open>) {
        self.lock().insert(id.into(), open);
    }

    pub fn take(&self, id: &str) -> Option<Arc<Open>> {
        self.lock().remove(id)
    }

    /// Takes `open` out, unless a later one is in its place.
    pub fn drop_ended(&self, id: &str, open: &Arc<Open>) {
        let mut links = self.lock();
        if links.get(id).is_some_and(|now| Arc::ptr_eq(now, open)) {
            links.remove(id);
        }
    }

    /// Kills them all: the worker stops, and none can outlive its pipes.
    pub fn kill(&self) {
        for (_, open) in self.lock().drain() {
            if let Ok(mut running) = open.running.try_lock() {
                running.take();
            }
        }
    }
}

/// A message on its way, or being answered.
#[derive(Debug)]
struct Sent {
    /// The Chat's turn it was sent for; none for one sent into a turn.
    turn: Option<String>,
    /// A text, or blocks.
    content: Value,
    /// It went out a second time already.
    again: bool,
    /// The person stopped the turn it was sent for.
    stopped: bool,
}

#[derive(Debug, Default)]
struct Course {
    turns: Turns,
    sent: HashMap<String, Sent>,
    /// The Chat's turn whose message Claude read into the answer it was giving
    /// already: that answer is this turn's now.
    joined: Option<String>,
    /// The permission mode Claude Code runs in, once it said so.
    mode: Option<String>,
    said: Said,
    /// The Chat is being told what [`Open::read`] found.
    telling: bool,
}

impl Course {
    /// Notes the message, for the line that carries it.
    fn send(&mut self, sent: Sent) -> Value {
        // Claude Code passes over an id its session already has.
        let uuid = uuid::Uuid::new_v4().to_string();
        let when = match &sent.turn {
            Some(turn) => {
                self.said.note(&uuid, turn);
                self.turns.sent(&uuid);
                When::Later
            }
            None => {
                self.turns.steered(&uuid);
                When::Next
            }
        };
        let line = user(sent.content.clone(), &uuid, when);
        self.sent.insert(uuid, sent);
        line
    }

    /// What the steps mean for the Chat, and the lines that go out for them.
    fn follow(&mut self, steps: Vec<Step>) -> (Vec<News>, Vec<Value>) {
        let (mut news, mut lines) = (Vec::new(), Vec::new());
        for step in steps {
            match step {
                Step::Ended(id, end) => {
                    let turn = match &id {
                        Id::Message(uuid) => self.sent.remove(uuid).and_then(|sent| sent.turn),
                        Id::Own(_) => None,
                    };
                    news.push(News::Ended(self.joined.take().or(turn), end));
                }
                Step::Read(uuid) => {
                    let turn = self.sent.remove(&uuid).and_then(|sent| sent.turn);
                    self.joined = turn.or(self.joined.take());
                }
                Step::Unread(uuid) => match self.sent.remove(&uuid) {
                    Some(sent) if sent.stopped => {
                        news.push(News::Ended(sent.turn, End::Stopped { by_person: true }));
                    }
                    Some(sent) if !sent.again => {
                        lines.push(self.send(Sent {
                            again: true,
                            ..sent
                        }));
                    }
                    Some(sent) => news.push(News::Lost(sent.turn)),
                    None => {}
                },
                Step::Again {
                    attempt,
                    of,
                    wait_ms,
                } => tracing::info!(attempt, of, wait_ms, "Claude Code asks the provider again"),
                Step::Began(_) | Step::Said(_) => {}
            }
        }
        (news, lines)
    }
}

/// What the Chat has to know.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// A turn of Claude Code's ended: the Chat's turn it answered, or none for
    /// one Claude Code began by itself.
    Ended(Option<String>, End),
    /// Claude Code runs in this permission mode from here on.
    Mode(String),
    /// Claude Code never read a message, sent twice: the one of this turn, or
    /// one sent into a turn.
    Lost(Option<String>),
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

#[derive(Debug)]
pub struct Open {
    pub link: Link,
    course: Mutex<Course>,
    running: tokio::sync::Mutex<Option<Running>>,
    ending: AtomicBool,
    /// The person's skills Claude Code has itself.
    pub skills: Vec<Named>,
}

impl Open {
    pub fn new(running: Running, said: Said) -> Self {
        Self {
            link: running.link.clone(),
            course: Mutex::new(Course {
                mode: text(&running.about["current_permission_mode"]),
                said,
                ..Course::default()
            }),
            skills: named(&running.about),
            running: tokio::sync::Mutex::new(Some(running)),
            ending: AtomicBool::new(false),
        }
    }

    fn course(&self) -> MutexGuard<'_, Course> {
        self.course.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends the message of the Chat's turn `turn`, or, with none, one into the
    /// running turn. False when it is no longer `wanted`: asked under the lock,
    /// which [`Open::stop`] takes too, so a Stop finds the message or keeps it
    /// back.
    pub fn say(
        &self,
        turn: Option<&str>,
        content: impl Into<Value>,
        wanted: impl FnOnce() -> bool,
    ) -> Result<bool, Failed> {
        let mut course = self.course();
        if !wanted() {
            return Ok(false);
        }
        if self.ending() {
            return Err(Failed::Gone);
        }
        let line = course.send(Sent {
            turn: turn.map(str::to_string),
            content: content.into(),
            again: false,
            stopped: false,
        });
        self.link.write(line).map(|()| true)
    }

    /// Whether the message of the Chat's turn `turn` still waits for its answer.
    #[cfg(test)]
    pub fn waits(&self, turn: &str) -> bool {
        let course = self.course();
        let sent = course.sent.values().map(|sent| &sent.turn);
        sent.chain([&course.joined])
            .any(|own| own.as_deref() == Some(turn))
    }

    /// Stops what runs, for the person. A message sent into it that Claude did
    /// not read runs after it, as in the terminal.
    /// What is sent from here on is not stopped, however late this is awaited.
    pub fn stop(&self) -> impl Future<Output = Result<Value, Failed>> + use<> {
        let mut course = self.course();
        course.turns.stop();
        for sent in course.sent.values_mut() {
            sent.stopped = sent.turn.is_some();
        }
        let link = self.link.clone();
        let fields = Map::from_iter([("cancel_queued".to_string(), Value::Bool(true))]);
        async move { link.ask("interrupt", fields, STOP).await }
    }

    /// Whether what [`Open::stop`] was called for still runs, or waits.
    pub fn stopping(&self) -> bool {
        let course = self.course();
        course.turns.stopping() || course.sent.values().any(|sent| sent.stopped)
    }

    /// The answer to a card ends the turn that asked, with no [`Open::stop`].
    pub fn cut_short(&self) {
        self.course().turns.cut_short();
    }

    /// The permission mode Claude Code runs in, as it said last.
    pub fn mode(&self) -> Option<String> {
        self.course().mode.clone()
    }

    /// Whether Claude Code answers a message, or has one to answer.
    pub fn at_work(&self) -> bool {
        self.course().turns.running()
    }

    /// Whether Claude Code is through with everything, and the Chat knows
    /// ([`Open::told`]): the next message is not taken for one before it.
    pub fn free(&self) -> bool {
        let course = self.course();
        !course.telling && !course.turns.running()
    }

    /// The Chat knows what [`Open::read`] found.
    pub fn told(&self) {
        self.course().telling = false;
    }

    /// Takes in what Claude Code said. A message it dropped unread goes out
    /// again.
    pub fn read(&self, message: &Value) -> Vec<News> {
        let mut course = self.course();
        let steps = course.turns.read(message);
        let (mut news, lines) = course.follow(steps);
        let mode = text(&message["permissionMode"]);
        if mode.is_some() && mode != course.mode {
            course.mode.clone_from(&mode);
            news.extend(mode.map(News::Mode));
        }
        for line in lines {
            let _ = self.link.write(line);
        }
        course.telling = !news.is_empty();
        news
    }

    /// Claude Code is gone: nothing goes out again.
    pub fn gone(&self) -> Vec<News> {
        let mut course = self.course();
        let steps = course.turns.gone();
        for sent in course.sent.values_mut() {
            sent.again = true;
        }
        course.follow(steps).0
    }

    /// Ends Claude Code and waits until it is gone, also when somebody else
    /// began that.
    pub async fn end(&self) {
        self.ending.store(true, Ordering::SeqCst);
        let mut running = self.running.lock().await;
        if let Some(running) = running.take() {
            running.end(PATIENCE).await;
        }
    }

    /// Whether [`Open::end`] was called: nothing new goes to this one.
    pub fn ending(&self) -> bool {
        self.ending.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::link::connection::{Event, connect};
    use serde_json::json;
    use tokio::io::{AsyncBufReadExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf};
    use tokio::sync::mpsc::UnboundedReceiver;

    struct Claude {
        open: Open,
        said: Lines<BufReader<ReadHalf<DuplexStream>>>,
        _says: WriteHalf<DuplexStream>,
        _events: UnboundedReceiver<Event>,
    }

    impl Claude {
        fn new() -> Self {
            let (ours, theirs) = tokio::io::duplex(1 << 16);
            let (reader, writer) = tokio::io::split(ours);
            let (said, says) = tokio::io::split(theirs);
            let (link, events) = connect(reader, writer);
            let open = Open {
                link,
                course: Mutex::default(),
                running: tokio::sync::Mutex::new(None),
                ending: AtomicBool::new(false),
                skills: Vec::new(),
            };
            Self {
                open,
                said: BufReader::new(said).lines(),
                _says: says,
                _events: events,
            }
        }

        /// The id, the text and the priority of the next message sent.
        async fn heard(&mut self) -> (String, String, Option<String>) {
            let line = self.said.next_line().await.unwrap().unwrap();
            let line: Value = serde_json::from_str(&line).unwrap();
            let text = |value: &Value| value.as_str().map(str::to_string);
            (
                text(&line["uuid"]).unwrap(),
                text(&line["message"]["content"]).unwrap(),
                text(&line["priority"]),
            )
        }

        fn state(&self, uuid: &str, state: &str) -> Vec<News> {
            let kind = "command_lifecycle";
            let news = json!({ "type": kind, "command_uuid": uuid, "state": state });
            self.open.read(&news)
        }

        fn result(&self, uuid: &str) -> Vec<News> {
            self.open.read(&json!({
                "type": "result", "subtype": "success", "is_error": false, "result": "ok",
                "num_turns": 1, "user_message_uuids": [uuid],
            }))
        }
    }

    #[tokio::test]
    async fn an_end_names_the_turn_its_message_was_sent_for() {
        let mut claude = Claude::new();
        assert!(!claude.open.at_work());
        claude.open.say(Some("t1"), "bake", || true).unwrap();
        assert!(claude.open.at_work() && claude.open.waits("t1"));
        let (uuid, text, priority) = claude.heard().await;
        assert_eq!((text.as_str(), priority), ("bake", None));
        assert!(claude.state(&uuid, "started").is_empty());
        assert_eq!(
            claude.result(&uuid),
            [News::Ended(Some("t1".into()), End::Done)]
        );
        assert!(!claude.open.at_work());
        // Until the Chat knows, the next one waits.
        assert!(!claude.open.free());
        claude.open.told();
        assert!(claude.open.free());
        assert!(claude.open.course().sent.is_empty());
        // Kept back: its turn was stopped, or Claude Code is ending.
        assert_eq!(claude.open.say(Some("t2"), "bake", || false), Ok(false));
        assert!(!claude.open.at_work());
        claude.open.end().await;
        assert!(claude.open.say(Some("t2"), "bake", || true).is_err());
    }

    // Prevents: a message sent while Claude worked getting lost, or going out
    // for ever.
    #[tokio::test]
    async fn a_message_dropped_unread_goes_out_once_more_under_a_new_id() {
        let mut claude = Claude::new();
        claude.open.say(Some("t1"), "bake", || true).unwrap();
        let (first, ..) = claude.heard().await;
        claude.state(&first, "started");
        claude.open.say(None, "with rye", || true).unwrap();
        let (steered, _, priority) = claude.heard().await;
        assert_eq!(priority.as_deref(), Some("next"));

        assert!(claude.state(&steered, "cancelled").is_empty());
        let (again, text, _) = claude.heard().await;
        assert_eq!(text, "with rye");
        assert_ne!(again, steered);
        assert_eq!(claude.state(&again, "cancelled"), [News::Lost(None)]);
    }

    // Prevents: a turn that never ends, because Claude read its message into the
    // answer to the one before.
    #[tokio::test]
    async fn an_answer_to_two_messages_ends_the_later_ones_turn() {
        let mut claude = Claude::new();
        claude.open.say(Some("t1"), "bake", || true).unwrap();
        let (first, ..) = claude.heard().await;
        claude.state(&first, "started");
        claude.open.say(Some("t2"), "with rye", || true).unwrap();
        let (second, ..) = claude.heard().await;
        assert!(claude.state(&second, "started").is_empty());
        assert!(claude.open.waits("t2"));
        assert_eq!(
            claude.result(&first),
            [News::Ended(Some("t2".into()), End::Done)]
        );
        assert!(!claude.open.waits("t2") && !claude.open.at_work());
    }

    // Prevents: a Stop before Claude began sending the stopped message again.
    #[tokio::test]
    async fn a_stopped_message_ends_its_turn_and_one_sent_into_it_goes_on() {
        let mut claude = Claude::new();
        claude.open.say(Some("t1"), "bake", || true).unwrap();
        let (first, ..) = claude.heard().await;
        claude.open.say(None, "with rye", || true).unwrap();
        let (steered, ..) = claude.heard().await;
        // Its answer never comes here: what is written before it counts.
        let stop = tokio::time::timeout(Duration::from_millis(50), claude.open.stop());
        assert!(stop.await.is_err());
        let line = claude.said.next_line().await.unwrap().unwrap();
        let line: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            line["request"],
            json!({ "subtype": "interrupt", "cancel_queued": true })
        );

        assert_eq!(
            claude.state(&first, "cancelled"),
            [News::Ended(
                Some("t1".into()),
                End::Stopped { by_person: true }
            )]
        );
        assert!(claude.state(&steered, "cancelled").is_empty());
        assert_eq!(claude.heard().await.1, "with rye");
    }

    // Prevents: a composer that goes on showing the mode a card just changed.
    #[tokio::test]
    async fn a_change_of_the_mode_is_told_once() {
        let claude = Claude::new();
        assert_eq!(claude.open.mode(), None);
        let says = |kind: &str, mode: &str| {
            let news = json!({ "type": "system", "subtype": kind, "permissionMode": mode });
            claude.open.read(&news)
        };
        assert_eq!(says("init", "default"), [News::Mode("default".into())]);
        assert!(says("init", "default").is_empty());
        assert_eq!(
            says("status", "acceptEdits"),
            [News::Mode("acceptEdits".into())]
        );
        assert_eq!(claude.open.mode().as_deref(), Some("acceptEdits"));
    }

    #[tokio::test]
    async fn an_end_of_claude_code_ends_its_turn_and_sends_nothing() {
        let mut claude = Claude::new();
        claude.open.say(Some("t1"), "bake", || true).unwrap();
        let (uuid, ..) = claude.heard().await;
        // Never begun: the turn's message was not read.
        assert_eq!(claude.open.gone(), [News::Lost(Some("t1".into()))]);
        claude.open.say(Some("t2"), "bake", || true).unwrap();
        let (second, ..) = claude.heard().await;
        assert_ne!(uuid, second);
        claude.state(&second, "started");
        let news = claude.open.gone();
        assert!(
            matches!(&news[..], [News::Ended(Some(turn), End::Failed(_))] if turn == "t2"),
            "{news:?}"
        );
    }
}
