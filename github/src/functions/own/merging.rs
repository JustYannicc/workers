//! `github::pr::merge` with `--repository-rules`: by itself only in a repository
//! that nobody but the signed-in account can write to, and only a pull request
//! with nothing left open. Whether a chat may call it is up to its policy.
//! It merges the commit that was looked at, or none. Everywhere else it refuses
//! and names `github::pr::merge-any`, which a person is asked about.
//!
//! What GitHub leaves out of its answer counts against the merge. What it shows as
//! held back, or has not worked out yet, both refuse. What changes in the moment after
//! their last look, they don't see.

mod along;
pub(super) mod around;
mod checks;
pub(super) mod closing;
mod decision;
pub(super) mod deploys;
mod edits;
mod github;
mod landing;
mod look;
mod owner;
mod pulls;
mod said;
mod used;

use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use self::along::Along;
use self::around::Around;
use self::checks::Stop;
use self::decision::{cannot, changes_github, is_unchecked, judge, skipped};
pub(super) use self::look::documents;
use self::look::{AGAIN_AFTER, About, Ends, Seen, ends, is_working, look};
use self::said::{TOO_LONG, Which, line, sets_off};
use super::super::line::{Deploys, Heard, Held, whole};
use super::super::pr::{MERGE_DESC, MERGE_ID, MergeRequest, merge_args};
use super::super::rules::{self, Standing};
use super::super::strict::Strict;
use super::super::writes::whole_commit;
use super::super::{FunctionSpec, OK, TextResponse, expect_ok, spec};
use super::calls::Needs;
use super::memory::{self, Key};
use super::{WITHIN_MS, place, turn};
use crate::config::{Config, Landing};
use crate::configuration::ConfigCell;
use crate::events::{self, CalledEmitter};
use crate::gh;
use crate::reads::gh::failure;
use crate::reads::who;
use crate::repo::Repo;

const ANY_ID: &str = "github::pr::merge-any";
const ANY_DESC: &str = "Merge a pull request where a person has to be asked first: github::pr::merge refuses with ask_first there and names this function. Takes the same, and needs head_sha and base: the commit and the branch that the person reads. What GitHub shows as held back, or has not worked out yet, it refuses.";
const DESCRIBE_ID: &str = "github::pr::merge-any::describe";
const OPEN_DESCRIBE_ID: &str = "github::pr::merge::describe";
const NOTHING: &str = "Nothing was merged.";
/// So long what is only said may take to be told, or what a person decided anyway.
const AROUND: Duration = Duration::from_secs(5);
/// So long the workflows around a pull request may take where a merge without a
/// question rests on them.
const RESTS: Duration = Duration::from_secs(15);

/// What came of a merge.
#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct MergeResponse {
    /// gh's stdout, trimmed: mostly nothing. With `queued` the address of the
    /// comment that the bot goes by.
    pub output: String,
    /// What gh warned about although it ended well, e.g. "Pull request
    /// acme/shop#482 was already merged".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// True when this call changed nothing, since it was so already.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    /// True: it is not merged yet. The bot that lands what is merged there was
    /// told, and does it or says why not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub queued: bool,
    /// What the merge sets off, in words, e.g. `deploys "Shop", may deploy
    /// "Release"`. Only with `--repository-rules`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sets_off: Option<String>,
    /// What it deploys, or may once something else went well: workflows and
    /// environments by their names, and what the configuration says of it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deploys: Vec<String>,
    /// True when there may be more: GitHub did not say all of it, or not in time.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deploys_unknown: bool,
    /// The numbers of other pull requests that GitHub marks as merged with it: their
    /// newest commits are among those of this one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_merges: Vec<u64>,
}

// ---- the call ----

