//! The lines of the calls that open, make, change or close a conversation.

use super::calls::{Asks, misnamed};
use super::line::{Line, whole};
use super::look::{Before, Channel, Kind, PEOPLE, Wants};
use super::say::{Say, plain};
use super::words::is_person;
use crate::functions::conversations::{
    ARCHIVE_ID, ChannelReq, CreateReq, InviteReq, OpenReq, SetPurposeReq, SetTopicReq,
};
use serde_json::Value;

const NO_PEOPLE: &str =
    "The people have to be named by their ids with commas between them, such as U0123ABC,U0456DEF.";
const TOO_MANY: &str =
    "A person can read at most 12 names here. Name fewer people, and the others in another call.";

/// As many as Slack takes into one conversation.
const IN_ONE: usize = 8;

/// The people of a list with commas. None when one is no person's id.
fn people(list: &str) -> Option<Vec<String>> {
    let all = list.split(',').map(str::trim);
    let all: Vec<String> = all.map(str::to_string).collect();
    all.iter().all(|id| is_person(id)).then_some(all)
}

fn refused(list: &str) -> Option<&'static str> {
    match people(list) {
        None => Some(NO_PEOPLE),
        Some(all) if all.len() > PEOPLE => Some(TOO_MANY),
        Some(_) => None,
    }
}

fn names(say: &Say, list: &str) -> String {
    let all = people(list).unwrap_or_default();
    let all: Vec<String> = all.iter().map(|id| say.who(id)).collect();
    all.join(", ")
}

fn only(channel: &str) -> Wants {
    Wants {
        channel: Some(channel.to_string()),
        ..Wants::default()
    }
}

const CHANGED_THERE: &str =
    "Before you call this again, read the channel with slack::conversations::info.";

/// Joining and archiving. The two that only read are never asked about.
impl Asks for ChannelReq {
    const SHORTER: &'static str =
        "Nothing in the call can be left out: the person can do it in Slack.";
    fn refused(&self) -> Option<&'static str> {
        misnamed(&self.channel)
    }

    fn wants(&self) -> Wants {
        only(&self.channel)
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        CHANGED_THERE
    }

    fn line(&self, id: &str, say: &Say) -> Line {
        let place = say.place(&self.channel, false);
        let does = match id {
            ARCHIVE_ID if say.brief => format!("archive {place} (can be undone in Slack)"),
            ARCHIVE_ID => format!(
                "archive {place}, which closes it for new messages and can be undone in Slack"
            ),
            _ => format!("join {place}"),
        };
        Line::default().own(does).and(say.acting())
    }
}

impl Asks for CreateReq {
    const SHORTER: &'static str = "Take a shorter name.";
    fn refused(&self) -> Option<&'static str> {
        let is_empty = self.name.trim().is_empty();
        is_empty.then_some("The channel has no name: give it one.")
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        match self.is_private {
            Some(true) => {
                "Before you call this again, look for the channel with slack::conversations::list and types \"private_channel\"."
            }
            _ => {
                "Before you call this again, look for the channel with slack::conversations::list."
            }
        }
    }

    fn wants(&self) -> Wants {
        Wants::default()
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let kind = match self.is_private {
            Some(true) => "private",
            _ => "public",
        };
        let does = format!("create the {kind} channel {}", whole(&self.name));
        Line::default().own(does).and(say.acting())
    }
}

impl Asks for InviteReq {
    const SHORTER: &'static str = "Name fewer people, and the others in another call.";
    fn refused(&self) -> Option<&'static str> {
        misnamed(&self.channel).or_else(|| refused(&self.users))
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        "Before you call this again, read who is in the channel with slack::conversations::members."
    }

    fn wants(&self) -> Wants {
        Wants {
            people: people(&self.users).unwrap_or_default(),
            ..only(&self.channel)
        }
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let who = names(say, &self.users);
        let place = say.place(&self.channel, false);
        let line = Line::default().own(format!("invite {who} to {place}"));
        // A public one is open to every member already, and to nobody else.
        let is_public = matches!(
            &say.facts.channel,
            Some(Channel {
                kind: Kind::Public,
                ..
            })
        );
        let mut all = people(&self.users).unwrap_or_default().into_iter();
        let line = match is_public && all.all(|id| say.is_member(&id)) {
            true => line,
            false => line.own(", where they can read what was written before"),
        };
        line.and(say.acting())
    }
}

