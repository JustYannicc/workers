//! The lines of the other calls about a message: for one person's eyes, at a
//! later time, another text in its place, and gone.

use serde_json::{Map, Value};

use super::calls::{Asks, NO_TS, misnamed};
use super::content::{AS_USER, Content, has_items, hides_the_sender, is_on};
use super::line::Line;
use super::look::{Facts, Wants};
use super::say::Say;
use super::words::{is_person, is_ts};
use crate::clients::slack::TokenKind;
use crate::functions::chat::{DeleteReq, PostEphemeralReq, ScheduleMessageReq, UpdateReq};

/// Why a message can't go to `channel`, or into the thread `ts`.
fn misplaced(channel: &str, ts: Option<&str>) -> Option<&'static str> {
    misnamed(channel).or_else(|| ts.is_some_and(|ts| !is_ts(ts)).then_some(NO_TS))
}

fn wants(channel: &str, ts: Option<&String>, people: impl Iterator<Item = String>) -> Wants {
    Wants {
        channel: Some(channel.to_string()),
        people: people.collect(),
        message: ts.cloned(),
        ..Wants::default()
    }
}

/// `send a message to …`, or `answer … in …`, with `how` right after the verb's
/// object.
fn goes(say: &Say, channel: &str, in_thread: bool, how: &str, also: &Map<String, Value>) -> Line {
    if !in_thread {
        let to = say.place(channel, true);
        return Line::default().own(format!("send a message{how} to {to}"));
    }
    let line = Line::default().own("answer ").and(say.message());
    let line = line.own(format!("{how} in {}", say.place(channel, false)));
    match is_on(also.get("reply_broadcast")) {
        true => line.own(say.broadcast()),
        false => line,
    }
}

impl PostEphemeralReq {
    fn content(&self) -> Content<'_> {
        Content::of(&self.text, &self.blocks, &self.extra)
    }
}

impl Asks for PostEphemeralReq {
    const SHORTER: &'static str =
        "Shorten the text to a few words, or leave out mentions or other additions.";
    const ALSO: &'static [&'static str] = &[
        "attachments",
        "markdown_text",
        "parse",
        "link_names",
        "username",
        "icon_emoji",
        "icon_url",
        "as_user",
    ];

    fn refused(&self) -> Option<&'static str> {
        if !is_person(&self.user) {
            return Some("The person has to be named by their id, such as U0123ABC.");
        }
        misplaced(&self.channel, self.thread_ts.as_deref())
            .or_else(|| hides_the_sender(&self.extra))
            .or_else(|| self.content().refused())
    }

    fn wants(&self) -> Wants {
        let people = std::iter::once(self.user.clone()).chain(self.content().people());
        wants(&self.channel, self.thread_ts.as_ref(), people)
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        "It can't be looked up, since only that one person sees it. Ask the person you work for before you call this again."
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let how = format!(" that only {} sees", say.who(&self.user));
        let in_thread = self.thread_ts.is_some();
        goes(say, &self.channel, in_thread, &how, &self.extra)
            .and(say.acting())
            .and(self.content().line(say))
    }
}

impl ScheduleMessageReq {
    fn content(&self) -> Content<'_> {
        Content::of(&self.text, &self.blocks, &self.extra)
    }
}

impl Asks for ScheduleMessageReq {
    const SHORTER: &'static str =
        "Shorten the text to a few words, or leave out mentions or other additions.";
    const ALSO: &'static [&'static str] = &[
        "attachments",
        "markdown_text",
        "unfurl_links",
        "unfurl_media",
        "parse",
        "link_names",
        "as_user",
        "reply_broadcast",
    ];

    fn refused(&self) -> Option<&'static str> {
        if utc(self.post_at).is_none() {
            return Some("post_at has to be a time in seconds since 1970.");
        }
        misplaced(&self.channel, self.thread_ts.as_deref())
            .or_else(|| hides_the_sender(&self.extra))
            .or_else(|| self.content().refused())
    }

    fn wants(&self) -> Wants {
        let people = self.content().people();
        wants(&self.channel, self.thread_ts.as_ref(), people)
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        "It may be scheduled. Before you call this again, look for it with slack::chat::list-scheduled and the same workspace and use_user_token, or in the conversation once its time has come. Slack's own app may not show it."
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let how = format!(" at {}", utc(self.post_at).unwrap_or_default());
        let in_thread = self.thread_ts.is_some();
        goes(say, &self.channel, in_thread, &how, &self.extra)
            .own(match say.brief {
                true => ", no undo here",
                false => ", which has no undo of its own",
            })
            .and(say.acting())
            .and(self.content().line(say))
    }
}

