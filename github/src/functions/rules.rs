//! `--repository-rules`: `github::pr::create` for an approval policy that
//! sees the name of a function and never the repository in the call.
//!
//! Such a policy can let `github::pr::create` run everywhere or nowhere. With
//! the flag the worker splits it by the lists in `repository_rules` of the
//! configuration, so that a name alone says whether a person is asked:
//!
//! | The repository | `github::pr::create` | `github::pr::create-any` |
//! |---|---|---|
//! | on no list | opens it | opens it |
//! | on `ask`, or nobody can tell whether it is | refuses, `ask_first` | opens it |
//! | on `refuse` | refuses, `takes_none` | refuses, `takes_none` |
//! | GitHub does not say which one it is | refuses, `ask_first` | refuses, `github_error` |
//!
//! GitHub says which repository a name means, and its ids are compared:
//! capitals and a name from before a move change nothing. A list that is
//! missing or can't be read, or an entry that is not known under that name
//! any more, means `ask` for every repository: a mistake in them never lets
//! more through. While they can't be read, `github::pr::create-any` opens
//! nothing either. They are read anew for every call, so that no list from
//! before a change goes on. A flag and not a setting, for the same reason.
//!
//! Neither function lets the project's maintainers push to the head branch, as
//! gh does by default: that is a right of its own, and nobody was asked.

use iii_sdk::IIIClient;
use iii_sdk::errors::Error;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::line::{Held, LINE, TEXTS, named, naming, quoted, whole};
use super::pr::{CREATE_DESC, CreateRequest, create_args};
use super::strict::Strict;
use super::{OK, TextResponse, expect_ok};
use crate::config::{Config, Landing, RepositoryRules};
use crate::configuration::fetch_config;
use crate::gh;
use crate::reads::gh::{failure, graphql};
use crate::repo;

pub const CREATE_ID: &str = super::pr::CREATE_ID;
pub const CREATE_ANY_ID: &str = "github::pr::create-any";
pub const CREATE_ANY_DESC: &str = "Open a pull request in a repository where a person has to be asked first: github::pr::create refuses with ask_first there and names this function. Takes the same. Some projects take no work by AI and answer takes_none here too: give the change to your person instead.";
const DESCRIBE_ID: &str = "github::pr::create-any::describe";

/// What an agent reads of `github::pr::create` while the rules are on.
pub(crate) fn create_desc() -> String {
    format!(
        "{CREATE_DESC} Where a person has to be asked first it refuses with ask_first and names github::pr::create-any. In somebody else's project read CONTRIBUTING.md first: where work by AI is forbidden, open nothing and give the change to your person."
    )
}

/// One entry of a list: a repository, or everything of an owner (`owner/*`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Repo(String, String),
    Owner(String),
    /// Neither: it can't be told what it means.
    Unknown,
}

impl From<&String> for Entry {
    fn from(text: &String) -> Self {
        match text.trim().split('/').collect::<Vec<_>>()[..] {
            [owner, "*"] if repo::is_name(owner) => Self::Owner(owner.into()),
            [owner, name] if repo::is_name(owner) && repo::is_name(name) => {
                Self::Repo(owner.into(), name.into())
            }
            _ => Self::Unknown,
        }
    }
}

/// Whether GitHub knows `entry`, the `n`th that was asked about, by the name it
/// is written with. One that was renamed leaves its name to the next one that
/// takes it.
fn is_known(data: &Value, n: usize, entry: &Entry) -> bool {
    let now = &data[format!("r{n}")];
    let (is, then) = match entry {
        Entry::Repo(owner, name) => (&now["nameWithOwner"], format!("{owner}/{name}")),
        Entry::Owner(owner) => (&now["login"], owner.clone()),
        Entry::Unknown => return false,
    };
    now["id"].is_string() && is.as_str().is_some_and(|is| is.eq_ignore_ascii_case(&then))
}

/// What the lists say of one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// Go ahead there, under the name GitHub gives it.
    Open(String),
    /// A person decides: why, and the name GitHub gives it, if it does.
    Ask(String, Option<String>),
    /// Nothing is opened there.
    Closed(String),
}

/// One question for the repository of the call (`r0`) and for each entry (`r1`…).
fn question(owner: &str, name: &str, entries: &[Entry]) -> (String, Value) {
    let mut takes = vec!["$o0: String!, $n0: String!".to_string()];
    let mut asks =
        vec!["r0: repository(owner: $o0, name: $n0) { id nameWithOwner owner { id } }".to_string()];
    let mut vars = Map::from_iter([("o0".into(), json!(owner)), ("n0".into(), json!(name))]);
    for (n, entry) in (1..).zip(entries) {
        let (owner, name) = match entry {
            Entry::Repo(owner, name) => (owner, Some(name)),
            Entry::Owner(owner) => (owner, None),
            Entry::Unknown => continue,
        };
        vars.insert(format!("o{n}"), json!(owner));
        takes.push(format!("$o{n}: String!"));
        if let Some(name) = name {
            vars.insert(format!("n{n}"), json!(name));
            takes.push(format!("$n{n}: String!"));
            asks.push(format!(
                "r{n}: repository(owner: $o{n}, name: $n{n}) {{ id nameWithOwner }}"
            ));
        } else {
            asks.push(format!(
                "r{n}: repositoryOwner(login: $o{n}) {{ id login }}"
            ));
        }
    }
    let query = format!(
        "query({}) {{\n  {}\n}}",
        takes.join(", "),
        asks.join("\n  ")
    );
    (query, Value::Object(vars))
}