/// Why neither of the two takes it, by what it says itself.
fn refused(call: &MergeRequest, asked: bool) -> Option<(&'static str, &'static str)> {
    if !asked && call.head_sha.is_none() {
        return Some((
            "head_needed",
            "It needs head_sha, the whole id of the commit that was read: github::item gives it as card.pr.head_sha. Read that commit first: what is pushed after it is not merged.",
        ));
    }
    if asked && call.head_sha.is_none() {
        return Some((
            "no_commit",
            "It needs head_sha, the whole id of the commit that was read: github::item gives it as card.pr.head_sha, and the refusal of github::pr::merge names it.",
        ));
    }
    if asked && call.base.is_none() {
        return Some((
            "no_base",
            "It needs base, the branch it goes into: github::item gives it as pull.base, and the refusal of github::pr::merge names it.",
        ));
    }
    None
}

/// Everything that changes why a person is asked: also which commit it was, and
/// where it went.
fn ways(call: &MergeRequest, head: Option<&str>, base: Option<&str>) -> String {
    let MergeRequest {
        method,
        delete_branch,
        auto,
        ..
    } = call;
    format!("{method:?} {delete_branch:?} {auto:?} {head:?} {base:?}")
}

fn needs(call: &MergeRequest) -> Needs<'static> {
    Needs {
        number: Some(call.number),
        ..Needs::default()
    }
}

/// gh looks once more itself, and refuses what a protection holds back. GitHub
/// refuses another commit than `head_sha`.
async fn carry_out(
    id: &'static str,
    cfg: &Config,
    call: &MergeRequest,
) -> Result<MergeResponse, Error> {
    let done = gh::run(cfg, &merge_args(call), None, None).await;
    // Even a failed one may have merged it.
    crate::reads::forget();
    let done = TextResponse::of(&expect_ok(id, done.map_err(Error::from)?, OK)?);
    Ok(MergeResponse {
        output: done.output,
        note: done.note,
        unchanged: done.unchanged,
        ..MergeResponse::default()
    })
}

/// What it sets off, as whoever called it hears it.
fn told(done: MergeResponse, heard: &Heard) -> MergeResponse {
    let deploys = heard.deploys.clone().unwrap_or_default();
    MergeResponse {
        sets_off: sets_off(heard),
        deploys: deploys.sure.into_iter().chain(deploys.maybe).collect(),
        deploys_unknown: deploys.is_unknown,
        also_merges: heard.along.clone().unwrap_or_default(),
        ..done
    }
}

/// What the looks say of it for its line and its answer.
fn heard(
    call: &MergeRequest,
    seen: &Seen,
    around: Option<&Around>,
    along: Option<Along>,
    deploys: Option<Deploys>,
) -> Heard {
    let item = seen.item();
    let queue = item["isMergeQueueEnabled"].as_bool();
    let along = match along::may(call, About::Asked, queue) {
        true => along.map(|along| along.numbers),
        false => Some(Vec::new()),
    };
    let text = |field: &str| item[field].as_str().map(str::to_string);
    Heard {
        title: text("title"),
        base: text("baseRefName"),
        queue,
        github: changes_github(call, seen, around),
        unchecked: is_unchecked(seen, around),
        elsewhere: closing::elsewhere(seen).ok(),
        along,
        deploys,
        used: around.map(used::files).unwrap_or_default(),
        skipped: skipped(seen, around),
        ..Heard::default()
    }
}

/// Where a list has something about a repository that the merge gives a new commit to,
/// a person decides.
fn reaching(standing: Standing, marks: &rules::Marks, seen: &Seen) -> Standing {
    match standing {
        Standing::Asks(_) => standing,
        _ => match marks.reached(seen.feeds()) {
            Some(why) => Standing::Asks(why),
            None => standing,
        },
    }
}

async fn ends_by(
    cfg: &Config,
    to: &Repo,
    number: u64,
    until: tokio::time::Instant,
) -> Option<Ends> {
    let looked = tokio::time::timeout_at(until, ends(cfg, to, number)).await;
    looked.ok()?.ok()?
}

