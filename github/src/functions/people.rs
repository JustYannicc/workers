//! Who an issue or a pull request is assigned to.
//!
//! gh sends the whole list on github.com, also when it is told to add one, and
//! so takes away whom somebody else added meanwhile. These add and take off
//! only those the call names, through REST.

use std::collections::BTreeSet;

use iii_sdk::errors::Error;
use serde_json::{Value, json};

use super::issue;
use super::steps::{adding, after};
use super::writes::{printed, send};
use super::{OK, TextResponse, argv, expect_ok, push_each};
use crate::config::Config;
use crate::gh;
use crate::reads::gh::{Repo, failure, push_host};
use crate::repo;

/// What an edit is asked for, of an issue or of a pull request.
pub(crate) struct Edit<'a> {
    pub id: &'static str,
    pub repo: &'a repo::Repo,
    pub number: u64,
    /// All but the people, as gh takes it.
    pub args: Vec<String>,
    pub add: &'a Option<Vec<String>>,
    pub remove: &'a Option<Vec<String>>,
}

/// Five parts of its argv name the item; what is after them changes it.
const NAMED: usize = 5;

/// `github::issue::edit`: gh does all but the people.
pub(crate) async fn edit_issue(
    cfg: &Config,
    r: &issue::EditRequest,
) -> Result<TextResponse, Error> {
    let asked = Edit {
        id: issue::EDIT_ID,
        repo: &r.repo,
        number: r.number,
        args: issue::edit_but_people(r),
        add: &r.add_assignees,
        remove: &r.remove_assignees,
    };
    edit(cfg, asked).await
}

/// Labels go in requests of their own, beside the one for the rest: one of
/// them can fail alone, and gh says nothing of the others.
fn is_several(args: &[String]) -> bool {
    let flags = args.iter().skip(NAMED).filter(|arg| arg.starts_with("--"));
    let flags: BTreeSet<&String> = flags.collect();
    flags.len() > 1 && flags.iter().any(|flag| flag.ends_with("-label"))
}

pub(crate) async fn edit(cfg: &Config, asked: Edit<'_>) -> Result<TextResponse, Error> {
    let repo = Repo::from(asked.repo);
    let mut args = asked.args;
    // Who `@copilot` is, only gh knows. Those it still sends its own way.
    let split = |names: &Option<Vec<String>>| -> (Vec<String>, Vec<String>) {
        let all = names.iter().flatten().cloned();
        all.partition(|name| name.starts_with('@') && name != "@me")
    };
    let (special, mut new) = split(asked.add);
    push_each(&mut args, "--add-assignee", &Some(special));
    let (special, mut gone) = split(asked.remove);
    push_each(&mut args, "--remove-assignee", &Some(special));
    // Before anything is written: this can fail too.
    if new.iter().chain(&gone).any(|name| name == "@me") {
        let me = signed_in(cfg, &repo).await?;
        for name in new.iter_mut().chain(gone.iter_mut()) {
            if name.as_str() == "@me" {
                name.clone_from(&me);
            }
        }
    }
    let name = format!("{}#{}", repo.full(), asked.number);
    let mut done = None;
    // What is on GitHub when the next step fails.
    let mut before: Option<String> = None;
    if args.len() > NAMED || (new.is_empty() && gone.is_empty()) {
        let out = gh::run(cfg, &args, None, None).await.map_err(Error::from)?;
        let out = expect_ok(asked.id, out, OK).map_err(|error| {
            if is_several(&args) {
                adding(error, "Some of it may be done: read it first.")
            } else {
                error
            }
        })?;
        done = Some(TextResponse::of(&out));
        before = Some(format!("{name} is changed"));
    }
    if !new.is_empty() {
        let assigned = assign(cfg, &repo, asked.number, ("POST", &new)).await;
        let url = assigned.map_err(|error| {
            let error = after(before.as_deref(), "assigning people", error);
            if gone.is_empty() {
                error
            } else {
                adding(error, "Nobody was taken off.")
            }
        })?;
        done = done.or_else(|| Some(TextResponse::printed(url)));
        before = Some(format!(
            "{name} is changed, and {} assigned",
            new.join(", ")
        ));
    }
    if !gone.is_empty() {
        let off = assign(cfg, &repo, asked.number, ("DELETE", &gone)).await;
        let url = off.map_err(|error| after(before.as_deref(), "taking people off", error))?;
        done = done.or_else(|| Some(TextResponse::printed(url)));
    }
    Ok(done.unwrap_or_default())
}

/// Who `@me` is.
async fn signed_in(cfg: &Config, repo: &Repo) -> Result<String, Error> {
    let mut args = argv(["api", "user", "--jq", ".login"]);
    push_host(&mut args, repo.host.as_deref());
    printed(cfg, &args, None).await
}

fn has(list: &[String], one: &str) -> bool {
    list.iter().any(|x| x.eq_ignore_ascii_case(one))
}

/// Answers the item's address.
async fn assign(
    cfg: &Config,
    repo: &Repo,
    number: u64,
    (method, logins): (&str, &[String]),
) -> Result<String, Error> {
    let path = format!("issues/{number}/assignees");
    let body = json!({ "assignees": logins });
    let answer = send(cfg, repo, (method, &path), &body, ".").await?;
    let item: Value = serde_json::from_str(&answer).unwrap_or_default();
    if let Some(now) = item["assignees"].as_array() {
        // GitHub passes over whom it can't assign, and everybody when the
        // login has no such right, without a word.
        let now: Vec<String> = now
            .iter()
            .filter_map(|one| one["login"].as_str().map(str::to_string))
            .collect();
        let adds = method == "POST";
        let left = logins.iter().filter(|name| has(&now, name) != adds);
        let left: Vec<&str> = left.map(String::as_str).collect();
        if !left.is_empty() {
            let (what, others) = if adds {
                ("did not assign", "The others to assign are assigned.")
            } else {
                ("did not take off", "The others to take off are off.")
            };
            let mut why = format!(
                "GitHub {what} {}: this login may not do it, or they can't be assigned there.",
                left.join(", ")
            );
            if left.len() < logins.len() {
                why = format!("{why} {others}");
            }
            return Err(failure("not_assigned", why));
        }
    }
    Ok(item["html_url"].as_str().unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_with_labels_and_more_can_end_half_way() {
        let of = |more: Value| {
            let mut asked = json!({ "repo": "o/r", "number": 7 });
            let more = more.as_object().unwrap().clone();
            asked.as_object_mut().unwrap().extend(more);
            let r: issue::EditRequest = serde_json::from_value(asked).unwrap();
            is_several(&issue::edit_but_people(&r))
        };
        assert!(of(json!({ "add_labels": ["bug"], "milestone": "2.5" })));
        assert!(of(
            json!({ "add_labels": ["bug"], "remove_labels": ["ui"] })
        ));
        assert!(!of(json!({ "add_labels": ["bug", "ui"] })));
        // One request for both.
        assert!(!of(json!({ "title": "Again", "milestone": "2.5" })));
    }
}
