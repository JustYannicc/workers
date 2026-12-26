//! What Slack says of the places, the people and the message a call names.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use dashmap::DashMap;
use futures_util::future::join_all;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::handed::{FileRef, Seen, Why};
use super::words::laid_out;
use crate::clients::slack::{self, Credentials, Failed, TokenKind};
use crate::deps::Deps;

/// As many people as are looked up for one line.
pub const PEOPLE: usize = 12;
/// When there are more names than this, they are looked up anew.
const KEPT: usize = 20_000;

/// What a token acts in, and as whom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Team {
    pub id: String,
    pub name: String,
    /// The name of the person or the bot the token belongs to.
    pub user: String,
    pub enterprise: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Public,
    Private,
    /// A direct conversation, with its other person.
    Direct(String),
    /// A direct conversation of several.
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub kind: Kind,
    pub name: String,
    /// Shared with another organisation.
    pub outside: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    /// As Slack shows them, and their full name where it is another one.
    pub name: String,
    pub full: Option<String>,
    pub team: Option<String>,
    pub enterprise: Option<String>,
    pub bot: bool,
    pub guest: bool,
    pub gone: bool,
}

/// A message as it stands now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// The id of who wrote it; an app without one has only a name.
    pub by: Option<String>,
    pub app: Option<String>,
    pub text: String,
    pub edited: Option<String>,
    /// An app wrote it, and Slack never shows that such a message was edited.
    pub by_app: bool,
    /// How many files are in it, and the name of the first one.
    pub files: usize,
    pub file: Option<String>,
    /// Whether it has attachments, previews of links aside.
    pub attached: bool,
    /// What its blocks hold besides words.
    pub holds: Holds,
    /// What else is in it, as a digest: blocks and files.
    pub more: [u8; 32],
}

/// What the blocks of a message hold that its text doesn't show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holds {
    pub pictures: usize,
    pub videos: usize,
    pub tables: usize,
    pub buttons: usize,
    /// Menus, dates and fields.
    pub fields: usize,
    /// Blocks that none of these stand for, and that Slack doesn't make of any text.
    pub laid_out: bool,
}

/// Blocks with nothing in them but what is counted.
const COUNTED: [&str; 6] = [
    "image",
    "video",
    "table",
    "actions",
    "context_actions",
    "input",
];

impl Holds {
    fn of(blocks: &Value) -> Self {
        let mut holds = Self::default();
        for block in blocks.as_array().into_iter().flatten() {
            let kind = block["type"].as_str().unwrap_or_default();
            if kind != "rich_text" {
                let before = holds.many();
                holds.count(block);
                holds.laid_out |= !COUNTED.contains(&kind) || holds.many() == before;
            }
        }
        holds
    }

    fn count(&mut self, value: &Value) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| self.count(item)),
            Value::Object(fields) => {
                match fields.get("type").and_then(Value::as_str) {
                    Some("image") => self.pictures += 1,
                    Some("video") => self.videos += 1,
                    Some("table") => self.tables += 1,
                    Some("button") => self.buttons += 1,
                    _ if fields.contains_key("action_id") => self.fields += 1,
                    _ => {}
                }
                fields.values().for_each(|field| self.count(field));
            }
            _ => {}
        }
    }

    fn many(&self) -> usize {
        self.pictures + self.videos + self.tables + self.buttons + self.fields
    }

    /// `2 pictures and 1 button`, and whether that is more than one thing. None when
    /// there is nothing but words. `whole`: with a word for what isn't counted.
    pub fn words(&self, whole: bool) -> Option<(String, bool)> {
        let all = [
            (self.pictures, "picture"),
            (self.videos, "video"),
            (self.tables, "table"),
            (self.buttons, "button"),
            (self.fields, "field"),
        ];
        let mut named: Vec<String> = all
            .iter()
            .filter(|(many, _)| *many > 0)
            .map(|(many, what)| match many {
                1 => format!("1 {what}"),
                many => format!("{many} {what}s"),
            })
            .collect();
        let beside = whole && self.laid_out && !named.is_empty();
        if beside {
            named.push("other formatted content".into());
        }
        let many = beside || self.many() > 1;
        match named.split_last() {
            Some((last, [])) => Some((last.clone(), many)),
            Some((last, before)) => Some((format!("{} and {last}", before.join(", ")), many)),
            None => self.laid_out.then(|| ("formatted content".into(), false)),
        }
    }
}

