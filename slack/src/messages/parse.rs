//! One message of Slack's, from an event or from a page of history, as the
//! event this worker calls `slack::on-message` with.

use serde_json::Value;

use super::look::{News, edit_ts, text};
use super::own::Own;
use super::{Kind, MessageArrived};
use crate::config::WorkerConfig;
use crate::turn;

/// What people and apps write. Every other subtype is a notice: somebody
/// joined, the topic changed, something was pinned.
const WRITTEN: [&str; 6] = [
    "bot_message",
    "file_share",
    "me_message",
    "thread_broadcast",
    "reply_broadcast",
    "ekm_access_denied",
];

/// Where a message was found and who this worker is there.
pub struct Context<'a> {
    pub cfg: &'a WorkerConfig,
    pub own: &'a Own,
    /// The configured name of the workspace.
    pub workspace: &'a str,
    pub use_user_token: bool,
    /// Found by a search, which says nothing about where the bot is.
    pub searched: bool,
}

/// The message inside a `message` event of Slack's. An edit wraps the new
/// version; one without a new `edited` is Slack's own (a preview of a link, a
/// detected language) and is not an edit.
pub fn from_event(event: &Value) -> Option<(String, News)> {
    let channel = text(event, "channel")?.to_string();
    let (raw, edited) = match text(event, "subtype") {
        Some("message_changed") => {
            let new = event.get("message")?;
            let edit = edit_ts(new)?;
            let before = event.get("previous_message").and_then(edit_ts);
            if before == Some(edit) {
                return None;
            }
            (new.clone(), true)
        }
        Some("message_deleted" | "message_replied") => return None,
        _ => (event.clone(), false),
    };
    Some((channel, News { raw, edited }))
}

impl Context<'_> {
    pub fn message(&self, channel: &str, news: &News) -> Option<MessageArrived> {
        let raw = &news.raw;
        let subtype = text(raw, "subtype");
        // What is left of a deleted message that has replies.
        if subtype == Some("tombstone") {
            return None;
        }
        let ts = text(raw, "ts")?;
        // A search result names its thread only in its link.
        let in_link = || text(raw, "permalink")?.split_once("thread_ts=")?.1.split('&').next();
        let thread_ts = text(raw, "thread_ts")
            .or_else(in_link)
            .filter(|thread| *thread != ts);
        let (user, bot_id) = (text(raw, "user"), text(raw, "bot_id"));
        let edit = edit_ts(raw);
        let kind = if subtype.is_some_and(|s| !WRITTEN.contains(&s)) {
            Kind::Notice
        } else if news.edited {
            Kind::Edited
        } else if thread_ts.is_some() {
            Kind::Reply
        } else {
            Kind::Message
        };
        let own = self.own.wrote(user, bot_id);
        let words = text(raw, "text").unwrap_or_default();
        Some(MessageArrived {
            event_id: event_id(self.workspace, channel, ts, edit.filter(|_| news.edited)),
            workspace: self.workspace.to_string(),
            channel: channel.to_string(),
            ts: ts.to_string(),
            thread_ts: thread_ts.map(str::to_string),
            user: user.map(str::to_string),
            bot_id: bot_id.map(str::to_string),
            own,
            kind,
            subtype: subtype.map(str::to_string),
            link: self.own.link(channel, ts, thread_ts),
            use_user_token: self.use_user_token,
            bridge_answers: !own
                && !news.edited
                && bot_id.is_none()
                && self.bridge_answers(channel, subtype, words),
        })
    }

    /// Whether the bridge runs a turn for this message, as `dispatch` decides.
    fn bridge_answers(&self, channel: &str, subtype: Option<&str>, words: &str) -> bool {
        let is_default = self
            .cfg
            .workspace(Some(self.workspace))
            .is_ok_and(|ws| ws.is_default);
        if !is_default
            || !self.cfg.bridge_enabled()
            || !turn::allowed(self.cfg, channel, self.own.team_id.as_deref())
        {
            return false;
        }
        let mentioned = self
            .own
            .bot_user
            .as_ref()
            .is_some_and(|bot| words.contains(&format!("<@{bot}>")));
        if self.searched {
            // A DM of the person's is never the bot's.
            return mentioned && !channel.starts_with('D');
        }
        // Read as the person because the bot is not in the conversation.
        if self.use_user_token {
            return false;
        }
        let direct = channel.starts_with('D');
        (mentioned && !direct) || (subtype.is_none() && (direct || !self.cfg.require_mention))
    }
}