impl Asks for OpenReq {
    const SHORTER: &'static str = "Name fewer people, and the others in another call.";
    const ALSO: &'static [&'static str] = &["return_im", "prevent_creation"];

    fn refused(&self) -> Option<&'static str> {
        for field in Self::ALSO {
            let given = self.extra.get(*field);
            if given.is_some_and(|given| !given.is_boolean() && !given.is_null()) {
                return Some("return_im and prevent_creation take only true or false.");
            }
        }
        match (&self.users, &self.channel) {
            (Some(users), None) => refused(users).or_else(|| {
                let many = people(users).unwrap_or_default().len();
                (many > IN_ONE).then_some("Slack takes at most 8 people into one conversation.")
            }),
            (None, Some(channel)) => misnamed(channel),
            _ => Some("It takes either users or channel."),
        }
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        "Calling it again does no harm: Slack opens the same conversation."
    }

    fn wants(&self) -> Wants {
        Wants {
            channel: self.channel.clone(),
            people: self.users.as_deref().and_then(people).unwrap_or_default(),
            ..Wants::default()
        }
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let with = |users: &str| match people(users).unwrap_or_default().len() {
            0 | 1 => format!("a direct conversation with {}", names(say, users)),
            _ => format!("one group conversation with {}", names(say, users)),
        };
        let only_looks = self.extra.get("prevent_creation") == Some(&Value::Bool(true));
        let does = match (&self.users, &self.channel) {
            (Some(users), _) if only_looks => format!("look for {}", with(users)),
            (Some(users), _) => format!("open {}, without a message", with(users)),
            (None, channel) => {
                let channel = channel.as_deref().unwrap_or_default();
                format!("open {} again", say.place(channel, false))
            }
        };
        Line::default().own(does).and(say.acting())
    }
}

/// Another topic or purpose in place of the one there is.
fn replaces(say: &Say, channel: &str, what: &str, text: &str) -> Line {
    let does = match text.trim() {
        "" => "clear",
        _ => "set",
    };
    let line = Line::default().own(format!(
        "{does} the {what} of {}",
        say.place(channel, false)
    ));
    let line = line.own(match say.brief {
        true => ", told to the channel",
        false => ", which the channel sees as a message",
    });
    let line = line.and(say.acting());
    let line = match say.facts.before.as_deref().map(str::trim) {
        None => line.own(format!(" (the {what} it has couldn't be read)")),
        Some("") => line,
        Some(before) => line.own(", in place of ").start(plain(before), 40),
    };
    match text.trim() {
        "" => line,
        text => line.own(": ").text(text),
    }
}

impl Asks for SetTopicReq {
    const SHORTER: &'static str = "Shorten the text to a few words.";
    fn refused(&self) -> Option<&'static str> {
        misnamed(&self.channel)
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        CHANGED_THERE
    }

    fn wants(&self) -> Wants {
        Wants {
            before: Some(Before::Topic),
            ..only(&self.channel)
        }
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        replaces(say, &self.channel, "topic", &self.topic)
    }
}

