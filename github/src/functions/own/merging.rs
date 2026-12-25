//! `github::pr::merge` with `--repository-rules`: by itself only in a repository
//! that nobody but the signed-in account can write to, and only a pull request
//! with nothing left open. Whether a chat may call it is up to its policy.
//! It merges the commit that was looked at, or none. Everywhere else it refuses
//! and names `github::pr::merge-any`, which a person is asked about.
//!
//! What GitHub leaves out of its answer counts against the merge. Neither of the
//! two gets past a protection, also for an account that may: gh would send a
//! merge while GitHub still works out whether something holds it back, and
//! GitHub lets such an account through then.

mod around;
mod checks;
pub(super) mod closing;
mod decision;
mod deploys;
mod github;
mod landing;
mod look;
mod owner;
mod said;

use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use self::checks::Stop;
use self::decision::{cannot, judge};
pub(super) use self::look::documents;
use self::look::{AGAIN_AFTER, About, Seen, is_working, look};
use self::said::{TOO_LONG, line};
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

const ANY_ID: &str = "github::pr::merge-any";
const ANY_DESC: &str = "Merge a pull request where a person has to be asked first: github::pr::merge refuses with ask_first there and names this function. Takes the same, and needs head_sha and base: the commit and the branch that the person reads. Never gets past a protection of the branch.";
const DESCRIBE_ID: &str = "github::pr::merge-any::describe";
const NOTHING: &str = "Nothing was merged.";
/// So long the workflows around a pull request may take to be told.
const AROUND: Duration = Duration::from_secs(5);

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
}

// ---- the call ----