/// Depends only on the message, and for an edit on when it was made, so both
/// sources give the same one.
fn event_id(workspace: &str, channel: &str, ts: &str, edit: Option<&str>) -> String {
    match edit {
        Some(edit) => format!("slack:{workspace}:{channel}:{ts}:{edit}"),
        None => format!("slack:{workspace}:{channel}:{ts}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn own() -> Own {
        Own {
            users: ["UBOT".to_string(), "UME".to_string()].into(),
            bots: ["BBOT".to_string()].into(),
            bot_user: Some("UBOT".into()),
            team_id: Some("T1".into()),
            url: Some("https://acme.slack.com/".into()),
        }
    }

    fn bridged() -> WorkerConfig {
        WorkerConfig {
            bot_token: "xoxb-1".into(),
            app_token: Some("xapp-1".into()),
            ..WorkerConfig::default()
        }
    }

    fn read(cfg: &WorkerConfig, event: Value) -> Option<MessageArrived> {
        let (channel, news) = from_event(&event)?;
        Context {
            cfg,
            own: &own(),
            workspace: "default",
            use_user_token: false,
            searched: false,
        }
        .message(&channel, &news)
    }

    #[test]
    fn a_message_a_reply_and_a_notice() {
        let cfg = WorkerConfig::default();
        let plain = json!({ "channel": "C1", "user": "U1", "ts": "10.1", "text": "hi" });
        let message = read(&cfg, plain).unwrap();
        assert_eq!(message.event_id, "slack:default:C1:10.1");
        assert_eq!(message.kind, Kind::Message);
        assert_eq!(message.user.as_deref(), Some("U1"));

        let reply = json!({ "channel": "C1", "user": "U1", "ts": "10.2", "thread_ts": "10.1" });
        let reply = read(&cfg, reply).unwrap();
        assert_eq!(
            (reply.kind, reply.thread_ts.as_deref()),
            (Kind::Reply, Some("10.1"))
        );

        // The message a thread hangs on names itself.
        let root = json!({ "channel": "C1", "user": "U1", "ts": "10.1", "thread_ts": "10.1" });
        let root = read(&cfg, root).unwrap();
        assert_eq!((root.kind, root.thread_ts), (Kind::Message, None));

        for subtype in [
            "channel_join",
            "channel_leave",
            "channel_topic",
            "pinned_item",
        ] {
            let notice = json!({ "channel": "C1", "user": "U1", "ts": "10.3", "subtype": subtype });
            assert_eq!(read(&cfg, notice).unwrap().kind, Kind::Notice, "{subtype}");
        }
        let gone = json!({ "channel": "C1", "ts": "10.3", "subtype": "tombstone" });
        assert_eq!(read(&cfg, gone), None);
    }

    #[test]
    fn an_edit_has_an_id_of_its_own_and_slacks_own_changes_are_none() {
        let cfg = WorkerConfig::default();
        let changed = |before: Value| {
            json!({ "channel": "C1", "subtype": "message_changed", "ts": "10.9",
                "message": { "user": "U1", "ts": "10.1", "edited": { "user": "U1", "ts": "10.8" } },
                "previous_message": before })
        };
        let edit = read(&cfg, changed(json!({ "ts": "10.1" }))).unwrap();
        assert_eq!(edit.kind, Kind::Edited);
        assert_eq!(edit.event_id, "slack:default:C1:10.1:10.8");
        // Read late, already edited: still the message Slack's event told of.
        let late = json!({ "channel": "C1", "user": "U1", "ts": "10.1", "edited": { "ts": "10.8" } });
        let late = read(&cfg, late).unwrap();
        assert_eq!((late.kind, late.event_id.as_str()), (Kind::Message, "slack:default:C1:10.1"));
        let same = json!({ "ts": "10.1", "edited": { "user": "U1", "ts": "10.8" } });
        assert_eq!(read(&cfg, changed(same)), None);
        let unfurled = json!({ "channel": "C1", "subtype": "message_changed",
            "message": { "user": "U1", "ts": "10.1" } });
        assert_eq!(read(&cfg, unfurled), None);
        let deleted =
            json!({ "channel": "C1", "subtype": "message_deleted", "deleted_ts": "10.1" });
        assert_eq!(read(&cfg, deleted), None);
    }

    #[test]
    fn what_either_token_wrote_is_its_own() {
        let cfg = WorkerConfig::default();
        for from in [
            json!({ "user": "UME" }),
            json!({ "user": "UBOT" }),
            json!({ "bot_id": "BBOT" }),
        ] {
            let mut event = json!({ "channel": "C1", "ts": "10.1" });
            event
                .as_object_mut()
                .unwrap()
                .extend(from.as_object().unwrap().clone());
            assert!(read(&cfg, event).unwrap().own, "{from}");
        }
        let other = json!({ "channel": "C1", "ts": "10.1", "bot_id": "B2" });
        assert!(!read(&cfg, other).unwrap().own);
    }

    #[test]
    fn it_says_which_messages_the_bridge_answers() {
        let answers = |cfg: &WorkerConfig, event: Value| read(cfg, event).unwrap().bridge_answers;
        let said = |channel: &str, words: &str| json!({ "channel": channel, "user": "U1", "ts": "10.1", "text": words });
        let cfg = bridged();
        assert!(answers(&cfg, said("C1", "<@UBOT> look")));
        assert!(!answers(&cfg, said("C1", "look")));
        assert!(answers(&cfg, said("D1", "look")));
        let mut file = said("D1", "look");
        file["subtype"] = json!("file_share");
        assert!(
            !answers(&cfg, file),
            "the bridge leaves out a message with a file"
        );
        let app = json!({ "channel": "C1", "bot_id": "B2", "ts": "10.1", "text": "<@UBOT>" });
        assert!(!answers(&cfg, app));

        let all = WorkerConfig {
            require_mention: false,
            ..bridged()
        };
        assert!(answers(&all, said("C1", "look")));
        let elsewhere = WorkerConfig {
            allowed_channels: vec!["C2".into()],
            ..bridged()
        };
        assert!(!answers(&elsewhere, said("C1", "<@UBOT> look")));
        let off = WorkerConfig {
            app_token: None,
            ..bridged()
        };
        assert!(!answers(&off, said("C1", "<@UBOT> look")));
    }
}