/// What a call names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wants {
    /// A conversation's id.
    pub channel: Option<String>,
    pub people: Vec<String>,
    /// The `ts` of a message in `channel`.
    pub message: Option<String>,
    /// What the call writes over in `channel`.
    pub before: Option<Before>,
    /// A file that was handed on, and the name the call gives it.
    pub file: Option<(FileRef, String)>,
}

/// A text of a conversation that is replaced as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    Topic,
    Purpose,
}

impl Before {
    fn field(self) -> &'static str {
        match self {
            Self::Topic => "topic",
            Self::Purpose => "purpose",
        }
    }
}

/// What Slack said, as far as it did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Whose token it goes out with.
    pub sender: Option<TokenKind>,
    pub team: Option<Team>,
    pub channel: Option<Channel>,
    pub people: BTreeMap<String, Person>,
    pub message: Option<Message>,
    /// The text that the call writes over.
    pub before: Option<String>,
    pub file: Option<Seen>,
    /// Why there is no such file.
    pub no_file: Option<Why>,
}

impl Facts {
    /// With what storage said of the file. When it said nothing, what is known of it
    /// stays, or the line says that nobody could look.
    pub fn with_file(mut self, found: Option<Result<Seen, Why>>) -> Self {
        match found {
            Some(Ok(seen)) => self.file = Some(seen),
            None | Some(Err(Why::Away)) => {}
            Some(Err(why)) => self.no_file = Some(why),
        }
        self
    }

    /// Whether a name is missing of what a call `wants`.
    pub fn lacks(&self, wants: &Wants) -> bool {
        let other = match &self.channel {
            Some(Channel {
                kind: Kind::Direct(other),
                ..
            }) => Some(other),
            _ => None,
        };
        let by = self
            .message
            .as_ref()
            .and_then(|message| message.by.as_ref());
        let mut people = wants.people.iter().take(PEOPLE).chain(other).chain(by);
        (wants.channel.is_some() && self.channel.is_none())
            || people.any(|id| !self.people.contains_key(id))
    }

    /// Whether nothing is missing of what a line says of a call that `wants` this.
    pub fn is_all_of(&self, wants: &Wants) -> bool {
        self.sender.is_some()
            && self.team.is_some()
            && !self.lacks(wants)
            && (wants.message.is_none() || self.message.is_some())
            && (wants.before.is_none() || self.before.is_some())
            && (wants.file.is_none() || self.file.is_some())
    }

    /// The same with the texts as digests: what is remembered of a line keeps
    /// nobody's words.
    pub fn folded(mut self) -> Self {
        let digest = |text: &mut String| {
            let digest = Sha256::digest(&*text);
            *text = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        };
        if let Some(message) = &mut self.message {
            digest(&mut message.text);
            // The digest of the files' ids is in `more`.
            message.file = None;
        }
        if let Some(before) = &mut self.before {
            digest(before);
        }
        if let Some(page) = self.file.as_mut().and_then(|file| file.page.as_mut()) {
            digest(page);
        }
        self
    }

    /// What is no longer as it was `shown`, in words; none when all of it is. Both
    /// are [`Self::folded`].
    pub fn differs(&self, shown: &Facts) -> Option<&'static str> {
        fn moved<T: PartialEq>(now: Option<&T>, shown: Option<&T>) -> Option<bool> {
            shown.filter(|_| now != shown).map(|_| now.is_none())
        }
        let either = |gone: bool, unread, changed| if gone { unread } else { changed };
        if moved(self.sender.as_ref(), shown.sender.as_ref()).is_some() {
            return Some("it would go out as somebody else");
        }
        if let Some(gone) = moved(self.team.as_ref(), shown.team.as_ref()) {
            return Some(either(
                gone,
                "the workspace can't be read again",
                "the workspace is another one, or the account in it",
            ));
        }
        if let Some(gone) = moved(self.channel.as_ref(), shown.channel.as_ref()) {
            return Some(either(
                gone,
                "the conversation can't be read again",
                "the conversation has another name, or others can read it",
            ));
        }
        if let Some(gone) = moved(self.message.as_ref(), shown.message.as_ref()) {
            return Some(either(
                gone,
                "the message it is about can't be read again",
                "the message it is about was changed",
            ));
        }
        if let Some(gone) = moved(self.before.as_ref(), shown.before.as_ref()) {
            return Some(either(
                gone,
                "what it writes over can't be read again",
                "what it writes over was changed",
            ));
        }
        if let Some(gone) = moved(self.file.as_ref(), shown.file.as_ref()) {
            return Some(either(
                gone,
                "the file can't be read again",
                "the file, or what is known of it, is another one",
            ));
        }
        shown.people.iter().find_map(|(id, person)| {
            let gone = moved(self.people.get(id), Some(person))?;
            Some(either(
                gone,
                "a person it names can't be read again",
                "a person it names has another name or standing",
            ))
        })
    }
}

