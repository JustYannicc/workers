//! `--repository-rules` for gists. A gist is in no repository, so no list and no owner
//! says anything about it, and whoever has the address of a secret one can read it. So
//! a person is asked about each write: the open one of a pair always refuses, and
//! `…-any` does it.
//!
//! The line has no words of GitHub's: nothing is looked up for it.

use std::future::Future;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use super::super::gist::{self, GistId};
use super::super::line::{Heard, Held, Said, whole};
use super::super::strict::Strict;
use super::super::{FunctionSpec, TextResponse, spec};
use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::events::{self, CalledEmitter};
use crate::reads::gh::failure;

/// One write, and the one to ask about.
pub struct Pair {
    pub id: &'static str,
    pub any: &'static str,
    describe: &'static str,
    any_desc: &'static str,
    desc: &'static str,
}

macro_rules! pair {
    ($id:literal, $desc:expr) => {
        Pair {
            id: $id,
            any: concat!($id, "-any"),
            describe: concat!($id, "-any::describe"),
            any_desc: concat!(
                "Does what ",
                $id,
                " does, where a person has to be asked first: that one refuses with ask_first there and names this function. Takes the same."
            ),
            desc: $desc,
        }
    };
}

pub const GISTS: [Pair; 6] = [
    pair!("github::gist::create", gist::CREATE_DESC),
    pair!("github::gist::edit", gist::EDIT_DESC),
    pair!("github::gist::delete", gist::DELETE_DESC),
    pair!("github::gist::comment", gist::COMMENT_DESC),
    pair!("github::gist::comment::edit", gist::COMMENT_EDIT_DESC),
    pair!("github::gist::comment::delete", gist::COMMENT_DELETE_DESC),
];

const NOTHING: &str = "Nothing was written.";
const TOO_LONG: &str = "What it does has to fit into the line a person reads, and here it doesn't.";

trait Write: DeserializeOwned + JsonSchema + Send + Sync + 'static {
    const PAIR: usize;
    type Done: Serialize + JsonSchema + Send + 'static;

    fn says(&self) -> Said;
    fn args(&self) -> Vec<String>;
    fn carry_out(&self, cfg: &Config) -> impl Future<Output = Result<Self::Done, Error>> + Send;
}

fn pair<W: Write>() -> &'static Pair {
    static PAIRS: [Pair; 6] = GISTS;
    &PAIRS[W::PAIR]
}

macro_rules! writes {
    ($($place:literal $request:ident, $done:ty, $args:ident, $run:ident, $says:expr;)*) => {$(
        impl Write for gist::$request {
            const PAIR: usize = $place;
            type Done = $done;

            fn says(&self) -> Said {
                let says: fn(&gist::$request) -> Said = $says;
                says(self)
            }
            fn args(&self) -> Vec<String> {
                gist::$args(self)
            }
            async fn carry_out(&self, cfg: &Config) -> Result<$done, Error> {
                gist::$run(cfg, self).await
            }
        }
    )*};
}

fn on(id: &GistId) -> String {
    format!(" on gist {}", whole(id.as_str()))
}

