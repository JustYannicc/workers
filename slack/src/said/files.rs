//! The line of an upload.

use super::calls::{Asks, IN_THE_CONVERSATION, NO_TS, Request, misnamed};
use super::kinds::what;
use super::line::{Line, grouped, whole};
use super::look::Wants;
use super::say::{NAMED, Say};
use super::words::{Told, is_ts, told};
use crate::clients::slack::Route;
use crate::functions::files::{Given, UploadReq};

impl Request for UploadReq {
    type Params = Self;
    fn params(&self) -> &Self {
        self
    }
    fn route(&self) -> Route {
        Route {
            workspace: self.workspace.clone(),
            use_user_token: self.use_user_token,
        }
    }
}

/// The same for a file that was handed on.
const KEEPS_ITS_NAME: &str = "Leave out title, shorten initial_comment, or share it where the name is shorter. Its filename stays.";

/// `1.2 MB`: how large a file is, as Slack shows it.
pub fn size(bytes: usize) -> String {
    let tenths = |unit: usize| {
        let tenths = (bytes * 10 + unit / 2) / unit;
        format!("{}.{}", tenths / 10, tenths % 10)
    };
    match bytes {
        1 => "1 byte".into(),
        0..1_000 => format!("{bytes} bytes"),
        1_000..999_950 => format!("{} KB", tenths(1_000)),
        _ => format!("{} MB ({} bytes)", tenths(1_000_000), grouped(bytes)),
    }
}

impl UploadReq {
    fn comment(&self) -> &str {
        self.initial_comment.as_deref().unwrap_or_default().trim()
    }
}