/// Names that Slack gave before, for a line that has no time to ask: by the
/// token that may see them, and the id. An old one does no harm, since a call
/// looks again before it does anything.
#[derive(Default)]
pub struct Names {
    teams: DashMap<[u8; 32], Team>,
    channels: DashMap<([u8; 32], String), Channel>,
    people: DashMap<([u8; 32], String), Person>,
}

/// Which token it is, without the token.
fn place(creds: &Credentials) -> [u8; 32] {
    Sha256::new()
        .chain_update(&creds.api_base)
        .chain_update([0])
        .chain_update(&creds.token)
        .finalize()
        .into()
}

fn keep<K: std::hash::Hash + Eq, V>(map: &DashMap<K, V>, key: K, value: V) {
    if map.len() >= KEPT {
        map.clear();
    }
    map.insert(key, value);
}

impl Names {
    /// Keep the names in an answer that somebody asked Slack for.
    pub fn learn(&self, creds: &Credentials, method: &str, answer: &Value) {
        let list = |field: &str| answer[field].as_array().cloned().unwrap_or_default();
        let (channels, people) = match method {
            "conversations.list" | "users.conversations" => (list("channels"), Vec::new()),
            "conversations.info" => (vec![answer["channel"].clone()], Vec::new()),
            "users.list" => (Vec::new(), list("members")),
            "users.info" | "users.lookupByEmail" => (Vec::new(), vec![answer["user"].clone()]),
            _ => return,
        };
        let at = place(creds);
        for row in &channels {
            if let (Some(id), Some(channel)) = (row["id"].as_str(), channel_of(row)) {
                keep(&self.channels, (at, id.to_string()), channel);
            }
        }
        for row in &people {
            if let (Some(id), Some(person)) = (row["id"].as_str(), person_of(row)) {
                keep(&self.people, (at, id.to_string()), person);
            }
        }
    }