writes! {
    0 CreateRequest, gist::CreateResponse, create_args, create,
    |r| {
        let kind = if r.public == Some(true) {
            "public gist"
        } else {
            "gist for whoever has its address"
        };
        let mut texts: Vec<_> = r.description.iter().map(|text| ("", text.clone())).collect();
        let files = r.files.iter();
        texts.extend(files.map(|(name, text)| ("file ", format!("{name}: {text}"))));
        Said {
            does: format!("create a {kind}"),
            how: format!(", {} in it", many(r.files.len())),
            texts,
            ..Said::default()
        }
    };

    1 EditRequest, gist::EditResponse, edit_args, edit,
    |r| {
        let mut how = String::new();
        let mut texts: Vec<_> = r.description.iter().map(|t| ("description ", t.clone())).collect();
        for (name, edit) in r.files.iter().flat_map(|files| files.iter()) {
            let Some(edit) = edit else {
                how.push_str(&format!(", deleting {}", whole(name)));
                continue;
            };
            if let Some(new) = &edit.filename {
                how.push_str(&format!(", renaming {} to {}", whole(name), whole(new)));
            }
            let text = edit.content.iter();
            texts.extend(text.map(|text| ("file ", format!("{name}: {text}"))));
        }
        Said {
            does: format!("change gist {}", whole(r.id.as_str())),
            how,
            texts,
            ..Said::default()
        }
    };

    2 DeleteRequest, TextResponse, delete_args, delete,
    |r| Said {
        does: format!("delete for good gist {}", whole(r.id.as_str())),
        ..Said::default()
    };

    3 CommentRequest, gist::CommentResponse, comment_args, comment,
    |r| Said {
        does: "comment".into(),
        how: on(&r.id),
        texts: vec![("", r.body.clone())],
        ..Said::default()
    };

    4 CommentEditRequest, gist::CommentResponse, comment_edit_args, comment_edit,
    |r| Said {
        does: format!("change comment {}", r.comment_id),
        how: on(&r.id),
        texts: vec![("", r.body.clone())],
        ..Said::default()
    };

    5 CommentDeleteRequest, TextResponse, comment_delete_args, comment_delete,
    |r| Said {
        does: format!("delete for good comment {}", r.comment_id),
        how: on(&r.id),
        ..Said::default()
    };
}

fn many(files: usize) -> String {
    match files {
        1 => "1 file".into(),
        files => format!("{files} files"),
    }
}

/// Runs `$run::<Request>` for each of them.
macro_rules! each_gist {
    ($run:ident($($arg:expr),*)) => {
        $run::<gist::CreateRequest>($($arg),*);
        $run::<gist::EditRequest>($($arg),*);
        $run::<gist::DeleteRequest>($($arg),*);
        $run::<gist::CommentRequest>($($arg),*);
        $run::<gist::CommentEditRequest>($($arg),*);
        $run::<gist::CommentDeleteRequest>($($arg),*);
    };
}

async fn write<W: Write>(cfg: &Config, call: W, asked: bool) -> Result<W::Done, Error> {
    if !asked {
        let any = pair::<W>().any;
        let why = format!(
            "{NOTHING} A person has to be asked first about a gist, which is in no repository. {any} takes the same and asks."
        );
        return Err(failure("ask_first", why));
    }
    if call.says().line(&Heard::default()).is_none() {
        return Err(failure("too_long", format!("{NOTHING} {TOO_LONG}")));
    }
    call.carry_out(cfg).await
}

fn describe<W: Write>(held: Held) -> String {
    let refused = |why: &str| {
        let any = pair::<W>().any;
        format!("GitHub: {any}. {why} It is refused, whatever you answer.")
    };
    let Ok(Strict(call)) = serde_json::from_value::<Strict<W>>(held.arguments) else {
        return refused("The call can't be read.");
    };
    let line = call.says().line(&Heard::default());
    line.unwrap_or_else(|| refused(TOO_LONG))
}

fn register_both<W: Write>(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    let pair = pair::<W>();
    for asked in [false, true] {
        let (cell, emitter) = (cell.clone(), emitter.clone());
        let id = if asked { pair.any } else { pair.id };
        let mut metadata = crate::titles::metadata(id);
        let desc = if asked {
            metadata["approval_describe"] = json!(pair.describe);
            pair.any_desc.to_string()
        } else {
            format!(
                "{} It never does that by itself: it refuses with ask_first and names {}, which takes the same and asks a person.",
                pair.desc, pair.any
            )
        };
        let handler = move |Strict(call): Strict<W>| {
            let (cell, emitter) = (cell.clone(), emitter.clone());
            async move {
                let about = gist::summarize_args(&call.args());
                events::run_and_emit(&emitter, id, about, None, true, async move {
                    let cfg = cell.read().await.clone();
                    write(&cfg, call, asked).await
                })
                .await
            }
        };
        iii.register_function(
            id,
            RegisterFunction::new_async(handler)
                .description(desc)
                .metadata(metadata),
        );
    }
    iii.register_function(
        pair.describe,
        RegisterFunction::new(|held: Held| {
            Ok::<_, Error>(json!({ "summary": describe::<W>(held), "may_start": false }))
        })
        .description(format!(
            "Describes a call of {} in one line, for the person who approves it. Runs no gh.",
            pair.any
        ))
        .metadata(json!({ "internal": true, "read_only": true })),
    );
}