/// The others that it takes along, if it can: none when GitHub does not say in time.
async fn along_by(
    cfg: &Config,
    to: &Repo,
    call: &MergeRequest,
    about: About,
    seen: &Seen,
    ends: Option<&Ends>,
    until: tokio::time::Instant,
) -> Option<Along> {
    let queue = seen.item()["isMergeQueueEnabled"].as_bool();
    let ends = ends.filter(|ends| along::may(call, about, queue) && seen.is_about(ends))?;
    let look = along::look(cfg, to, call.number, ends);
    tokio::time::timeout_at(until, look).await.ok()?.ok()?
}

/// `asked`: a person was, since only `github::pr::merge-any` gets here so.
async fn merge(
    iii: &IIIClient,
    cfg: &Config,
    mut call: MergeRequest,
    asked: bool,
) -> Result<MergeResponse, Error> {
    let written = call.repo.clone();
    call.head_sha = whole_commit("head_sha", call.head_sha.as_deref())?;
    if let Some((code, why)) = refused(&call, asked) {
        return Err(failure(code, format!("{NOTHING} {why}")));
    }
    let which = if asked { Which::Any } else { Which::Open };
    if line(&call, &Heard::default(), None, which).is_none() {
        return Err(failure("too_long", format!("{NOTHING} {TOO_LONG}")));
    }
    let account = match asked {
        true => None,
        false => who::account(cfg, None).await.ok(),
    };
    // Until it is merged: no edit sends it into another branch meanwhile. Before
    // the lists are read, which may change while it waits.
    let _turn = turn(cfg, NOTHING).await?;
    let began = Instant::now();
    let (mut standing, marks) = rules::standing(iii, cfg, &written, asked, NOTHING).await?;
    if written.parts().0.is_some() {
        standing = Standing::Asks("it is on a host of its own".into());
    }
    if let Standing::Queues(_, bot) = &standing
        && let Some(why) = landing::mistake(bot)
    {
        standing = Standing::Asks(why.into());
    }
    let (about, bot) = match &standing {
        _ if asked => (About::Asked, None),
        Standing::Queues(_, bot) => (About::Queue, Some(bot.clone())),
        _ => (About::Merge, None),
    };
    let bot = bot.as_ref();
    if bot.is_some() && (call.delete_branch.is_some() || call.auto.is_some()) {
        return Err(failure(
            "bot_decides",
            format!(
                "{NOTHING} A bot lands what is merged in {}, and decides that itself: leave delete_branch and auto out.",
                written.as_str()
            ),
        ));
    }
    let label = bot.map(|bot| bot.label.as_str());
    let mut seen = look(cfg, &written, &call, about, label).await?;
    let rests = !asked && !matches!(standing, Standing::Asks(_));
    if call.auto != Some(true) && is_working(&seen, rests) {
        tokio::time::sleep(AGAIN_AFTER).await;
        seen = look(cfg, &written, &call, about, label).await?;
    }

    if !asked {
        standing = reaching(standing, &marks, &seen);
    }

    let any = asked.then_some(ANY_ID);
    let now = place(seen.there(), &written, Some(call.number), any, NOTHING)?;
    if let Some(now) = &now {
        // What was looked at is what is merged.
        call.repo = now.clone();
    }
    let item = seen.item();
    if item["__typename"] == "Issue" {
        let why = "That number is an issue.";
        return Err(failure("is_an_issue", format!("{NOTHING} {why}")));
    }
    let id = if asked { ANY_ID } else { MERGE_ID };
    if item["state"] == "MERGED" {
        // gh says so, and does nothing.
        return carry_out(id, cfg, &call).await;
    }
    if let Some((code, why)) = cannot(&call, item, about) {
        return Err(failure(code, format!("{NOTHING} {why}")));
    }
    let to = now.as_ref().unwrap_or(&written);
    // Which workflows listen decides whether it merges without a question. The rest is
    // only said, and holds nothing up for long.
    let around = async {
        if about == About::Queue {
            return (None, None);
        }
        let looks = around::look(cfg, to, call.number);
        let most = if asked { AROUND } else { RESTS };
        let looks = tokio::time::timeout(most, looks);
        let listed = tokio::time::timeout(AROUND, rules::deploys(iii, to));
        let (looked, listed) = tokio::join!(looks, listed);
        let around = looked.ok().and_then(Result::ok);
        let listed = listed.ok().flatten();
        let deploys = deploys::look(cfg, to, around.as_ref(), listed, AROUND).await;
        (around, Some(deploys))
    };
    // Where a person decided, nobody has looked at its commits yet.
    let most = if asked { AROUND } else { RESTS };
    let until = tokio::time::Instant::now() + most;
    let along = async {
        let ends = match asked {
            true => ends_by(cfg, to, call.number, until).await,
            false => seen.ends.clone(),
        };
        let along = along_by(cfg, to, &call, about, &seen, ends.as_ref(), until).await;
        (ends, along)
    };
    let ((around, deploys), (ends, along)) = tokio::join!(around, along);
    seen.ends = ends.filter(|ends| !asked || seen.is_about(ends));
    let judged = |seen: &Seen| {
        let (around, along) = (around.as_ref(), along.as_ref());
        judge(&call, seen, &standing, about, around, along)
    };
    let mut decided = judged(&seen);
    let looked = around.as_ref().zip(seen.ends.as_ref());
    let has_moved = looked.is_some_and(|(around, ends)| !around.is_about(ends));
    if !asked && bot.is_none() && (decided.is_ok() || has_moved) {
        // All that took its time, and a check can have turned red meanwhile, or
        // somebody pushed.
        look::again(cfg, to, call.number, &mut seen).await?;
        if let Some((code, why)) = cannot(&call, seen.item(), about) {
            return Err(failure(code, format!("{NOTHING} {why}")));
        }
        decided = judged(&seen);
    }
    let heard = heard(&call, &seen, around.as_ref(), along, deploys);
    let item = seen.item();
    if !asked && let Err(stop) = decided {
        let why = stop.why();
        // The person is asked next, and reads what was seen here.
        if let Some(before) = account
            && who::account_now(cfg, None).await.ok().as_ref() == Some(&before)
        {
            let to = now.as_ref().unwrap_or(&written);
            // The call may name neither, and the next one has both.
            let [head, base] = ["headRefOid", "baseRefName"].map(|field| item[field].as_str());
            let key = Key::of(&before.key, to, MERGE_ID, &needs(&call));
            let key = key.and(&ways(&call, head, base));
            let heard = Heard {
                why: Some(why.to_string()),
                ..heard
            };
            memory::remember(key, heard, began);
        }
        let first = match &stop {
            Stop::Later(why) if call.auto == Some(true) => format!(
                "`auto` waits only for what the branch requires, and not for this: {why}. Try again later, or ask a person first"
            ),
            Stop::Later(why) => format!("try again later, {why}. Or ask a person first"),
            Stop::Missing(why) => format!(
                "a person has to be asked first, {why}. Or try again in a minute, when it was just pushed"
            ),
            Stop::Asks(why) => format!("a person has to be asked first, {why}"),
        };
        return Err(failure("ask_first", refusal(&first, &call, item)));
    }
    match bot {
        Some(bot) => landing::queue(cfg, &call, bot, &seen).await,
        None => carry_out(id, cfg, &call)
            .await
            .map(|done| told(done, &heard)),
    }
}