impl Asks for SetPurposeReq {
    const SHORTER: &'static str = "Shorten the text to a few words.";
    fn refused(&self) -> Option<&'static str> {
        misnamed(&self.channel)
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        CHANGED_THERE
    }

    fn wants(&self) -> Wants {
        Wants {
            before: Some(Before::Purpose),
            ..only(&self.channel)
        }
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        replaces(say, &self.channel, "purpose", &self.purpose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::functions::conversations::JOIN_ID;
    use crate::said::calls::NO_ID;
    use crate::said::look::Facts;
    use crate::said::tests::{facts, line_of, refused_of};
    use serde_json::json;

    const THERE: &str = r#"in the workspace "Acme", as "ada""#;

    #[test]
    fn whoever_is_let_in_is_named() {
        let call = json!({ "channel": "C1", "users": "U1, U2" });
        let mut facts = facts();
        assert_eq!(
            line_of::<InviteReq>("", &facts, call.clone()),
            format!(r#"Slack: invite "Ben", "Zoë" to the channel "general", {THERE}"#)
        );
        facts.channel.as_mut().unwrap().kind = Kind::Private;
        assert_eq!(
            line_of::<InviteReq>("", &facts, call),
            format!(
                r#"Slack: invite "Ben", "Zoë" to the private channel "general", where they can read what was written before, {THERE}"#
            )
        );
        assert_eq!(
            line_of::<OpenReq>("", &facts, json!({ "users": "U1,U2" })),
            format!(
                r#"Slack: open one group conversation with "Ben", "Zoë", without a message, {THERE}"#
            )
        );
        let line = line_of::<OpenReq>(
            "",
            &facts,
            json!({ "users": "U1", "prevent_creation": true }),
        );
        assert!(
            line.contains(r#"look for a direct conversation with "Ben","#),
            "{line}"
        );
    }

    #[test]
    fn a_channel_that_comes_or_goes_is_named() {
        let line = |id: &str| line_of::<ChannelReq>(id, &facts(), json!({ "channel": "C1" }));
        let channel = r#"the channel "general""#;
        assert_eq!(line(JOIN_ID), format!("Slack: join {channel}, {THERE}"));
        assert_eq!(
            line(ARCHIVE_ID),
            format!(
                "Slack: archive {channel}, which closes it for new messages and can be undone in Slack, {THERE}"
            )
        );
        let call = json!({ "name": "launch", "is_private": true });
        assert_eq!(
            line_of::<CreateReq>("", &facts(), call),
            format!(r#"Slack: create the private channel "launch", {THERE}"#)
        );
        let call = json!({ "name": "launch" });
        assert!(line_of::<CreateReq>("", &facts(), call).contains("the public channel"));
    }

    #[test]
    fn what_is_written_over_is_said() {
        let mut facts = facts();
        facts.before = Some("Old &amp; good".into());
        let call = json!({ "channel": "C1", "topic": "New" });
        assert_eq!(
            line_of::<SetTopicReq>("", &facts, call.clone()),
            format!(
                r#"Slack: set the topic of the channel "general", which the channel sees as a message, {THERE}, in place of "Old & good": "New""#
            )
        );
        facts.before = None;
        let line = line_of::<SetTopicReq>("", &facts, call);
        assert!(
            line.contains("(the topic it has couldn't be read): \"New\""),
            "{line}"
        );
        facts.before = Some(String::new());
        let call = json!({ "channel": "C1", "purpose": "" });
        assert_eq!(
            line_of::<SetPurposeReq>("", &facts, call),
            format!(
                r#"Slack: clear the purpose of the channel "general", which the channel sees as a message, {THERE}"#
            )
        );
    }

    /// By Slack's rules a guest sees only what they were invited to.
    #[test]
    fn whoever_could_not_read_a_public_channel_before_is_said_to_now() {
        const NOW: &str = ", where they can read what was written before, ";
        let call = json!({ "channel": "C1", "users": "U1,U2" });
        let line = |facts: &Facts| line_of::<InviteReq>("", facts, call.clone());
        assert!(!line(&facts()).contains(NOW));
        let mut guest = facts();
        guest.people.get_mut("U2").unwrap().guest = true;
        let mut outside = facts();
        outside.people.get_mut("U1").unwrap().team = Some("T9".into());
        let mut unread = facts();
        unread.people.remove("U2");
        // Where somebody belongs shows only beside where the token does.
        let mut elsewhere = facts();
        elsewhere.people.get_mut("U1").unwrap().team = None;
        let mut nowhere = facts();
        nowhere.team = None;
        for facts in [guest, outside, unread, elsewhere, nowhere] {
            let line = line(&facts);
            assert!(line.contains(NOW), "{line}");
        }
    }

    #[test]
    fn slack_opens_a_conversation_for_eight_and_takes_only_true_and_false() {
        let open = |many: usize| {
            let users = vec!["U1"; many].join(",");
            refused_of::<OpenReq>(json!({ "users": users }))
        };
        assert_eq!(open(8), None);
        assert!(open(9).unwrap().contains("at most 8"));
        for odd in [json!("no"), json!(1), json!("true")] {
            let call = json!({ "users": "U1", "prevent_creation": odd });
            assert!(
                refused_of::<OpenReq>(call)
                    .unwrap()
                    .contains("true or false")
            );
        }
    }

    #[test]
    fn whoever_can_not_be_named_is_refused() {
        let invite =
            |users: &str| refused_of::<InviteReq>(json!({ "channel": "C1", "users": users }));
        assert_eq!(invite("U1,U2"), None);
        for bad in ["", "ben", "U1,", "U1 U2", "C1"] {
            assert_eq!(invite(bad), Some(NO_PEOPLE), "{bad}");
        }
        assert_eq!(invite(&["U1"; 13].join(",")), Some(TOO_MANY));
        assert!(refused_of::<OpenReq>(json!({})).is_some());
        assert!(refused_of::<OpenReq>(json!({ "users": "U1", "channel": "D1" })).is_some());
        assert_eq!(
            refused_of::<ChannelReq>(json!({ "channel": "general" })),
            Some(NO_ID)
        );
    }
}
