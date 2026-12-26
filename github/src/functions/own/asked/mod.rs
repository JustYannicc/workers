//! `--repository-rules` for four writes that a person is always asked about: each
//! can start or publish something, or takes away what somebody else wrote. So none
//! is two functions. Each keeps its name, takes what the person has to read, and has
//! a describer for that line.
//!
//! Before it writes, it looks whether that is still so: a branch or a tag is where
//! the call says, and a review is of whom and what it says. `refuse` holds for all
//! of them, and `ask` changes nothing.
//!
//! What could not be looked up is said in the line, or the worst is. Nothing is left out
//! in silence.

mod dismiss;
mod release;
mod revert;
mod run;

use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use super::super::line::{Held, LINE};
use super::super::strict::Strict;
use super::super::{FunctionSpec, OK, TextResponse, expect_ok, rules, spec};
use super::merging::around::has_type;
use super::workflows::{self, on};
use super::{WITHIN_MS, place};
use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::events::{self, CalledEmitter};
use crate::gh;
use crate::reads::gh::{failure, graphql};
use crate::reads::{refs, who};
use crate::repo::Repo;

/// The ids, for a test that every write has its place.
pub const ASKED: [&str; 4] = [run::ID, release::ID, revert::ID, dismiss::ID];

const NOTHING: &str = "Nothing was done.";
const TOO_LONG: &str =
    "What it is about has to fit into the line a person reads, and here it doesn't.";
/// Where an agent finds a commit.
const SEE_REF: &str = "github::ref::view gives it for a branch or a tag";

/// Why it is refused, whatever a person says: a code, and the words.
type Problem = (&'static str, String);

trait Asked: DeserializeOwned + JsonSchema + Send + Sync + 'static {
    const ID: &'static str;
    const DESCRIBE: &'static str;
    const DESC: &'static str;

    fn repo(&self) -> &Repo;
    fn number(&self) -> Option<u64> {
        None
    }
    /// The commit whose workflows matter, when the call names one.
    fn commit(&self) -> Option<&str> {
        None
    }
    /// What is wrong with the call by itself.
    fn lacks(&self) -> Option<Problem> {
        None
    }
    /// What GitHub says of it: `r0` is the repository.
    fn look(&self, cfg: &Config) -> impl Future<Output = Result<Value, Error>> + Send;
    /// What is not as the call says. `is_all`: `seen` is a whole look, so what is
    /// missing in it is not there.
    fn problem(&self, seen: &Value, is_all: bool) -> Option<Problem>;
    /// Whether the line has room for all that it has to say, whatever GitHub says.
    fn fits(&self) -> bool;
    /// `seen`: null for what nobody knows.
    fn line(&self, seen: &Value) -> String;
    fn args(&self, seen: &Value) -> Vec<String>;
}

/// An answer with all of its parts. What GitHub keeps back looks as if it were not
/// there, so half an answer is none: nothing is written then, and the line says the
/// worst.
async fn all_of(
    cfg: &Config,
    host: Option<&str>,
    query: &str,
    vars: Value,
) -> Result<Value, Error> {
    let found = graphql(cfg, host, query, vars).await?;
    match found.problems.first() {
        None => Ok(found.data),
        Some(kept) => {
            let why = format!(
                "{NOTHING} GitHub keeps a part of the answer back: {}",
                kept.message
            );
            Err(failure("github_error", why))
        }
    }
}

/// The part of a look that a former one has: the workflows of a commit.
fn known(at: Value) -> Value {
    json!({ "r0": { "at": at } })
}

/// Whether a workflow takes one of these types of an event. Without types it takes each
/// of them.
fn has_kind(event: &Yaml, kinds: &[&str]) -> Option<bool> {
    match event.get("types") {
        None | Some(Yaml::Null) => Some(true),
        _ => has_type(event, kinds),
    }
}

/// Whether a workflow of one of these commits listens to one of its events: none when
/// nobody can tell. `may`: whether what it says of the event can be what happens.
fn listens(commits: &[(&Value, &[&str])], may: impl Fn(&str, &Yaml) -> bool) -> Option<bool> {
    let mut is_sure = true;
    for (commit, events) in commits {
        for (_, flow) in workflows::read(commit)? {
            let Some(flow) = flow else {
                is_sure = false;
                continue;
            };
            let starts = |event: &&str| on(&flow, event).is_some_and(|more| may(event, more));
            if events.iter().any(starts) {
                return Some(true);
            }
        }
    }
    is_sure.then_some(false)
}

async fn write<W: Asked>(iii: &IIIClient, cfg: &Config, call: W) -> Result<TextResponse, Error> {
    let no = |(code, why): Problem| failure(code, format!("{NOTHING} {why}"));
    if let Some(problem) = call.lacks() {
        return Err(no(problem));
    }
    if !call.fits() {
        return Err(failure("too_long", format!("{NOTHING} {TOO_LONG}")));
    }
    let written = call.repo().clone();
    rules::refuse(iii, cfg, &written).await?;
    let seen = call.look(cfg).await?;
    place(&seen["r0"], &written, call.number(), Some(W::ID), NOTHING)?;
    if let Some(problem) = call.problem(&seen, true) {
        return Err(no(problem));
    }
    let done = gh::run(cfg, &call.args(&seen), None, None).await;
    // Even a failed one may have written something.
    crate::reads::forget();
    let done = expect_ok(W::ID, done.map_err(Error::from)?, OK)?;
    Ok(TextResponse::of(&done))
}