/// With both values that the other one needs, to be copied.
fn refusal(first: &str, call: &MergeRequest, item: &Value) -> String {
    format!(
        "{NOTHING} {}#{}: {first}. {ANY_ID} takes the same and asks. It needs head_sha {} and base {}: read that commit before you send it.",
        call.repo.as_str(),
        call.number,
        whole(item["headRefOid"].as_str().unwrap_or("?")),
        whole(item["baseRefName"].as_str().unwrap_or("?")),
    )
}

// ---- the line for the person ----

/// The line, and whether a bot lands there. Not known counts as one.
async fn describe(iii: &IIIClient, cfg: &Config, held: Held, which: Which) -> (String, bool) {
    let within = Duration::from_millis(held.within_ms.unwrap_or(WITHIN_MS).min(4_000));
    let refusal = |why: &str| {
        let line =
            format!("GitHub: merge a pull request. {why} It is refused, whatever you answer.");
        (line, false)
    };
    let Ok(Strict(mut call)) = serde_json::from_value::<Strict<MergeRequest>>(held.arguments)
    else {
        return refusal("The call can't be read.");
    };
    let Ok(head) = whole_commit("head_sha", call.head_sha.as_deref()) else {
        return refusal("Its head_sha is not the whole id of a commit.");
    };
    call.head_sha = head;
    if let Some((_, why)) = refused(&call, which == Which::Any) {
        return refusal(why);
    }
    if line(&call, &Heard::default(), None, which).is_none() {
        return refusal(TOO_LONG);
    }
    let until = tokio::time::Instant::now() + within;
    let bot = tokio::time::timeout_at(until, rules::bots_by_name(iii, &call.repo));
    let refused = tokio::time::timeout_at(until, rules::refused_by_name(iii, &call.repo));
    let heard = hear(iii, cfg, &call, until, which);
    let (bot, refused, heard) = tokio::join!(bot, refused, heard);
    if let Some(why) = refused.ok().flatten() {
        return refusal(why);
    }
    let bot = bot.ok().flatten().map(|bots| !bots.is_empty());
    if which == Which::Any && heard.queue == Some(true) && call.auto != Some(true) {
        return refusal("The branch has a merge queue, so it needs `auto: true`.");
    }
    let said = line(&call, &heard, bot, which);
    (said.unwrap_or_default(), bot != Some(false))
}