/// Why neither of the two takes it, by what it says itself.
fn refused(call: &MergeRequest, asked: bool) -> Option<(&'static str, &'static str)> {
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
fn told(done: MergeResponse, deploys: &Deploys) -> MergeResponse {
    let words = deploys.words(usize::MAX);
    MergeResponse {
        sets_off: words.strip_prefix(", ").map(str::to_string),
        deploys: deploys.sure.iter().chain(&deploys.maybe).cloned().collect(),
        deploys_unknown: deploys.is_unknown,
        ..done
    }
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
    if asked && line(&call, &Heard::default(), None).is_none() {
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
    let mut standing = rules::standing(iii, cfg, &written, asked, NOTHING).await?;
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
        Standing::Queues(_, bot) => (About::Queue, Some(bot)),
        _ => (About::Merge, None),
    };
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
    // It decides something only where no check ran, and holds nothing up for long.
    let (around, deploys) = match about {
        About::Queue => (None, Deploys::default()),
        _ => {
            let to = now.as_ref().unwrap_or(&written);
            let looks = around::look(cfg, to, call.number);
            let looked = tokio::time::timeout(AROUND, looks).await;
            let around = looked.ok().and_then(Result::ok);
            let listed = rules::deploys(iii, to).await;
            let deploys = deploys::look(cfg, to, around.as_ref(), listed).await;
            (around, deploys)
        }
    };
    if !asked && let Err(stop) = judge(&call, &seen, &standing, about, around.as_ref()) {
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
                queue: item["isMergeQueueEnabled"].as_bool(),
                elsewhere: closing::elsewhere(&seen).ok(),
                title: item["title"].as_str().map(str::to_string),
                why: Some(why.to_string()),
                deploys: Some(deploys),
                ..Heard::default()
            };
            memory::remember(key, heard, began);
        }
        let first = match &stop {
            Stop::Later(why) if call.auto == Some(true) => format!(
                "`auto` waits only for what the branch requires, and not for this: {why}. Try again later, or ask a person first"
            ),
            Stop::Later(why) => format!("try again later, {why}. Or ask a person first"),
            Stop::Asks(why) => format!("a person has to be asked first, {why}"),
        };
        return Err(failure("ask_first", refusal(&first, &call, item)));
    }
    if call.head_sha.is_none() {
        call.head_sha = whole_commit("head_sha", item["headRefOid"].as_str())?;
    }
    match bot {
        Some(bot) => landing::queue(cfg, &call, bot, &seen).await,
        None => carry_out(id, cfg, &call)
            .await
            .map(|done| told(done, &deploys)),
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

/// The line, and whether a bot is passed by. Not known counts as one.
async fn describe(iii: &IIIClient, cfg: &Config, held: Held) -> (String, bool) {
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
    if refused(&call, true).is_some() {
        return refusal("It does not say which commit, and into which branch.");
    }
    if line(&call, &Heard::default(), None).is_none() {
        return refusal(TOO_LONG);
    }
    let until = tokio::time::Instant::now() + within;
    let bot = tokio::time::timeout_at(until, rules::bots_by_name(iii, &call.repo));
    let heard = hear(cfg, &call, until);
    let (bot, heard) = tokio::join!(bot, heard);
    let bot = bot.ok().flatten().map(|bots| !bots.is_empty());
    if heard.queue == Some(true) && call.auto != Some(true) {
        return refusal("The branch has a merge queue, so it needs `auto: true`.");
    }
    let said = line(&call, &heard, bot);
    (said.unwrap_or_default(), bot != Some(false))
}

/// What the open one saw a moment ago, or what GitHub says when it comes in time.
/// That it closes nothing elsewhere takes the messages too, which are not asked
/// for here.
async fn hear(cfg: &Config, call: &MergeRequest, until: tokio::time::Instant) -> Heard {
    let host = call.repo.parts().0;
    let account = tokio::time::timeout_at(until, who::account(cfg, host)).await;
    if let Ok(Ok(account)) = account {
        let (head, base) = (call.head_sha.as_deref(), call.base.as_deref());
        let key = Key::of(&account.key, &call.repo, MERGE_ID, &needs(call));
        let key = key.and(&ways(call, head, base));
        if let Some(heard) = memory::recall(&key) {
            return heard;
        }
    }
    let seen = look(cfg, &call.repo, call, About::Asked, None);
    let seen = tokio::time::timeout_at(until, seen).await;
    let seen = seen.ok().and_then(Result::ok);
    let elsewhere = seen.as_ref().and_then(|it| closing::elsewhere(it).ok());
    let item = seen.map(|seen| seen.item().clone()).unwrap_or_default();
    Heard {
        elsewhere,
        title: item["title"].as_str().map(str::to_string),
        queue: item["isMergeQueueEnabled"].as_bool(),
        ..Heard::default()
    }
}

// ---- registration ----

fn open_desc() -> String {
    format!(
        "{MERGE_DESC} Runs only in repositories that nobody but the signed-in account can write to, for a pull request of that account into the default branch: every check finished and green, no changes asked for, nothing under .github, not with rebase, and the commit it looked at. Everywhere else it refuses with ask_first and names {ANY_ID}, which asks a person. In a repository on repository_rules.queue a bot lands: there it writes the bot's comment and label, and answers queued."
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
        let desc = if asked {
            metadata["approval_describe"] = json!(DESCRIBE_ID);
            ANY_DESC.to_string()
        } else {
            open_desc()
        };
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
    let (client, cell) = (iii.clone(), cell.clone());
    let describer = move |held: Held| {
        let (client, cell) = (client.clone(), cell.clone());
        async move {
            let cfg = cell.read().await.clone();
            let (summary, past_bot) = describe(&client, &cfg, held).await;
            // A merge is a push, which most workflows listen to.
            Ok::<_, Error>(json!({ "summary": summary, "may_start": true, "past_bot": past_bot }))
        }
    };
    iii.register_function(
        DESCRIBE_ID,
        RegisterFunction::new_async(describer)
            .description(
                "Describes a call of github::pr::merge-any in one line, for the person who approves it. Changes nothing.",
            )
            .metadata(json!({ "internal": true, "read_only": true })),
    );
}

#[cfg(test)]
mod tests;
