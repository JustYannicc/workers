//! A repository where a bot lands: the bot is told, with a comment that names
//! the commit and then with its label, and nothing is merged here.

use iii_sdk::errors::Error;
use serde_json::Value;

use super::super::super::line::{may_name, quoted};
use super::super::super::pr::{self, CommentRequest, LabelRequest};
use super::*;

/// What is asked about the pull request besides the rest.
pub(super) const OF_PULL: &str = "labels(first: 100) { nodes { name } }
        comments(last: 20) { nodes { url body author { ... on User { id } ... on Bot { id } } } }";

const HEAD: &str = "{head}";

/// Why nothing can be told with what the list says: a mistake in it.
pub(super) fn mistake(bot: &Landing) -> Option<&'static str> {
    let Landing { label, comment, .. } = bot;
    let is_plain = |text: &str| !text.contains(char::is_control) && text.trim() == text;
    if !comment.contains(HEAD) {
        return Some("the comment of repository_rules.queue has no {head}");
    }
    if !is_plain(comment) || may_name(comment) {
        return Some("the comment of repository_rules.queue is not one line, or names somebody");
    }
    // gh reads several labels in one text with a comma or a quote.
    if label.is_empty() || !is_plain(label) || label.contains([',', '"']) {
        return Some("the label of repository_rules.queue is none that gh takes");
    }
    None
}

fn has_label(item: &Value, label: &Value) -> bool {
    let on = item["labels"]["nodes"].as_array();
    label.is_string() && on.is_some_and(|on| on.iter().any(|one| one["name"] == *label))
}

/// The comment is written and the rest is not: nobody should write it again.
fn half(url: &str, why: &str) -> Error {
    failure(
        "half_queued",
        format!("{NOTHING} The comment for the bot is written ({url}), but {why}."),
    )
}

/// `call` has the commit that was looked at.
pub(super) async fn queue(
    cfg: &Config,
    call: &MergeRequest,
    bot: &Landing,
    seen: &Seen,
) -> Result<MergeResponse, Error> {
    let head = call.head_sha.as_deref().unwrap_or_default();
    let text = bot.comment.replace(HEAD, head);
    let me = &seen.data["viewer"]["id"];
    let label = &seen.there()["label"]["name"];
    let is_ours = |one: &Value| one["body"] == text.as_str() && one["author"]["id"] == *me;
    let comments = |item: &Value| -> Vec<Value> {
        let nodes = item["comments"]["nodes"].as_array();
        nodes.cloned().unwrap_or_default()
    };
    // With something after it, it was answered: then it is said anew.
    let last = comments(seen.item()).pop().filter(|last| is_ours(last));
    let is_there = last.is_some();
    let url = match last {
        Some(last) => last["url"].as_str().unwrap_or_default().to_string(),
        None => {
            let comment = CommentRequest {
                repo: call.repo.clone(),
                number: call.number,
                body: text.clone(),
            };
            say(cfg, &pr::comment_args(&comment)).await?
        }
    };
    let had_label = has_label(seen.item(), label);
    if !had_label {
        let with = LabelRequest {
            repo: call.repo.clone(),
            number: call.number,
            add_labels: label.as_str().map(|label| vec![label.to_string()]),
            remove_labels: None,
        };
        if let Err(error) = say(cfg, &pr::label_args(&with)).await {
            return Err(half(&url, &format!("its label is not on: {error}")));
        }
    }

    let look = look(cfg, &call.repo, call, About::Queue, Some(&bot.label));
    let after = match look.await {
        Ok(after) => after,
        Err(error) => return Err(half(&url, &format!("GitHub does not say more: {error}"))),
    };
    let item = after.item();
    // A bot can be that fast.
    if item["state"] != "MERGED" {
        let is_it = |one: &Value| one["url"] == url.as_str() && is_ours(one);
        if item["headRefOid"] != head {
            let now = item["headRefOid"].as_str().unwrap_or("not told");
            return Err(half(
                &url,
                &format!("the newest commit is {now} now, and not the one in it"),
            ));
        }
        if !comments(item).iter().any(is_it) {
            return Err(half(&url, "GitHub does not show it as it was written"));
        }
        if !has_label(item, label) {
            let label = quoted(&bot.label, 60);
            return Err(half(&url, &format!("the label {label} is not on")));
        }
    }
    let note = "The bot there decides how it is merged: `method` was not used.";
    Ok(MergeResponse {
        output: url,
        note: Some(note.into()),
        unchanged: is_there && had_label,
        queued: true,
        ..MergeResponse::default()
    })
}

/// One run of gh that writes, and what it printed.
async fn say(cfg: &Config, args: &[String]) -> Result<String, Error> {
    let done = gh::run(cfg, args, None, None).await;
    crate::reads::forget();
    let done = expect_ok(MERGE_ID, done.map_err(Error::from)?, OK)?;
    Ok(done.stdout.trim().to_string())
}