/// What the open one saw a moment ago, or what GitHub says when it comes in time:
/// each look by itself, since the first ones are there sooner.
async fn hear(
    iii: &IIIClient,
    cfg: &Config,
    call: &MergeRequest,
    until: tokio::time::Instant,
    which: Which,
) -> Heard {
    let to = &call.repo;
    if which == Which::Any
        && let Ok(Ok(account)) =
            tokio::time::timeout_at(until, who::account(cfg, to.parts().0)).await
    {
        let (head, base) = (call.head_sha.as_deref(), call.base.as_deref());
        let key = Key::of(&account.key, to, MERGE_ID, &needs(call));
        let key = key.and(&ways(call, head, base));
        if let Some(heard) = memory::recall(&key) {
            return heard;
        }
    }
    let seen = async |about: About| {
        let look = look(cfg, to, call, about, None);
        tokio::time::timeout_at(until, look).await.ok()?.ok()
    };
    let around = async {
        let look = around::look(cfg, to, call.number);
        let look = tokio::time::timeout_at(until, look);
        let listed = tokio::time::timeout_at(until, rules::deploys(iii, to));
        let (around, listed) = tokio::join!(look, listed);
        let around = around.ok()?.ok()?;
        let listed = listed.ok().flatten();
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        let deploys = deploys::look(cfg, to, Some(&around), listed, left).await;
        Some((around, deploys))
    };
    let whole = async {
        let seen = seen(About::Merge).await?;
        let ends = seen.ends.as_ref();
        let along = along_by(cfg, to, call, About::Asked, &seen, ends, until).await;
        Some((seen, along))
    };
    // What the open one would say, for the person who is asked about the other.
    let standing = async {
        if which == Which::Open {
            return None;
        }
        let standing = rules::standing(iii, cfg, to, false, NOTHING);
        tokio::time::timeout_at(until, standing).await.ok()?.ok()
    };
    let looks = tokio::join!(seen(About::Asked), whole, around, standing);
    let (first, whole, around, standing) = looks;
    let standing = match (standing, &whole) {
        (Some((standing, marks)), Some((seen, _))) => Some(reaching(standing, &marks, seen)),
        (standing, _) => standing.map(|(standing, _)| standing),
    };
    let (around, deploys) = around.unzip();
    let why = match (&standing, &whole) {
        // A bot lands there, which asks nobody.
        _ if which == Which::Open => Some(None),
        (Some(Standing::Queues(..)), _) => Some(None),
        (Some(_), _) if to.parts().0.is_some() => Some(Some("it is on a host of its own".into())),
        (Some(standing), Some((seen, along))) => {
            let (around, along) = (around.as_ref(), along.as_ref());
            let judged = judge(call, seen, standing, About::Merge, around, along);
            Some(judged.err().map(|stop| stop.why().to_string()))
        }
        _ => None,
    };
    let is_why_unknown = why.is_none();
    let heard = match whole.or(first.map(|seen| (seen, None))) {
        Some((seen, along)) => heard(call, &seen, around.as_ref(), along, deploys),
        None => Heard {
            deploys,
            github: around.as_ref().and_then(Around::changes_github),
            ..Heard::default()
        },
    };
    Heard {
        why: why.flatten(),
        is_why_unknown,
        ..heard
    }
}