const NOT_KNOWN: &str = "GitHub knows an entry of repository_rules by no such name";

/// `refuse` first, then whatever can't be told, then `ask`. `written` is the
/// name in the call.
fn judge(data: &Value, written: &str, refuse: &[Entry], ask: &[Entry], complete: bool) -> Place {
    let there = &data["r0"];
    // What is refused is so by its name too, while GitHub says nothing of it.
    let is_named = |full: &str, entry: &Entry| match entry {
        Entry::Repo(owner, name) => full.eq_ignore_ascii_case(&format!("{owner}/{name}")),
        Entry::Owner(owner) => {
            let now = full.split('/').next().unwrap_or_default();
            now.eq_ignore_ascii_case(owner)
        }
        Entry::Unknown => false,
    };
    if refuse.iter().any(|entry| is_named(written, entry)) {
        return Place::Closed(written.into());
    }
    let (Some(id), Some(owner), Some(full)) = (
        there["id"].as_str(),
        there["owner"]["id"].as_str(),
        there["nameWithOwner"].as_str(),
    ) else {
        let why = "GitHub does not say which repository that is";
        return Place::Ask(why.into(), None);
    };
    let id_of = |n: usize| data[format!("r{n}")]["id"].as_str();
    let is_it = |n: usize, entry: &Entry| match entry {
        Entry::Repo(..) => id_of(n) == Some(id),
        Entry::Owner(_) => id_of(n) == Some(owner),
        Entry::Unknown => false,
    };
    let ask_for = |why: &str| Place::Ask(why.into(), Some(full.into()));
    let mut refused = (1..).zip(refuse);
    let mut asked = (1 + refuse.len()..).zip(ask);
    if refused.any(|(n, entry)| is_it(n, entry) || is_named(full, entry)) {
        return Place::Closed(full.into());
    }
    if !complete {
        return ask_for("a list of repository_rules is missing or can't be read");
    }
    if !(1..)
        .zip(refuse.iter().chain(ask))
        .all(|(n, entry)| is_known(data, n, entry))
    {
        return ask_for(NOT_KNOWN);
    }
    if asked.any(|(n, entry)| is_it(n, entry)) {
        return ask_for("it is on repository_rules.ask");
    }
    Place::Open(full.into())
}

fn entries(list: &Option<Vec<String>>) -> Vec<Entry> {
    list.iter().flatten().map(Entry::from).collect()
}

async fn look(cfg: &Config, rules: &RepositoryRules, to: &repo::Repo) -> Result<Place, Error> {
    let RepositoryRules { ask, refuse, .. } = rules;
    let complete = ask.is_some() && refuse.is_some();
    let (refuse, ask) = (entries(refuse), entries(ask));
    let (host, owner, name) = to.parts();
    let all: Vec<Entry> = refuse.iter().chain(&ask).cloned().collect();
    let (query, vars) = question(owner, name, &all);
    let found = graphql(cfg, host, &query, vars).await?;
    let written = format!("{owner}/{name}");
    Ok(
        match judge(&found.data, &written, &refuse, &ask, complete) {
            // The lists name repositories on the host gh itself uses.
            Place::Open(full) if host.is_some() => {
                Place::Ask("it is on a host of its own".into(), Some(full))
            }
            place => place,
        },
    )
}

const NOTHING: &str = "Nothing was opened.";

/// The lists as they are now. `asked`: a person was. `nothing`: what did not
/// happen when they can't be read then.
async fn lists(
    iii: &IIIClient,
    written: &str,
    asked: bool,
    nothing: &str,
) -> Result<RepositoryRules, Error> {
    match fetch_config(iii).await {
        Ok(now) => Ok(now.repository_rules),
        // The person who said yes was not told that nobody knows.
        Err(error) if asked => {
            tracing::warn!(%error, "repository_rules can't be read: nothing is done");
            Err(failure(
                "rules_unreadable",
                format!(
                    "{nothing} repository_rules can't be read, so nobody can tell whether {written} is on refuse. Try again later, or give the change to your person."
                ),
            ))
        }
        Err(error) => {
            tracing::warn!(%error, "repository_rules can't be read: a person is asked");
            Ok(RepositoryRules::default())
        }
    }
}

fn takes_none(full: &str, nothing: &str) -> Error {
    failure(
        "takes_none",
        format!(
            "{nothing} {full} is on the list of projects this worker opens nothing in, such as those that take no work by AI. Give the change to your person instead."
        ),
    )
}