impl UpdateReq {
    fn content(&self) -> Content<'_> {
        Content {
            text: self.text.as_deref(),
            markdown: self.markdown_text.as_deref(),
            blocks: self.blocks.as_ref(),
            also: &self.extra,
        }
    }
}

impl Asks for UpdateReq {
    const SHORTER: &'static str =
        "Shorten the text to a few words, or leave out mentions or other additions.";
    const ALSO: &'static [&'static str] = &[
        "attachments",
        "parse",
        "link_names",
        "metadata",
        "as_user",
        "reply_broadcast",
    ];

    fn refused(&self) -> Option<&'static str> {
        let content = self.content();
        let attachments = has_items(self.extra.get("attachments"));
        let alone = has_items(content.blocks).is_none()
            && [&self.text, &self.markdown_text]
                .into_iter()
                .flatten()
                .all(|text| text.trim().is_empty());
        misplaced(&self.channel, Some(&self.ts))
            .or_else(|| hides_the_sender(&self.extra))
            .or_else(|| {
                (alone && attachments.is_some()).then_some(
                    "Attachments alone are put beside what is there: give the text or the blocks as well.",
                )
            })
            .or_else(|| content.refused())
    }

    fn wants(&self) -> Wants {
        wants(&self.channel, Some(&self.ts), self.content().people())
    }

    /// A line for a message that wasn't read had no word of what it holds.
    fn unsaid(&self, shown: &Facts, now: &Facts) -> Option<&'static str> {
        let holds = now.message.as_ref()?.holds.words(true);
        (shown.message.is_none() && holds.is_some())
            .then_some("pictures, buttons or other formatted content in the message would go")
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        let line = Line::default().own("change ").and(say.message());
        let line = line.own(format!(" in {}", say.place(&self.channel, false)));
        let line = match is_on(self.extra.get("reply_broadcast")) {
            true => line.own(say.broadcast()),
            false => line,
        };
        line.and(say.acting())
            .own(self.blocks_go(say))
            .own(self.attachments(say))
            .own(self.sign(say))
            .own(", to")
            .and(self.content().line(say))
    }
}

impl UpdateReq {
    /// What becomes of the attachments that are there.
    fn attachments(&self, say: &Say) -> &'static str {
        let there = say.facts.message.as_ref().map(|message| message.attached);
        let given = self.extra.get("attachments").filter(|all| !all.is_null());
        match (given.is_some(), has_items(given).is_some(), there) {
            (_, _, Some(false)) | (true, true, _) => "",
            (true, false, _) => ", taking its attachments off",
            (false, _, Some(true)) => ", its attachments stay",
            // The line says that the message wasn't read.
            (false, _, None) => "",
        }
    }

    /// What becomes of the blocks that are there: Slack keeps none of them when a text or
    /// other blocks are given.
    fn blocks_go(&self, say: &Say) -> String {
        let there = say.facts.message.as_ref();
        let Some((what, many)) = there.and_then(|message| message.holds.words(!say.brief)) else {
            return String::new();
        };
        match (has_items(self.blocks.as_ref()).is_some(), many) {
            (true, _) => format!(", in place of its {what}"),
            (false, true) => format!(", its {what} go"),
            (false, false) => format!(", its {what} goes"),
        }
    }

    /// Slack marks an edit for its readers, but not every one.
    fn sign(&self, say: &Say) -> &'static str {
        let by_app = say.facts.message.as_ref().map(|message| message.by_app);
        let hidden = has_items(self.blocks.as_ref()).is_some()
            || say.facts.sender == Some(TokenKind::Bot)
            || by_app == Some(true);
        let known = by_app.is_some() && say.facts.sender.is_some();
        match (hidden, known, say.brief) {
            (true, _, false) => ", without a sign that it was edited",
            (true, _, true) => ", with no sign of it",
            (false, true, _) => "",
            (false, false, false) => ", maybe without a sign that it was edited",
            (false, false, true) => ", maybe with no sign of it",
        }
    }
}