// ---- registration ----

fn open_desc() -> String {
    format!(
        "{MERGE_DESC} Runs only in repositories that nobody but the signed-in account can write to, for a pull request of that account with every check finished and green, that closes no issue of another repository and merges no pull request of somebody else along, and merges the commit that head_sha names, which it needs. What it deploys decides nothing, and neither does a change under .github, unless it is one of a workflow that checks the pull request, which asks: `sets_off` in its answer says that, and its describer before. With `auto` it merges later, with whatever is pushed by then, and nobody notices who gets write access meanwhile. Everywhere else it refuses with ask_first and names {ANY_ID}, which asks a person. In a repository on repository_rules.queue a bot lands: there it writes the bot's comment and label, and answers queued."
    )
}

pub(super) fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<MergeRequest, MergeResponse>(MERGE_ID, MERGE_DESC),
        spec::<MergeRequest, MergeResponse>(ANY_ID, ANY_DESC),
    ]
}

pub(super) fn register(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    for asked in [false, true] {
        let (client, cell, emitter) = (iii.clone(), cell.clone(), emitter.clone());
        let id = if asked { ANY_ID } else { MERGE_ID };
        let mut metadata = crate::titles::metadata(id);
        let (desc, describer) = match asked {
            true => (ANY_DESC.to_string(), DESCRIBE_ID),
            false => (open_desc(), OPEN_DESCRIBE_ID),
        };
        metadata["approval_describe"] = json!(describer);
        let handler = move |Strict(call): Strict<MergeRequest>| {
            let (client, cell, emitter) = (client.clone(), cell.clone(), emitter.clone());
            async move {
                let about = events::summarize_args(&merge_args(&call));
                let repo = Some(call.repo.as_str().to_string());
                events::run_and_emit(&emitter, id, about, repo, true, async move {
                    let cfg = cell.read().await.clone();
                    merge(&client, &cfg, call, asked).await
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
    for (which, id, of) in [
        (Which::Open, OPEN_DESCRIBE_ID, MERGE_ID),
        (Which::Any, DESCRIBE_ID, ANY_ID),
    ] {
        let (client, cell) = (iii.clone(), cell.clone());
        let describer = move |held: Held| {
            let (client, cell) = (client.clone(), cell.clone());
            async move {
                let cfg = cell.read().await.clone();
                let (summary, is_with_bot) = describe(&client, &cfg, held, which).await;
                // A merge is a push, which most workflows listen to.
                let mut said = json!({ "summary": summary, "may_start": true });
                if which == Which::Any {
                    said["past_bot"] = json!(is_with_bot);
                }
                Ok::<_, Error>(said)
            }
        };
        iii.register_function(
            id,
            RegisterFunction::new_async(describer)
                .description(format!(
                    "Describes a call of {of} in one line, for the person who approves it. Changes nothing."
                ))
                .metadata(json!({ "internal": true, "read_only": true })),
        );
    }
}

#[cfg(test)]
mod tests;