/// `refuse` for what is no pull request: `ask` is about those alone. Answers
/// why a person is asked, when nobody can tell whether it is on the list.
pub(crate) async fn refuse(
    iii: &IIIClient,
    cfg: &Config,
    to: &repo::Repo,
    asked: bool,
) -> Result<Option<String>, Error> {
    let rules = RepositoryRules {
        ask: Some(Vec::new()),
        ..lists(iii, to.as_str(), asked, NOTHING).await?
    };
    match look(cfg, &rules, to).await? {
        Place::Closed(full) => Err(takes_none(&full, NOTHING)),
        Place::Ask(why, _) => Ok(Some(why)),
        Place::Open(_) => Ok(None),
    }
}

/// What a merge may do in a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Standing {
    /// It is on `merge`: its id.
    Merges(String),
    /// It is on `queue`: its id, and how its bot is told.
    Queues(String, Landing),
    /// A person is asked: why.
    Asks(String),
}

/// The entries of the lists that a merge goes by, in the order they are asked.
fn of_merging(rules: &RepositoryRules) -> [Vec<Entry>; 4] {
    let bots = rules.queue.iter().flatten();
    [
        entries(&rules.refuse),
        entries(&rules.ask),
        entries(&rules.merge),
        bots.map(|bot| Entry::from(&bot.repository)).collect(),
    ]
}

/// None: nothing is merged there at all.
fn stand(data: &Value, written: &str, rules: &RepositoryRules) -> Option<Standing> {
    let [refuse, ask, merge, queue] = of_merging(rules);
    let complete = rules.refuse.is_some() && rules.ask.is_some();
    let asks = |why: &str| Some(Standing::Asks(why.into()));
    match judge(data, written, &refuse, &ask, complete) {
        Place::Closed(_) => return None,
        Place::Ask(why, _) => return Some(Standing::Asks(why)),
        Place::Open(_) => {}
    }
    let id = |n: usize| data[format!("r{n}")]["id"].as_str();
    let first = 1 + refuse.len() + ask.len();
    let merges = (first..).zip(&merge);
    let bots = (first + merge.len()..).zip(&queue);
    // An owner's whole is nobody's look at each of them.
    let is_one =
        |(n, entry): (usize, &Entry)| matches!(entry, Entry::Repo(..)) && is_known(data, n, entry);
    if !merges.clone().chain(bots.clone()).all(is_one) {
        return asks(NOT_KNOWN);
    }
    let is_it = |n: usize| id(n).is_some() && id(n) == id(0);
    let told = bots.map(|(n, _)| n).zip(rules.queue.iter().flatten());
    let told: Vec<&Landing> = told
        .filter(|(n, _)| is_it(*n))
        .map(|(_, bot)| bot)
        .collect();
    let is_listed = merges.map(|(n, _)| n).any(is_it);
    let here = id(0).unwrap_or_default().to_string();
    match told[..] {
        [bot] => Some(Standing::Queues(here, bot.clone())),
        [] if is_listed => Some(Standing::Merges(here)),
        [] if rules.merge.is_none() => asks("repository_rules.merge is missing or can't be read"),
        [] => asks("it is not on repository_rules.merge"),
        _ => asks("it is on repository_rules.queue more than once"),
    }
}

/// What the lists say of a merge there. `asked`: a person was.
pub(crate) async fn standing(
    iii: &IIIClient,
    cfg: &Config,
    to: &repo::Repo,
    asked: bool,
    nothing: &str,
) -> Result<Standing, Error> {
    let rules = lists(iii, to.as_str(), asked, nothing).await?;
    let (host, owner, name) = to.parts();
    let (query, vars) = question(owner, name, &of_merging(&rules).concat());
    let found = graphql(cfg, host, &query, vars).await?;
    let written = format!("{owner}/{name}");
    stand(&found.data, &written, &rules).ok_or_else(|| takes_none(&written, nothing))
}

/// The bots that land there, or why nobody can tell. Without a list of them none
/// does, and GitHub is not asked.
pub(crate) async fn bots(
    iii: &IIIClient,
    cfg: &Config,
    to: &repo::Repo,
) -> Result<Result<Vec<Landing>, &'static str>, Error> {
    let Ok(now) = fetch_config(iii).await else {
        return Ok(Err("repository_rules can't be read"));
    };
    // As without the whole entry: then nobody knows what was in it.
    if now.repository_rules.ask.is_none() {
        return Ok(Err("repository_rules.ask is missing"));
    }
    let told = now.repository_rules.queue.unwrap_or_default();
    if told.is_empty() {
        return Ok(Ok(told));
    }
    let entries: Vec<Entry> = told
        .iter()
        .map(|bot| Entry::from(&bot.repository))
        .collect();
    let (host, owner, name) = to.parts();
    let (query, vars) = question(owner, name, &entries);
    let data = graphql(cfg, host, &query, vars).await?.data;
    Ok(which(&data, &entries, told))
}

fn which(
    data: &Value,
    entries: &[Entry],
    told: Vec<Landing>,
) -> Result<Vec<Landing>, &'static str> {
    let id = |n: usize| data[format!("r{n}")]["id"].as_str();
    let is_one =
        |(n, entry): (usize, &Entry)| matches!(entry, Entry::Repo(..)) && is_known(data, n, entry);
    if id(0).is_none() || !(1..).zip(entries).all(is_one) {
        return Err(NOT_KNOWN);
    }
    let here = (1..).zip(told).filter(|(n, _)| id(*n) == id(0));
    Ok(here.map(|(_, bot)| bot).collect())
}