    /// What is known of a call before Slack is asked.
    pub fn known(&self, creds: &Credentials, wants: &Wants) -> Facts {
        let at = place(creds);
        let key = |id: &String| (at, id.clone());
        let mut facts = Facts {
            sender: Some(creds.kind),
            team: self.teams.get(&at).map(|team| team.clone()),
            ..Facts::default()
        };
        if let Some(id) = &wants.channel {
            facts.channel = self.channels.get(&key(id)).map(|channel| channel.clone());
        }
        let partner = match &facts.channel {
            Some(Channel {
                kind: Kind::Direct(id),
                ..
            }) => Some(id.clone()),
            _ => None,
        };
        for id in wants.people.iter().take(PEOPLE).chain(&partner) {
            if let Some(person) = self.people.get(&key(id)) {
                facts.people.insert(id.clone(), person.clone());
            }
        }
        facts
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    (!text.trim().is_empty()).then(|| text.to_string())
}

fn channel_of(row: &Value) -> Option<Channel> {
    let is = |field: &str| row[field] == true;
    let kind = if is("is_im") {
        Kind::Direct(text(&row["user"])?)
    } else if is("is_mpim") {
        Kind::Group
    } else if is("is_private") || is("is_group") {
        Kind::Private
    } else if is("is_channel") {
        Kind::Public
    } else {
        return None;
    };
    let name = match kind {
        Kind::Direct(_) => String::new(),
        _ => text(&row["name"])?,
    };
    Some(Channel {
        kind,
        name,
        outside: is("is_ext_shared"),
    })
}

fn person_of(row: &Value) -> Option<Person> {
    let is = |field: &str| row[field] == true;
    let profile = &row["profile"];
    let full = text(&profile["real_name"]).or_else(|| text(&row["real_name"]));
    let name = text(&profile["display_name"]).or_else(|| full.clone())?;
    Some(Person {
        full: full.filter(|full| *full != name),
        name,
        team: text(&row["team_id"]),
        enterprise: text(&row["enterprise_user"]["enterprise_id"]),
        bot: is("is_bot"),
        guest: is("is_restricted") || is("is_ultra_restricted"),
        gone: is("deleted"),
    })
}

/// The message `ts` in an answer: Slack puts the first one of its thread before it.
fn message_of(answer: &Value, ts: &str) -> Option<Message> {
    let all = answer["messages"].as_array()?;
    let row = all.iter().find(|row| row["ts"] == ts)?;
    let files = row["files"].as_array().into_iter().flatten();
    let files: Vec<&Value> = files.collect();
    let ids: Vec<&Value> = files.iter().map(|file| &file["id"]).collect();
    let more = json!([row["blocks"], ids]).to_string();
    let first = files.first();
    let file = first.and_then(|file| text(&file["name"]).or_else(|| text(&file["title"])));
    // Slack makes a preview by itself, and a shared message is no preview.
    let is_preview = |one: &Value| {
        one["is_share"] != true
            && ["from_url", "original_url"]
                .iter()
                .any(|at| one[at].is_string())
    };
    let attached = row["attachments"].as_array().into_iter().flatten();
    let attached = attached.filter(|one| !is_preview(one)).count() > 0;
    let name = text(&row["username"]).or_else(|| text(&row["bot_profile"]["name"]));
    // An app can say everything in blocks or attachments.
    let words = text(&row["text"]).or_else(|| {
        let laid_out = |field: &str| laid_out(&row[field]).map(|(words, _)| words);
        laid_out("blocks").or_else(|| laid_out("attachments"))
    });
    Some(Message {
        by: text(&row["user"]),
        app: name,
        text: words.unwrap_or_default(),
        edited: text(&row["edited"]["ts"]),
        by_app: row["bot_id"].is_string(),
        files: files.len(),
        file,
        attached,
        holds: Holds::of(&row["blocks"]),
        more: Sha256::digest(more).into(),
    })
}

/// Ask Slack for all of it, into `facts` as each answer comes: whoever stops
/// waiting has what was there by then. What Slack doesn't say stays out. The answer
/// is how long to wait when Slack took too many requests to say all of it.
pub async fn look(
    deps: &Deps,
    creds: &Credentials,
    wants: &Wants,
    facts: &Mutex<Facts>,
) -> Option<Duration> {
    let names = &deps.said.names;
    let at = place(creds);
    let put = |change: &dyn Fn(&mut Facts)| {
        change(&mut facts.lock().unwrap_or_else(|broken| broken.into_inner()));
    };
    put(&|facts| facts.sender = Some(creds.kind));
    let limited = Mutex::new(None);
    let ask = |method: &'static str, params: Value| {
        let limited = &limited;
        async move {
            let answer = slack::ask_with(deps, creds, method, params).await;
            if let Err(Failed::Limited { wait, .. }) = &answer {
                let mut longest = limited.lock().unwrap_or_else(|broken| broken.into_inner());
                *longest = (*longest).max(Some(*wait));
            }
            // The line says that it is missing, and a call that needs it does nothing.
            let told = |error: &Failed| tracing::debug!(%error, "a name for the line was not read");
            answer.inspect_err(told).ok()
        }
    };
    let ask = &ask;
    let team = async {
        // A token is of one account, for good.
        let known = names.teams.get(&at).map(|team| team.clone());
        let team = match known {
            Some(team) => Some(team),
            None => ask("auth.test", json!({}))
                .await
                .and_then(|answer| team_of(&answer)),
        };
        if let Some(team) = &team {
            names.teams.insert(at, team.clone());
        }
        put(&|facts| facts.team = team.clone());
    };
    let person = |id: String| async move {
        let answer = ask("users.info", json!({ "user": id })).await;
        let person = answer.as_ref().and_then(|answer| {
            names.learn(creds, "users.info", answer);
            person_of(&answer["user"])
        });
        put(&|facts| {
            match &person {
                Some(person) => facts.people.insert(id.clone(), person.clone()),
                None => facts.people.remove(&id),
            };
        });
    };
    let channel = async {
        let Some(id) = &wants.channel else { return };
        let answer = ask("conversations.info", json!({ "channel": id })).await;
        let channel = answer.as_ref().and_then(|answer| {
            names.learn(creds, "conversations.info", answer);
            channel_of(&answer["channel"])
        });
        let before = wants.before.and_then(|before| {
            let row = &answer.as_ref()?["channel"][before.field()];
            Some(row["value"].as_str()?.to_string())
        });
        put(&|facts| {
            facts.channel = channel.clone();
            facts.before = before.clone();
        });
        if let Some(Channel {
            kind: Kind::Direct(other),
            ..
        }) = channel
        {
            person(other).await;
        }
    };
    let message = async {
        let (Some(channel), Some(ts)) = (&wants.channel, &wants.message) else {
            return;
        };
        let params = json!({ "channel": channel, "ts": ts, "oldest": ts, "latest": ts,
            "inclusive": true, "limit": 2 });
        let answer = ask("conversations.replies", params).await;
        let message = answer.and_then(|answer| message_of(&answer, ts));
        put(&|facts| facts.message = message.clone());
        if let Some(by) = message.and_then(|message| message.by) {
            person(by).await;
        }
    };
    let people = join_all(wants.people.iter().take(PEOPLE).cloned().map(person));
    tokio::join!(team, channel, message, people);
    limited
        .into_inner()
        .unwrap_or_else(|broken| broken.into_inner())
}