pub(super) fn register(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    each_gist!(register_both(iii, cell, emitter));
}

fn add_spec<W: Write>(all: &mut Vec<FunctionSpec>) {
    let pair = pair::<W>();
    all.push(spec::<W, W::Done>(pair.any, pair.any_desc));
}

pub(super) fn catalog() -> Vec<FunctionSpec> {
    let mut all = Vec::new();
    each_gist!(add_spec(&mut all));
    all
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const ID: &str = "aa5a315d61ae9438b18d";

    fn line<W: Write>(call: Value) -> String {
        describe::<W>(Held {
            arguments: call,
            within_ms: None,
        })
    }

    #[test]
    fn the_line_says_what_is_written_and_who_can_read_it() {
        for (said, wants) in [
            (
                line::<gist::CreateRequest>(
                    json!({ "files": { "a.ts": "let a" }, "description": "For @mira" }),
                ),
                r#"create a gist for whoever has its address, 1 file in it, naming @mira: "For @mira", file "a.ts: let a""#,
            ),
            (
                line::<gist::CreateRequest>(
                    json!({ "files": { "a": "1", "b": "2" }, "public": true }),
                ),
                r#"create a public gist, 2 files in it: file "a: 1", file "b: 2""#,
            ),
            (
                line::<gist::EditRequest>(json!({ "id": ID, "files": {
                    "a": { "content": "1" }, "b": null, "c": { "filename": "d" }
                } })),
                r#"change gist "aa5a315d61ae9438b18d", deleting "b", renaming "c" to "d": file "a: 1""#,
            ),
            (
                line::<gist::DeleteRequest>(json!({ "id": ID })),
                r#"delete for good gist "aa5a315d61ae9438b18d""#,
            ),
            (
                line::<gist::CommentRequest>(json!({ "id": ID, "body": "Yes" })),
                r#"comment on gist "aa5a315d61ae9438b18d": "Yes""#,
            ),
            (
                line::<gist::CommentEditRequest>(
                    json!({ "id": ID, "comment_id": 7, "body": "No" }),
                ),
                r#"change comment 7 on gist "aa5a315d61ae9438b18d": "No""#,
            ),
            (
                line::<gist::CommentDeleteRequest>(json!({ "id": ID, "comment_id": 7 })),
                r#"delete for good comment 7 on gist "aa5a315d61ae9438b18d""#,
            ),
        ] {
            assert_eq!(said, format!("GitHub: {wants}"));
        }
        // A field that is not taken, and more than fits.
        let odd = line::<gist::DeleteRequest>(json!({ "id": ID, "public": true }));
        let gone: serde_json::Map<_, _> = (0..40)
            .map(|n| (format!("file-{n}"), Value::Null))
            .collect();
        let long = line::<gist::EditRequest>(json!({ "id": ID, "files": gone }));
        for said in [odd, long] {
            assert!(said.contains("It is refused"), "{said}");
        }
    }

    #[tokio::test]
    async fn the_open_one_writes_nothing() {
        // This gh does not exist: whoever got to it would say so.
        let cfg = Config {
            gh_executable: "/nonexistent/gh".into(),
            ..Config::default()
        };
        let call = || serde_json::from_value(json!({ "id": ID })).unwrap();
        for (asked, wants) in [(false, "ask_first"), (true, "gh_not_found")] {
            let ended = write::<gist::DeleteRequest>(&cfg, call(), asked).await;
            let Err(Error::Remote { code, .. }) = ended else {
                panic!("it went well");
            };
            assert_eq!(code, wants);
        }
    }

    #[test]
    fn each_request_has_its_own_pair() {
        fn count<W: Write>(ids: &mut Vec<&str>) {
            ids.push(pair::<W>().id);
        }
        let mut ids = Vec::new();
        each_gist!(count(&mut ids));
        assert_eq!(ids, GISTS.each_ref().map(|pair| pair.id));
    }
}