/// The end is what matters: a reason that is too long gives way to it.
fn refusal(id: &str, why: &str) -> String {
    const END: &str = " It is refused, whatever you answer.";
    let start = format!("GitHub: {id}. ");
    let room = LINE.saturating_sub(start.chars().count() + END.chars().count());
    if why.chars().count() <= room {
        return format!("{start}{why}{END}");
    }
    let part: String = why.chars().take(room.saturating_sub(1)).collect();
    format!("{start}{part}\u{2026}{END}")
}

async fn describe<W: Asked>(iii: &IIIClient, cfg: &Config, held: Held) -> String {
    let refused = |why: &str| refusal(W::ID, why);
    let within = Duration::from_millis(held.within_ms.unwrap_or(WITHIN_MS).min(4_000));
    let until = tokio::time::Instant::now() + within;
    let Ok(Strict(call)) = serde_json::from_value::<Strict<W>>(held.arguments) else {
        return refused("The call can't be read.");
    };
    if let Some((_, why)) = call.lacks() {
        return refused(&why);
    }
    if !call.fits() {
        return refused(TOO_LONG);
    }
    let to = call.repo();
    let listed = tokio::time::timeout_at(until, rules::refused_by_name(iii, to));
    let looked = tokio::time::timeout_at(until, call.look(cfg));
    let before = async {
        let commit = call.commit()?;
        let account = who::account(cfg, to.parts().0);
        let account = tokio::time::timeout_at(until, account).await.ok()?.ok()?;
        refs::kept(&account.key, to, &commit.to_ascii_lowercase())
    };
    let (listed, looked, before) = tokio::join!(listed, looked, before);
    if let Some(why) = listed.ok().flatten() {
        return refused(why);
    }
    let looked = looked.ok().and_then(Result::ok);
    let is_all = looked.is_some();
    let seen = looked.or_else(|| before.map(known)).unwrap_or_default();
    match call.problem(&seen, is_all) {
        Some((_, why)) => refused(&why),
        None => call.line(&seen),
    }
}

/// The documents, for a test against GitHub's schema.
pub(super) fn documents() -> Vec<(&'static str, String)> {
    vec![
        ("asked, a run", run::query()),
        ("asked, a release", release::query()),
        ("asked, a commit", release::COMMIT_QUERY.into()),
        ("asked, a revert", revert::query()),
        ("asked, a review", dismiss::query()),
    ]
}

fn of<W: Asked>() -> FunctionSpec {
    spec::<W, TextResponse>(W::ID, W::DESC)
}

/// What each takes with the rules: other fields than without.
pub(super) fn catalog() -> Vec<FunctionSpec> {
    vec![
        of::<run::Request>(),
        of::<release::Request>(),
        of::<revert::Request>(),
        of::<dismiss::Request>(),
    ]
}

fn register_one<W: Asked>(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    let (client, cells, emitter) = (iii.clone(), cell.clone(), emitter.clone());
    let mut metadata = crate::titles::metadata(W::ID);
    metadata["approval_describe"] = json!(W::DESCRIBE);
    let handler = move |Strict(call): Strict<W>| {
        let (client, cell, emitter) = (client.clone(), cells.clone(), emitter.clone());
        async move {
            let about = events::summarize_args(&call.args(&Value::Null));
            let repo = Some(call.repo().as_str().to_string());
            events::run_and_emit(&emitter, W::ID, about, repo, true, async move {
                let cfg = cell.read().await.clone();
                write(&client, &cfg, call).await
            })
            .await
        }
    };
    iii.register_function(
        W::ID,
        RegisterFunction::new_async(handler)
            .description(W::DESC)
            .metadata(metadata),
    );
    let (client, cell) = (iii.clone(), cell.clone());
    let describer = move |held: Held| {
        let (client, cell) = (client.clone(), cell.clone());
        async move {
            let cfg = cell.read().await.clone();
            let line = describe::<W>(&client, &cfg, held).await;
            Ok::<_, Error>(json!({ "summary": line }))
        }
    };
    iii.register_function(
        W::DESCRIBE,
        RegisterFunction::new_async(describer)
            .description(format!(
                "Describes a call of {} in one line, for the person who approves it. Changes nothing.",
                W::ID
            ))
            .metadata(json!({ "internal": true, "read_only": true })),
    );
}

pub(super) fn register(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    register_one::<run::Request>(iii, cell, emitter);
    register_one::<release::Request>(iii, cell, emitter);
    register_one::<revert::Request>(iii, cell, emitter);
    register_one::<dismiss::Request>(iii, cell, emitter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_reason_leaves_room_for_what_comes_of_it() {
        let end = " It is refused, whatever you answer.";
        assert_eq!(refusal("a::b", "No."), format!("GitHub: a::b. No.{end}"));
        for length in 150..400 {
            let line = refusal(run::ID, &"\u{e9}".repeat(length));
            assert!(
                line.chars().count() <= LINE && line.ends_with(end),
                "{line}"
            );
        }
    }
}