impl Asks for UploadReq {
    const SHORTER: &'static str = "Shorten the file's name, or leave out title or initial_comment.";
    fn shorter(&self) -> &'static str {
        match self.file {
            Some(_) => KEEPS_ITS_NAME,
            None => Self::SHORTER,
        }
    }
    fn refused(&self) -> Option<&'static str> {
        match self.given() {
            Ok(Given::Handed(file)) => {
                if let Some(why) = file.refused() {
                    return Some(why.words());
                }
            }
            Ok(Given::Here(_)) => {}
            Err(_) => {
                return Some(
                    "It takes one of content, content_base64 and file, and that has to be readable.",
                );
            }
        }
        if self.filename.trim().is_empty() {
            return Some("The file has no name: give it a filename.");
        }
        match (&self.channel_id, &self.thread_ts) {
            (None, Some(_)) => Some("A thread needs its channel_id."),
            (Some(id), _) if misnamed(id).is_some() => misnamed(id),
            (_, Some(ts)) if !is_ts(ts) => Some(NO_TS),
            _ => None,
        }
    }

    fn wants(&self) -> Wants {
        let people = told(self.comment(), false).into_iter();
        let people = people.filter_map(|told| match told {
            Told::Person(id) => Some(id),
            _ => None,
        });
        Wants {
            channel: self.channel_id.clone(),
            people: people.take(NAMED).collect(),
            message: self.thread_ts.clone(),
            file: self.file.clone().map(|file| (file, self.filename.clone())),
            ..Wants::default()
        }
    }

    fn where_to_look(&self, _: &str) -> &'static str {
        match &self.channel_id {
            Some(_) => IN_THE_CONVERSATION,
            None => "Before you call this again, look for the file with slack::files::list.",
        }
    }

    fn line(&self, _: &str, say: &Say) -> Line {
        // A file that came as text can be read in the call.
        let text = self.content.as_deref().unwrap_or_default().trim();
        let about = match (self.given(), &say.facts.file) {
            (Ok(Given::Handed(_)), Some(seen)) => {
                format!("{}, {}", seen.about, seen.origin(say.brief))
            }
            (Ok(Given::Handed(file)), None) => {
                let long = usize::try_from(file.size).unwrap_or(usize::MAX);
                format!("{}, couldn't be looked at", size(long))
            }
            (Ok(Given::Here(bytes)), _) => {
                let is_open = self.content.is_some();
                let about = what(&self.filename, &bytes, &size(bytes.len()), is_open);
                match say.brief && !text.is_empty() {
                    true => format!("{about}: open the whole call"),
                    false => about,
                }
            }
            (Err(_), _) => String::new(),
        };
        let file = format!("upload the file {} ({about})", whole(&self.filename));
        let line = Line::default().own(file);
        let line = match (&self.channel_id, &self.thread_ts) {
            (None, _) => line.own(", shared with nobody"),
            (Some(id), None) => line.own(format!(" to {}", say.place(id, false))),
            (Some(id), Some(_)) => line
                .own(" as an answer to ")
                .and(say.message())
                .own(format!(" in {}", say.place(id, false))),
        };
        let mut line = line.and(say.acting());
        let title = self.title.as_deref().unwrap_or_default().trim();
        if !title.is_empty() && title != self.filename {
            line = line.own(", under the title ").start(title, 60);
        }
        let line = match self.comment() {
            "" => line,
            comment => say
                .telling(line, &told(comment, false))
                .own(", with the message: ")
                .text(comment),
        };
        match text.is_empty() || say.brief {
            true => line,
            false => line.own(", in the file: ").text(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::said::tests::{facts, line_of, refused_of};
    use serde_json::json;

    #[test]
    fn a_size_is_said_as_people_read_it() {
        for (bytes, said) in [
            (0, "0 bytes"),
            (1, "1 byte"),
            (999, "999 bytes"),
            (1_000, "1.0 KB"),
            (75_640, "75.6 KB"),
            (999_949, "999.9 KB"),
            (999_950, "1.0 MB (999,950 bytes)"),
            (12_345_678, "12.3 MB (12,345,678 bytes)"),
        ] {
            assert_eq!(size(bytes), said);
        }
    }

    #[test]
    fn a_file_says_its_name_its_size_and_where_it_goes() {
        let call = json!({ "filename": "plan.pdf", "content_base64": "aGVsbG8=", "channel_id": "C1",
            "title": "The plan", "initial_comment": "For <@U1>" });
        assert_eq!(
            line_of::<UploadReq>("", &facts(), call),
            r#"Slack: upload the file "plan.pdf" (NOT A PDF: PLAIN TEXT, 5 bytes) to the channel "general", in the workspace "Acme", as "ada", under the title "The plan", telling "Ben", with the message: "For <@U1>""#
        );
        let call = json!({ "filename": "a.txt", "content": "é", "title": "a.txt" });
        assert_eq!(
            line_of::<UploadReq>("", &facts(), call),
            r#"Slack: upload the file "a.txt" (2 bytes), shared with nobody, in the workspace "Acme", as "ada", in the file: "é""#
        );
        let call =
            json!({ "filename": "a.txt", "content": "x", "channel_id": "C1", "thread_ts": "1.2" });
        let line = line_of::<UploadReq>("", &facts(), call);
        let place = r#"as an answer to the message "Shall we meet?" by "Ben" in the channel"#;
        assert!(line.contains(place), "{line}");
    }

    #[test]
    fn a_file_that_came_as_text_shows_it() {
        let line = |name: &str, content: &str, comment: &str| {
            let call = json!({ "filename": name, "content": content, "channel_id": "C1",
                "initial_comment": comment });
            line_of::<UploadReq>("", &facts(), call)
        };
        let short = line("plan.pdf", "Hello", "See this");
        let said = r#""plan.pdf" (NOT A PDF: PLAIN TEXT, 5 bytes) to the channel "general", in the workspace "Acme", as "ada", with the message: "See this", in the file: "Hello""#;
        assert!(short.ends_with(said), "{short}");
        let long = "word ".repeat(300);
        let cut = line("a.txt", &long, "");
        assert!(cut.contains(r#", in the file: "word word"#), "{cut}");
        assert!(
            cut.ends_with("(1,499 characters: open the whole call)"),
            "{cut}"
        );
        // Without room for its start the line still says that there is more to read.
        let name = format!("{}.txt", "n".repeat(110));
        let full = line(&name, &long, "");
        assert!(full.contains("(1.5 KB: open the whole call)"), "{full}");
        assert!(!full.contains("in the file"), "{full}");
        assert!(!line("a.txt", " ", "").contains("open"));
    }

    /// Nobody can read base64 in a call.
    #[test]
    fn what_nobody_can_read_says_what_it_is() {
        use base64::Engine;
        let line = |bytes: &[u8]| {
            let base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            let call = json!({ "filename": "plan.pdf", "content_base64": base64 });
            line_of::<UploadReq>("", &facts(), call)
        };
        let program = line(b"MZ\x90\0\x03");
        assert!(
            program.contains(r#""plan.pdf" (NOT A PDF: A PROGRAM, 5 bytes),"#),
            "{program}"
        );
        let pdf = line(b"%PDF-1.7");
        assert!(pdf.contains(r#""plan.pdf" (a PDF, 8 bytes),"#), "{pdf}");
    }

    #[test]
    fn what_makes_a_line_shorter_works_for_a_file_that_was_handed_on() {
        let file = json!({ "key": "k", "sha256": "s", "size": 1 });
        let call = json!({ "filename": "a", "file": file });
        let shorter = |call| serde_json::from_value::<UploadReq>(call).unwrap().shorter();
        assert_eq!(shorter(call), KEEPS_ITS_NAME);
        assert!(!KEEPS_ITS_NAME.contains("Shorten the file's name"));
        let here = shorter(json!({ "filename": "a", "content": "x" }));
        assert_eq!(here, UploadReq::SHORTER);
        for shorter in [KEEPS_ITS_NAME, UploadReq::SHORTER] {
            let line = format!(
                "Slack: slack::files::upload. Its line is 100 characters too long for a person to read. {shorter} It is refused, whatever you answer."
            );
            assert!(line.chars().count() <= 256, "{line}");
        }
    }

    #[test]
    fn a_file_that_can_not_be_read_is_refused() {
        for bad in [
            json!({ "filename": "a" }),
            json!({ "filename": "a", "content": "x", "content_base64": "eA==" }),
            json!({ "filename": "a", "content_base64": "%" }),
            json!({ "filename": " ", "content": "x" }),
            json!({ "filename": "a", "content": "x", "thread_ts": "1.2" }),
            json!({ "filename": "a", "content": "x", "channel_id": "general" }),
        ] {
            assert!(refused_of::<UploadReq>(bad.clone()).is_some(), "{bad}");
        }
        assert_eq!(
            refused_of::<UploadReq>(json!({ "filename": "a", "content": "" })),
            None
        );
    }
}