impl Asks for DeleteReq {
    const SHORTER: &'static str =
        "Nothing in the call can be left out: the person can do it in Slack.";
    fn refused(&self) -> Option<&'static str> {
        misplaced(&self.channel, Some(&self.ts)).or_else(|| self.as_user.map(|_| AS_USER))
    }

    fn wants(&self) -> Wants {
        wants(&self.channel, Some(&self.ts), std::iter::empty())
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        Line::default()
            .own("delete for good ")
            .and(say.message_that_goes())
            .own(format!(" in {}", say.place(&self.channel, false)))
            .and(say.acting())
    }
}

/// A time in seconds since 1970, as `2026-12-27 09:00 UTC`, with its seconds when
/// there are any. None before 1970 and after the year 9999.
pub(crate) fn utc(at: i64) -> Option<String> {
    if !(0..253_402_300_800).contains(&at) {
        return None;
    }
    let (days, second) = (at / 86_400, at % 86_400);
    // The days since 0000-03-01, so that a leap day is the last of its year.
    let days = days + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    let seconds = match second {
        0 => String::new(),
        second => format!(":{second:02}"),
    };
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}{seconds} UTC"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::said::calls::{NO_ID, NO_PERSON};
    use crate::said::look::Facts;
    use crate::said::tests::{facts, line_of, refused_of, unread_line, unread_line_in};
    use serde_json::json;

    #[test]
    fn a_time_is_said_in_utc() {
        for (at, said) in [
            (0, "1970-01-01 00:00 UTC"),
            (951_782_399, "2000-02-28 23:59:59 UTC"),
            (951_782_400, "2000-02-29 00:00 UTC"),
            (1_798_362_000, "2026-12-27 09:00 UTC"),
            (4_107_542_400, "2100-03-01 00:00 UTC"),
            (253_402_300_799, "9999-12-31 23:59:59 UTC"),
        ] {
            assert_eq!(utc(at).as_deref(), Some(said));
        }
        assert_eq!(utc(-1), None);
        assert_eq!(utc(253_402_300_800), None);
    }

    #[test]
    fn one_person_or_a_later_time_is_said() {
        let call = json!({ "channel": "C1", "user": "U2", "text": "Psst" });
        assert_eq!(
            line_of::<PostEphemeralReq>("", &facts(), call),
            r#"Slack: send a message that only "Zoë" sees to the channel "general", in the workspace "Acme", as "ada": "Psst""#
        );
        let call = json!({ "channel": "C1", "post_at": 1_798_362_000, "text": "Morning",
            "thread_ts": "1.2" });
        assert_eq!(
            line_of::<ScheduleMessageReq>("", &facts(), call),
            r#"Slack: answer the message "Shall we meet?" by "Ben" at 2026-12-27 09:00 UTC in the channel "general", which has no undo of its own, in the workspace "Acme", as "ada": "Morning""#
        );
    }

    #[test]
    fn what_was_there_and_what_comes_is_said() {
        let call = json!({ "channel": "C1", "ts": "1.2", "text": "Let's meet" });
        assert_eq!(
            line_of::<UpdateReq>("", &facts(), call),
            r#"Slack: change the message "Shall we meet?" by "Ben" in the channel "general", in the workspace "Acme", as "ada", to: "Let's meet""#
        );
        assert_eq!(
            line_of::<DeleteReq>("", &facts(), json!({ "channel": "C1", "ts": "1.2" })),
            r#"Slack: delete for good the message "Shall we meet?" by "Ben" in the channel "general", in the workspace "Acme", as "ada""#
        );
    }

    /// Slack drops the blocks of a message when only a text is given.
    #[test]
    fn an_edit_says_which_pictures_and_buttons_go() {
        let holding = |pictures, buttons, laid_out| {
            let mut facts = facts();
            let message = facts.message.as_mut().unwrap();
            message.holds.pictures = pictures;
            message.holds.buttons = buttons;
            message.holds.laid_out = laid_out;
            facts
        };
        let line = |facts: &Facts, more: Value| {
            let mut call = json!({ "channel": "C1", "ts": "1.2", "text": "New" });
            let more = more.as_object().unwrap().clone();
            call.as_object_mut().unwrap().extend(more);
            line_of::<UpdateReq>("", facts, call)
        };
        let two = line(&holding(2, 3, false), json!({}));
        assert!(
            two.contains(", its 2 pictures and 3 buttons go, to: "),
            "{two}"
        );
        let one = line(&holding(1, 0, false), json!({ "blocks": [] }));
        assert!(one.contains(", its 1 picture goes, to: "), "{one}");
        let words = line(&holding(0, 0, true), json!({}));
        assert!(
            words.contains(", its formatted content goes, to: "),
            "{words}"
        );
        let beside = line(&holding(0, 1, true), json!({}));
        assert!(
            beside.contains(", its 1 button and other formatted content go, to: "),
            "{beside}"
        );
        let blocks = json!([{ "type": "section", "text": { "type": "mrkdwn", "text": "B" } }]);
        let other = line(&holding(1, 1, false), json!({ "blocks": blocks }));
        assert!(
            other.contains(", in place of its 1 picture and 1 button, "),
            "{other}"
        );
        assert!(!line(&facts(), json!({})).contains(" go"));
    }

    #[test]
    fn with_ids_alone_each_has_a_line() {
        let text = format!("{}<!channel> <@U0123456789>", "word ".repeat(1_900));
        let mut call = json!({ "channel": "C0123456789", "text": text, "thread_ts": "1.2",
            "user": "U0123456789" });
        assert!(unread_line::<PostEphemeralReq>("", call.clone()).is_some());
        let here = "partner-workspace-eu";
        call.as_object_mut().unwrap().remove("user");
        call["post_at"] = json!(1_798_362_000);
        let line = unread_line_in::<ScheduleMessageReq>(here, "", call).unwrap();
        assert!(line.contains("no undo here"), "{line}");
        let call = json!({ "channel": "C0123456789", "text": text, "ts": "1.2" });
        let line = unread_line_in::<UpdateReq>(here, "", call).unwrap();
        assert!(line.contains("maybe with no sign of it"), "{line}");
    }

    fn holding(files: usize, file: Option<&str>, attached: bool) -> Facts {
        let mut facts = facts();
        let message = facts.message.as_mut().unwrap();
        message.files = files;
        message.file = file.map(str::to_string);
        message.attached = attached;
        facts
    }

    #[test]
    fn what_goes_with_a_message_is_said() {
        let line = |facts: &Facts| {
            line_of::<DeleteReq>("", facts, json!({ "channel": "C1", "ts": "1.2" }))
        };
        for (files, file, attached, said) in [
            (
                1,
                Some("contract.pdf"),
                false,
                r#" (holds 1 file, "contract.pdf") in"#,
            ),
            (
                3,
                Some("a.pdf"),
                true,
                r#" (holds 3 files, "a.pdf" and 2 more and attachments) in"#,
            ),
            (1, None, false, " (holds 1 file) in"),
            (0, None, true, " (holds attachments) in"),
        ] {
            let line = line(&holding(files, file, attached));
            assert!(line.contains(&format!(r#"by "Ben"{said}"#)), "{line}");
        }
        assert!(!line(&facts()).contains("holds"));
        // As much of the text as there is room for, and how long it is.
        let mut long = holding(1, Some("contract.pdf"), false);
        long.message.as_mut().unwrap().text = "Agreed, 40,000. ".repeat(20);
        let line = line(&long);
        assert!(line.contains("(319 characters) by"), "{line}");
        assert!(!line.contains("open the whole call"), "{line}");
        assert!(line.chars().count() > 240, "{line}");
    }

    #[test]
    fn what_becomes_of_attachments_is_said() {
        let line = |facts: &Facts, more: serde_json::Value| {
            let mut call = json!({ "channel": "C1", "ts": "1.2", "text": "Invoice 13" });
            call.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            line_of::<UpdateReq>("", facts, call)
        };
        let there = holding(0, None, true);
        for none in [json!([]), json!("[]")] {
            let off = line(&there, json!({ "attachments": none }));
            assert!(off.contains(", taking its attachments off, to: "), "{off}");
        }
        let stay = line(&there, json!({}));
        assert!(stay.contains(", its attachments stay, to: "), "{stay}");
        let other = line(&there, json!({ "attachments": [{ "title": "New" }] }));
        assert!(!other.contains("stay") && !other.contains("off"), "{other}");
        let nothing = line(&facts(), json!({ "attachments": [] }));
        assert!(!nothing.contains("attachments"), "{nothing}");
        let alone = json!({ "channel": "C1", "ts": "1.2", "attachments": [{ "title": "New" }] });
        let why = refused_of::<UpdateReq>(alone).unwrap();
        assert!(why.contains("Attachments alone"), "{why}");
    }

    #[test]
    fn an_edit_that_slack_does_not_mark_is_said() {
        let call = json!({ "channel": "C1", "ts": "1.2", "text": "x" });
        let line =
            |facts: &Facts, call: &serde_json::Value| line_of::<UpdateReq>("", facts, call.clone());
        assert!(!line(&facts(), &call).contains("sign"));
        let mut blocks = call.clone();
        blocks["blocks"] = json!([{ "type": "divider" }]);
        let mut bot = facts();
        bot.sender = Some(TokenKind::Bot);
        let mut by_app = facts();
        by_app.message.as_mut().unwrap().by_app = true;
        for line in [
            line(&facts(), &blocks),
            line(&bot, &call),
            line(&by_app, &call),
        ] {
            assert!(
                line.contains(", without a sign that it was edited, to: "),
                "{line}"
            );
        }
        let mut unread = facts();
        unread.message = None;
        let line = line(&unread, &call);
        assert!(line.contains(", maybe without a sign"), "{line}");
    }

    #[test]
    fn nobody_else_sends_edits_or_deletes_than_the_line_says() {
        let call = json!({ "channel": "C1", "ts": "1.2", "text": "x", "as_user": true });
        assert_eq!(refused_of::<UpdateReq>(call.clone()), Some(AS_USER));
        assert_eq!(refused_of::<DeleteReq>(call), Some(AS_USER));
    }

    #[test]
    fn a_message_that_nobody_can_find_is_refused() {
        let at = |channel: &str, ts: &str| json!({ "channel": channel, "ts": ts, "text": "x" });
        assert_eq!(refused_of::<UpdateReq>(at("U1", "1.2")), Some(NO_PERSON));
        assert_eq!(refused_of::<DeleteReq>(at("general", "1.2")), Some(NO_ID));
        assert_eq!(refused_of::<DeleteReq>(at("C1", "last")), Some(NO_TS));
        let late = json!({ "channel": "C1", "post_at": -5, "text": "x" });
        assert!(refused_of::<ScheduleMessageReq>(late).is_some());
        let nobody = json!({ "channel": "C1", "user": "ben", "text": "x" });
        assert!(refused_of::<PostEphemeralReq>(nobody).is_some());
        let markdown = json!({ "channel": "C1", "user": "U1", "markdown_text": 5 });
        assert!(refused_of::<PostEphemeralReq>(markdown).is_some());
    }

    /// Slack ignores it there, or doesn't post the message at all.
    #[test]
    fn metadata_is_for_messages_that_everybody_sees_now() {
        assert!(!PostEphemeralReq::ALSO.contains(&"metadata"));
        assert!(!ScheduleMessageReq::ALSO.contains(&"metadata"));
        let entities = json!({ "channel": "C1", "ts": "1.2", "text": "x",
            "metadata": { "entities": [] } });
        assert!(refused_of::<UpdateReq>(entities).is_some());
    }
}