/// The bots that land there, by the name alone: for a line, which has no time to
/// ask GitHub. None when nobody can tell.
pub(crate) async fn bots_by_name(iii: &IIIClient, to: &repo::Repo) -> Option<Vec<Landing>> {
    let rules = fetch_config(iii).await.ok()?.repository_rules;
    rules.ask?;
    let bots = rules.queue.unwrap_or_default().into_iter();
    let is_there = |bot: &Landing| bot.repository.trim().eq_ignore_ascii_case(to.as_str());
    Some(bots.filter(is_there).collect())
}

/// `asked`: a person was, since only `github::pr::create-any` gets here so.
pub(crate) async fn create(
    iii: &IIIClient,
    cfg: &Config,
    mut r: CreateRequest,
    asked: bool,
) -> Result<TextResponse, Error> {
    let written = r.repo.as_str().to_string();
    if asked && line(&call_of(&r)).is_none() {
        return Err(failure(
            "too_long",
            format!("Nothing was opened. {TOO_LONG}"),
        ));
    }
    let rules = lists(iii, &written, asked, NOTHING).await?;
    let name = match look(cfg, &rules, &r.repo).await? {
        Place::Closed(full) => return Err(takes_none(&full, NOTHING)),
        Place::Ask(why, _) if !asked => {
            return Err(failure(
                "ask_first",
                format!(
                    "Nothing was opened. A person has to be asked first about {written}: {why}. {CREATE_ANY_ID} takes the same and asks."
                ),
            ));
        }
        // The person read a name, and nobody knows what it means.
        Place::Ask(why, None) => {
            return Err(failure(
                "github_error",
                format!(
                    "Nothing was opened. {why}: {written}. Try again later, or give the change to your person."
                ),
            ));
        }
        Place::Ask(_, Some(name)) | Place::Open(name) => name,
    };
    let (host, owner, repo) = r.repo.parts();
    let is_same = name.eq_ignore_ascii_case(&format!("{owner}/{repo}"));
    if asked && !is_same {
        // The person read the other name.
        let name = host.map_or(name.clone(), |host| format!("{host}/{name}"));
        return Err(failure(
            "moved",
            format!(
                "Nothing was opened. {written} is {name} now. Call {CREATE_ANY_ID} again with that name, so that the person reads which one it is."
            ),
        ));
    }
    if host.is_none() {
        r.repo = name
            .parse()
            .map_err(|why: &str| failure("github_error", why))?;
    }
    let id = if asked { CREATE_ANY_ID } else { CREATE_ID };
    let mut args = create_args(&r);
    args.push("--no-maintainer-edit".into());
    let out = gh::run(cfg, &args, None, None).await.map_err(Error::from)?;
    crate::reads::forget();
    expect_ok(id, out, OK).map(|out| TextResponse::of(&out))
}

/// The arguments as the gate holds them.
fn call_of(r: &CreateRequest) -> Value {
    json!({
        "repo": r.repo.as_str(), "title": r.title, "body": r.body,
        "head": r.head.as_str(), "base": r.base, "draft": r.draft,
    })
}

const TOO_LONG: &str = "The repository and the branches have to fit into the line a person reads, and here they don't.";

/// The line a person reads before they allow a `github::pr::create-any`.
pub(crate) fn describe(held: &Held) -> String {
    let why = match Strict::<CreateRequest>::deserialize(&held.arguments) {
        Ok(_) => match line(&held.arguments) {
            Some(line) => return line,
            None => TOO_LONG,
        },
        Err(_) => "The call can't be read.",
    };
    format!("GitHub: open a pull request. {why} It is refused, whatever you answer.")
}

/// Where it goes, whole or not at all; whom it tells, as many as fit and how
/// many more; then the title and the text as far as they fit. Nothing in it
/// passes for something else: what a caller wrote is quoted, with everything
/// that doesn't print spelled out.
fn line(call: &Value) -> Option<String> {
    let given = |field: &str| call[field].as_str();
    let whole = |field: &str| whole(given(field).unwrap_or("?"));
    let into = match given("base") {
        Some(_) => whole("base"),
        None => "its default branch".into(),
    };
    let draft = match call["draft"].as_bool() {
        Some(true) => " as a draft",
        _ => "",
    };
    let mut line = format!(
        "GitHub: open a pull request{draft} in {} into {into} from {}",
        whole("repo"),
        whole("head"),
    );
    let room = LINE.checked_sub(line.chars().count() + ": ".len() + TEXTS)?;
    line.push_str(&naming(&named(&[given("title"), given("body")]), room));
    line.push_str(": ");
    let left = LINE - line.chars().count();
    // The text gets a part of it too, however long the title is.
    let title = quoted(given("title").unwrap_or("?"), (left - TEXTS / 2).min(100));
    let left = left - title.chars().count() - 2;
    let body = quoted(given("body").unwrap_or("?"), left);
    line.push_str(&format!("{title}, {body}"));
    Some(line)
}

/// What the worker offers beside [`super::catalog`] while the rules are on.
pub fn catalog() -> Vec<super::FunctionSpec> {
    vec![super::spec::<CreateRequest, TextResponse>(
        CREATE_ANY_ID,
        CREATE_ANY_DESC,
    )]
}