/// What storage says of the file a call names, if it names one.
pub async fn look_at_file(deps: &Deps, wants: &Wants) -> Option<Result<Seen, Why>> {
    let (file, name) = wants.file.as_ref()?;
    Some(deps.files.get()?.look(file, name).await)
}

fn team_of(answer: &Value) -> Option<Team> {
    Some(Team {
        id: text(&answer["team_id"])?,
        name: text(&answer["team"])?,
        user: text(&answer["user"])?,
        enterprise: text(&answer["enterprise_id"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_told_by_what_slack_says_of_it() {
        let of = |more: Value| {
            let mut row = json!({ "id": "C1", "name": "general" });
            row.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            channel_of(&row)
        };
        let kind = |more| of(more).map(|channel| channel.kind);
        assert_eq!(kind(json!({ "is_channel": true })), Some(Kind::Public));
        let private = json!({ "is_channel": true, "is_private": true });
        assert_eq!(kind(private), Some(Kind::Private));
        assert_eq!(
            kind(json!({ "is_mpim": true, "is_private": true })),
            Some(Kind::Group)
        );
        let direct = json!({ "is_im": true, "user": "U1" });
        assert_eq!(kind(direct), Some(Kind::Direct("U1".into())));
        // Without its person, or a sign of what it is, nothing is claimed.
        assert_eq!(of(json!({ "is_im": true })), None);
        assert_eq!(of(json!({})), None);
        assert!(
            of(json!({ "is_channel": true, "is_ext_shared": true }))
                .unwrap()
                .outside
        );
    }

    #[test]
    fn what_blocks_hold_besides_words_is_counted() {
        let picture = json!({ "type": "image", "image_url": "https://a.example/x.png" });
        let button = json!({ "type": "button", "action_id": "a",
            "text": { "type": "plain_text", "text": "Yes" } });
        let menu = json!({ "type": "static_select", "action_id": "b", "options": [] });
        let section = json!({ "type": "section", "text": { "type": "mrkdwn", "text": "Hi" } });
        let mut beside = section.clone();
        beside["accessory"] = picture.clone();
        let words = |blocks: Value| Holds::of(&blocks).words(true);
        let said = |words: &str, many| Some((words.to_string(), many));
        // Slack makes such a block of every text that a person writes.
        let typed = json!({ "type": "rich_text", "elements": [] });
        assert_eq!(words(json!([typed])), None);
        assert_eq!(words(Value::Null), None);
        assert_eq!(words(json!([picture])), said("1 picture", false));
        assert_eq!(words(json!([&section])), said("formatted content", false));
        let actions = json!({ "type": "actions", "elements": [button, menu] });
        let all = json!([picture, picture, actions]);
        assert_eq!(words(all), said("2 pictures, 1 button and 1 field", true));
        // What isn't counted has its word too, where there is room for it.
        let chart = json!({ "type": "data_visualization", "title": "Sales" });
        for other in [section, chart, json!({ "type": "actions", "elements": [] })] {
            let both = json!([{ "type": "actions", "elements": [button] }, other]);
            assert_eq!(
                words(both.clone()),
                said("1 button and other formatted content", true)
            );
            assert_eq!(Holds::of(&both).words(false), said("1 button", false));
        }
        assert_eq!(
            words(json!([beside])),
            said("1 picture and other formatted content", true)
        );
    }

    #[test]
    fn a_reply_is_found_behind_the_first_message_of_its_thread() {
        let answer = json!({ "messages": [
            { "ts": "1.1", "user": "U1", "text": "First" },
            { "ts": "1.2", "user": "U2", "text": "Second", "edited": { "ts": "1.3" } }
        ] });
        let found = message_of(&answer, "1.2").unwrap();
        assert_eq!((found.by.as_deref(), &*found.text), (Some("U2"), "Second"));
        assert_eq!(found.edited.as_deref(), Some("1.3"));
        assert_eq!(message_of(&answer, "1.4"), None);
        let blocks = json!([{ "type": "section", "text": { "type": "mrkdwn", "text": "Pay?" } }]);
        let answer = json!({ "messages": [{ "ts": "1.1", "text": "", "blocks": blocks }] });
        assert_eq!(message_of(&answer, "1.1").unwrap().text, "Pay?");
    }

    #[test]
    fn what_lies_in_a_message_is_counted_and_previews_are_not() {
        let of = |more: Value| {
            let mut row = json!({ "ts": "1.1", "user": "U1", "text": "Look" });
            row.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            message_of(&json!({ "messages": [row] }), "1.1").unwrap()
        };
        let files = json!([{ "id": "F1", "name": "contract.pdf" }, { "id": "F2" }]);
        let two = of(json!({ "files": files }));
        assert_eq!((two.files, two.file.as_deref()), (2, Some("contract.pdf")));
        // A file of another organisation may come without its name.
        let one = of(json!({ "files": [{ "id": "F1", "mode": "file_access" }] }));
        assert_eq!((one.files, one.file), (1, None));
        let attached = |one: Value| of(json!({ "attachments": [one] })).attached;
        assert!(attached(json!({ "title": "Invoice" })));
        assert!(attached(
            json!({ "is_share": true, "from_url": "https://x.example" })
        ));
        assert!(!attached(
            json!({ "from_url": "https://x.example", "title": "Page" })
        ));
        assert!(!of(json!({})).attached && !of(json!({})).by_app);
        assert!(of(json!({ "bot_id": "B1" })).by_app);
        // Nobody's words are kept.
        let facts = Facts {
            message: Some(two),
            before: Some("Old".into()),
            ..Facts::default()
        };
        let kept = format!("{:?}", facts.folded());
        for word in ["Look", "contract", "Old"] {
            assert!(!kept.contains(word), "{kept}");
        }
    }

    #[test]
    fn only_what_was_shown_has_to_be_the_same() {
        let channel = |name: &str, outside| Channel {
            kind: Kind::Public,
            name: name.into(),
            outside,
        };
        let facts = |channel| Facts {
            channel,
            ..Facts::default()
        };
        let shown = facts(Some(channel("general", false)));
        assert_eq!(shown.differs(&shown), None);
        for now in [channel("other", false), channel("general", true)] {
            assert!(
                facts(Some(now))
                    .differs(&shown)
                    .unwrap()
                    .contains("another name")
            );
        }
        assert!(
            facts(None)
                .differs(&shown)
                .unwrap()
                .contains("can't be read")
        );
        // The line said that it is not known.
        assert_eq!(shown.differs(&facts(None)), None);
        let sent_by = |sender| Facts {
            sender,
            ..Facts::default()
        };
        let bot = sent_by(Some(TokenKind::Bot));
        let why = bot.differs(&sent_by(Some(TokenKind::User))).unwrap();
        assert!(why.contains("somebody else"), "{why}");
        assert_eq!(bot.differs(&sent_by(None)), None);
    }
}