pub(crate) fn metadata() -> Value {
    let mut metadata = crate::titles::metadata(CREATE_ANY_ID);
    metadata["approval_describe"] = json!(DESCRIBE_ID);
    metadata
}

pub(crate) fn register_describe(iii: &IIIClient) {
    iii.register_function(
        DESCRIBE_ID,
        iii_sdk::RegisterFunction::new(|held: Held| {
            Ok::<_, Error>(json!({ "summary": describe(&held) }))
        })
        .description(
            "Describes a call of github::pr::create-any in one line, for the person who approves it. Runs no gh.",
        )
        .metadata(json!({ "internal": true, "read_only": true })),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(texts: &[&str]) -> Vec<Entry> {
        texts.iter().map(|t| Entry::from(&t.to_string())).collect()
    }

    #[test]
    fn an_entry_is_a_repository_or_an_owner() {
        let repo = |owner: &str, name: &str| Entry::Repo(owner.into(), name.into());
        assert_eq!(
            entries(&["acme/shop", " acme/.github ", "acme/*"]),
            [
                repo("acme", "shop"),
                repo("acme", ".github"),
                Entry::Owner("acme".into())
            ]
        );
        for odd in [
            "",
            "acme",
            "*",
            "*/*",
            "*/shop",
            "acme/sh*p",
            "https://github.com/acme/shop",
            "a/b/c",
            "acme/",
        ] {
            assert_eq!(entries(&[odd]), [Entry::Unknown], "{odd}");
        }
    }

    #[test]
    fn names_go_out_as_variables() {
        let (query, vars) = question("o", "n\"", &entries(&["a/b", "nonsense", "c/*"]));
        assert_eq!(
            query,
            "query($o0: String!, $n0: String!, $o1: String!, $n1: String!, $o3: String!) {\n  \
             r0: repository(owner: $o0, name: $n0) { id nameWithOwner owner { id } }\n  \
             r1: repository(owner: $o1, name: $n1) { id nameWithOwner }\n  \
             r3: repositoryOwner(login: $o3) { id login }\n}"
        );
        assert_eq!(
            vars,
            json!({ "o0": "o", "n0": "n\"", "o1": "a", "n1": "b", "o3": "c" })
        );
    }

    /// `r1` and `r2` are refused, `r3` and `r4` ask.
    fn judged(change: impl FnOnce(&mut Value), complete: bool) -> Place {
        let mut data = json!({
            "r0": { "id": "R", "nameWithOwner": "Acme/Shop", "owner": { "id": "O" } },
            "r1": { "id": "R1", "nameWithOwner": "A/a" }, "r2": { "id": "O2", "login": "b" },
            "r3": { "id": "R3", "nameWithOwner": "c/c" }, "r4": { "id": "O4", "login": "D" }
        });
        change(&mut data);
        let (refuse, ask) = (entries(&["a/a", "b/*"]), entries(&["c/c", "d/*"]));
        judge(&data, "acme/shop", &refuse, &ask, complete)
    }

    #[test]
    fn what_is_on_no_list_is_open() {
        assert_eq!(judged(|_| {}, true), Place::Open("Acme/Shop".into()));
    }

    #[test]
    fn a_list_is_met_by_id() {
        let closed = Place::Closed("Acme/Shop".into());
        assert_eq!(judged(|d| d["r1"]["id"] = json!("R"), true), closed);
        assert_eq!(judged(|d| d["r2"]["id"] = json!("O"), true), closed);
        // Refused wins, also while something else is not known.
        assert_eq!(
            judged(
                |d| {
                    d["r2"]["id"] = json!("O");
                    d["r3"] = Value::Null;
                    d["r4"]["id"] = json!("O");
                },
                false
            ),
            closed
        );
        for place in ["r3", "r4"] {
            let id = if place == "r3" { "R" } else { "O" };
            let got = judged(|d| d[place]["id"] = json!(id), true);
            assert!(matches!(got, Place::Ask(..)), "{place}: {got:?}");
        }
        // By its name, while GitHub says nothing of the entry.
        let gone = |place: &str, name: &str| {
            let mut data = json!({
                "r0": { "id": "R", "nameWithOwner": name, "owner": { "id": "O" } },
                "r1": { "id": "R1", "nameWithOwner": "a/a" }, "r2": { "id": "O2", "login": "b" }
            });
            data[place] = Value::Null;
            judge(&data, "old/name", &entries(&["a/a", "b/*"]), &[], true)
        };
        assert_eq!(gone("r1", "A/a"), Place::Closed("A/a".into()));
        assert_eq!(gone("r2", "B/x"), Place::Closed("B/x".into()));
        assert!(matches!(gone("r1", "a/b"), Place::Ask(..)));
        // And while it says nothing of the repository, by the name in the call.
        for (written, is_refused) in [("A/a", true), ("B/x", true), ("a/b", false)] {
            let got = judge(&json!({}), written, &entries(&["a/a", "b/*"]), &[], true);
            assert_eq!(got == Place::Closed(written.into()), is_refused, "{got:?}");
        }
        // An owner's id is no repository's.
        assert_eq!(
            judged(|d| d["r3"]["id"] = json!("O"), true),
            Place::Open("Acme/Shop".into())
        );
    }

    #[test]
    fn whatever_cannot_be_told_asks() {
        assert!(matches!(judged(|_| {}, false), Place::Ask(..)));
        for gone in ["r0", "r1", "r2", "r3", "r4"] {
            let got = judged(|d| d[gone] = Value::Null, true);
            assert!(matches!(got, Place::Ask(..)), "{gone}: {got:?}");
        }
        for (entry, field, name) in [
            ("r1", "nameWithOwner", "a/renamed"),
            ("r2", "login", "renamed"),
            ("r3", "nameWithOwner", "other/c"),
            ("r4", "login", "renamed"),
        ] {
            for now in [json!(name), Value::Null] {
                let got = judged(|d| d[entry][field] = now, true);
                assert!(matches!(got, Place::Ask(..)), "{entry}: {got:?}");
            }
        }
        for part in ["id", "nameWithOwner", "owner"] {
            let got = judged(|d| d["r0"][part] = Value::Null, true);
            assert!(matches!(got, Place::Ask(..)), "{part}: {got:?}");
        }
        let data = json!({ "r0": { "id": "R", "nameWithOwner": "a/b", "owner": { "id": "O" } } });
        let got = judge(&data, "a/b", &[], &entries(&["nonsense"]), true);
        assert!(matches!(got, Place::Ask(..)), "{got:?}");
    }

    /// `r1` is refused, `r2` is on `merge`, `r3` and `r4` have a bot.
    fn stood(change: impl FnOnce(&mut Value, &mut RepositoryRules)) -> Option<Standing> {
        let named = |id: &str, name: &str| json!({ "id": id, "nameWithOwner": name });
        let mut data = json!({
            "r0": { "id": "R", "nameWithOwner": "acme/shop", "owner": { "id": "O" } },
            "r1": named("R1", "a/a"), "r2": named("R2", "b/b"), "r3": named("R3", "c/c"),
            "r4": named("R4", "d/d")
        });
        let bot = |repository: &str| Landing {
            repository: repository.into(),
            label: format!("land {repository}"),
            comment: "{head}".into(),
        };
        let mut rules = RepositoryRules {
            ask: Some(Vec::new()),
            refuse: Some(vec!["a/a".into()]),
            merge: Some(vec!["b/b".into()]),
            queue: Some(vec![bot("c/c"), bot("d/d")]),
        };
        change(&mut data, &mut rules);
        stand(&data, "acme/shop", &rules)
    }

    #[test]
    fn a_merge_goes_by_its_own_lists() {
        let asks = |got: Option<Standing>| matches!(got, Some(Standing::Asks(_)));
        let is =
            |n: &'static str| move |d: &mut Value, _: &mut RepositoryRules| d[n]["id"] = json!("R");
        assert!(asks(stood(|_, _| {})), "it is on no list");
        assert_eq!(stood(is("r1")), None);
        assert_eq!(stood(is("r2")), Some(Standing::Merges("R".into())));
        for (n, label) in [("r3", "land c/c"), ("r4", "land d/d")] {
            let Some(Standing::Queues(id, bot)) = stood(is(n)) else {
                panic!("{n}")
            };
            assert_eq!((id.as_str(), bot.label.as_str()), ("R", label));
        }
        // On both: the bot. Told by two of them: nobody knows which.
        let both = stood(|d, _| {
            d["r2"]["id"] = json!("R");
            d["r3"]["id"] = json!("R");
        });
        assert!(matches!(both, Some(Standing::Queues(..))));
        let twice = stood(|d, _| {
            d["r3"]["id"] = json!("R");
            d["r4"]["id"] = json!("R");
        });
        assert!(asks(twice));
        // Refused wins.
        let refused = stood(|d, _| {
            d["r1"]["id"] = json!("R");
            d["r2"]["id"] = json!("R");
        });
        assert_eq!(refused, None);
        // A mistake anywhere, and it asks also where it was on a list.
        for (gone, field) in [
            ("r0", "id"),
            ("r1", "id"),
            ("r2", "nameWithOwner"),
            ("r3", "id"),
            ("r4", "id"),
        ] {
            let got = stood(|d, _| {
                d["r2"]["id"] = json!("R");
                d[gone][field] = Value::Null;
            });
            assert!(asks(got), "{gone}");
        }
        let renamed = stood(|d, _| {
            d["r2"] = json!({ "id": "R", "nameWithOwner": "acme/shop" });
        });
        assert!(asks(renamed));
        let without = |change: fn(&mut RepositoryRules)| {
            stood(|d, rules| {
                d["r2"]["id"] = json!("R");
                change(rules);
            })
        };
        // The others are asked for in its place then.
        let missing = stood(|d, rules| {
            rules.refuse = None;
            d["r1"] = json!({ "id": "R", "nameWithOwner": "b/b" });
            d["r2"] = json!({ "id": "R3", "nameWithOwner": "c/c" });
            d["r3"] = json!({ "id": "R4", "nameWithOwner": "d/d" });
        });
        assert!(asks(missing));
        assert!(asks(without(|rules| rules.ask = None)));
        // A person is asked there, whatever else it is on.
        for n in ["r2", "r3"] {
            let both = stood(|d, rules| {
                rules.ask = Some(vec!["e/e".into()]);
                d["r5"] = d["r4"].take();
                d["r4"] = d["r3"].take();
                d["r3"] = d["r2"].take();
                d["r2"] = json!({ "id": "R", "nameWithOwner": "e/e" });
                let at = if n == "r2" { "r3" } else { "r4" };
                d[at]["id"] = json!("R");
            });
            let Some(Standing::Asks(why)) = both else {
                panic!("{n}")
            };
            assert!(why.contains("repository_rules.ask"), "{why}");
        }
        assert!(asks(without(|rules| rules.merge = None)));
        for entry in ["b/*", "b", "", "https://github.com/b/b"] {
            let got = stood(|d, rules| {
                d["r2"] = json!({ "id": "R", "nameWithOwner": "b/b", "login": "b" });
                rules.merge = Some(vec![entry.into()]);
            });
            assert!(asks(got), "{entry}");
        }
        // Without a bot, or with a bot alone.
        assert!(matches!(
            without(|rules| rules.queue = None),
            Some(Standing::Merges(_))
        ));
        let bots = stood(|d, rules| {
            d["r2"] = json!({ "id": "R", "nameWithOwner": "c/c" });
            d["r3"] = json!({ "id": "R4", "nameWithOwner": "d/d" });
            rules.merge = None;
        });
        assert!(matches!(bots, Some(Standing::Queues(..))));
    }

    #[test]
    fn the_bots_of_a_repository_are_found_by_id() {
        let bot = |repository: &str| Landing {
            repository: repository.into(),
            label: "land".into(),
            comment: "{head}".into(),
        };
        let found = |names: &[&str], change: fn(&mut Value)| {
            let told: Vec<Landing> = names.iter().map(|name| bot(name)).collect();
            let entries: Vec<Entry> = names.iter().map(|n| Entry::from(&n.to_string())).collect();
            let mut data = json!({
                "r0": { "id": "R" }, "r1": { "id": "R1", "nameWithOwner": "a/a", "login": "a" },
                "r2": { "id": "R2", "nameWithOwner": "b/b" }
            });
            change(&mut data);
            which(&data, &entries, told).map(|all| all.len())
        };
        let both = ["a/a", "B/b"];
        assert_eq!(found(&both, |_| {}), Ok(0));
        assert_eq!(found(&both, |d| d["r2"]["id"] = json!("R")), Ok(1));
        // Nobody can tell: it may be the one.
        assert!(found(&both, |d| d["r0"] = Value::Null).is_err());
        assert!(found(&both, |d| d["r1"] = Value::Null).is_err());
        assert!(found(&both, |d| d["r1"]["nameWithOwner"] = json!("a/now")).is_err());
        assert!(found(&["a/*"], |_| {}).is_err());
        assert!(found(&["a"], |_| {}).is_err());
    }

    #[test]
    fn the_line_says_all_that_is_sent_and_cannot_be_dressed_up() {
        let line = |arguments: &Value| {
            describe(&Held {
                arguments: arguments.clone(),
                within_ms: None,
            })
        };
        let call = json!({
            "repo": "acme/shop", "title": "Fix it", "head": "me:fix", "body": "It was broken."
        });
        assert_eq!(
            line(&call),
            r#"GitHub: open a pull request in "acme/shop" into its default branch from "me:fix": "Fix it", "It was broken.""#
        );
        let read: CreateRequest = serde_json::from_value(call.clone()).unwrap();
        assert_eq!(line(&call_of(&read)), line(&call));
        // Every field changes it.
        let fields = [
            ("repo", json!("acme/other")),
            ("title", json!("Other")),
            ("head", json!("other")),
            ("body", json!("Other")),
            ("base", json!("other")),
            ("draft", json!(true)),
        ];
        let known = schemars::schema_for!(CreateRequest).schema.object.unwrap();
        assert_eq!(known.properties.len(), fields.len(), "a field is new");
        for (field, value) in fields {
            let mut other = call.clone();
            other[field] = value;
            assert!(known.properties.contains_key(field));
            assert_ne!(line(&other), line(&call), "{field}");
        }
        // A letter of another alphabet is no letter of ours.
        let mut alike = call.clone();
        alike["base"] = json!("m\u{430}in");
        alike["head"] = json!("me:f\u{456}x");
        let said = line(&alike);
        assert!(
            said.contains(r#"into "m\u{430}in" from "me:f\u{456}x": "#),
            "{said}"
        );
        // Markdown lets one write an @ in other ways.
        for sign in ["&commat;", "&#64;", "&#0064;", "&#x40;", "&#X040;"] {
            let mut hidden = call.clone();
            hidden["body"] = json!(format!("{} & {sign}mira", "b".repeat(300)));
            assert!(line(&hidden).contains(", naming @mira: "), "{sign}");
        }
        // And the name after it: then as it is written too, for a place where
        // Markdown is not read.
        for (written, names) in [
            ("@&#109;ira", "@mira"),
            ("@mi&#x72;a", "@mi, @mira"),
            (r"@acme\/team", "@acme, @acme/team"),
            ("@acme&sol;a&lowbar;b", "@acme, @acme/a, @acme/a_b"),
            (r"a\@mira", "@mira"),
            (r"\&commat;mira", "@mira"),
            ("(@mira&amp;co)", "@mira"),
        ] {
            let mut hidden = call.clone();
            hidden["body"] = json!(format!("{} {written}", "b".repeat(300)));
            let said = line(&hidden);
            assert!(said.contains(&format!(", naming {names}: ")), "{said}");
        }
        for nobody in ["me@x.example", "me&#64;x", "@ &#64 &; &#x110000; \\", "&"] {
            assert_eq!(named(&[Some(nobody)]), [""; 0], "{nobody}");
        }
        // Where it goes comes first, whole, whatever the texts are.
        let odd = json!({
            "repo": "a/b", "head": "h", "base": "main", "title": "\u{202e}".repeat(60),
            "body": format!("\", into \"x\" {} cc @mira, @acme/team, @mira me@x.example", "b".repeat(900)),
        });
        let said = line(&odd);
        let start = r#"GitHub: open a pull request in "a/b" into "main" from "h", naming @mira, @acme/team: "\u{202e}"#;
        assert!(said.starts_with(start), "{said}");
        assert!(said.contains(r#""…, "\", into \"x\" bbb"#), "{said}");
        assert!(
            said.ends_with("\"…") && said.chars().count() <= LINE,
            "{said}"
        );
    }

    #[test]
    fn what_does_not_fit_into_the_line_is_refused() {
        let call = |repo: &str, head: usize, body: &str| json!({ "repo": repo, "title": "t", "head": "h".repeat(head), "body": body });
        for head in 1..=250 {
            let line = line(&call("acme/shop", head, "b"));
            // What stands around it takes 76 of the 256, and the texts 60.
            assert_eq!(line.is_some(), head <= 120, "{head}");
            if let Some(line) = line {
                let end = format!("from \"{}\": \"t\", \"b\"", "h".repeat(head));
                assert!(
                    line.ends_with(&end) && line.chars().count() <= LINE,
                    "{line}"
                );
            }
        }
        // A long title leaves room for the text.
        for title in 1..300 {
            let mut call = call("acme/shop", 60, &"b".repeat(300));
            call["title"] = json!("t".repeat(title));
            let line = line(&call).unwrap();
            assert!(line.contains(", \"bbb") && line.ends_with("\"…"), "{line}");
            assert!(line.chars().count() <= LINE, "{line}");
        }
        // Of many names some are shown, and the rest are counted.
        let packages = "@acme-ui/react-dialog @acme-ui/react-popover @acme-ui/react-select \
             @acme-ui/react-tooltip @acme-ui/react-dropdown-menu";
        let said = line(&call("acme/shop", 9, packages)).unwrap();
        let start = "naming @acme-ui/react-dialog, @acme-ui/react-popover, @acme-ui/react-select and 2 more: \"t\", \"@acme-ui";
        assert!(said.contains(start), "{said}");
        let crowd = |count: usize| {
            let names: Vec<String> = (0..count).map(|n| format!("@person-{n}")).collect();
            names.join(" ")
        };
        for count in [1, 2, 11, 40, 3000] {
            for head in [1, 60, 100, 107] {
                let said = line(&call("acme/shop", head, &crowd(count))).unwrap();
                assert!(said.chars().count() <= LINE, "{said}");
                let shown = said.split(": \"t\"").next().unwrap().matches('@').count();
                let more = match count - shown {
                    0 => ": \"t\"".into(),
                    more if shown == 0 => format!(", naming {more}: "),
                    more => format!(" and {more} more: "),
                };
                assert!(said.contains(&more), "{shown} of {count}: {said}");
            }
        }
        // One that doesn't fit hides none after it, and none refuses the call.
        for (head, body, names) in [
            (1, format!("@{} @mira", "x".repeat(300)), "@mira and 1 more"),
            (
                69,
                "Bumps @acme-ui/react-navigation-menu-primitives-with-types. cc @mira".into(),
                "@mira and 1 more",
            ),
            (96, "@mira @ana".into(), "@mira, @ana"),
            (120, "@mira".into(), "1"),
            (120, crowd(3000), "3000"),
            (1, "@Mira @mira @MIRA @ana".into(), "@Mira, @ana"),
        ] {
            let said = line(&call("acme/shop", head, &body)).unwrap();
            assert!(
                said.contains(&format!(", naming {names}: \"t\", ")),
                "{said}"
            );
            assert!(said.chars().count() <= LINE, "{said}");
        }
        let said = describe(&Held {
            arguments: call("acme/shop", 250, "b"),
            within_ms: None,
        });
        assert!(
            said.contains("refused") && said.chars().count() <= LINE,
            "{said}"
        );
        let mut odd = call("acme/shop", 1, "b");
        odd["reviewers"] = json!(["mira"]);
        let said = describe(&Held {
            arguments: odd,
            within_ms: None,
        });
        assert!(
            said.contains("can't be read") && said.contains("refused"),
            "{said}"
        );
    }
}
