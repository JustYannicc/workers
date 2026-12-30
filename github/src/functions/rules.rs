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
//! | an entry of `refuse` may be it | refuses, `rules_unreadable` | the same |
//!
//! The other writes go by the same two lists: see [`Lists`]. `ask_merge` is for a merge
//! alone: see [`stand`].
//!
//! GitHub says which repository a name means, and its ids are compared:
//! capitals and a name from before a move change nothing. A list that is
//! missing or can't be read, or an entry that has another name by now or, on
//! `ask`, is not known, means `ask` for every repository. While the lists can't
//! be read, `github::pr::create-any` opens nothing either, nor while an entry of
//! `refuse` can't be read or GitHub shows none of that name: it may be the one of
//! the call. They are read anew for every call, so that no list from before a
//! change goes on. A flag and not a setting, for the same reason.
//!
//! Neither function lets the project's maintainers push to the head branch, as
//! gh does by default: that is a right of its own, and nobody was asked.

use std::time::Duration;

use iii_sdk::IIIClient;
use iii_sdk::errors::Error;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::line::{Held, LINE, TEXTS, named, naming, quoted, whole};
use super::pr::{CREATE_DESC, CreateRequest, create_args};
use super::strict::Strict;
use super::{OK, TextResponse, expect_ok};
use crate::config::{Config, Landing, NO_LIST, RepositoryRules};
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
    Unknown(String),
}

impl Entry {
    fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown(_))
    }
}

impl From<&String> for Entry {
    fn from(text: &String) -> Self {
        match text.trim().split('/').collect::<Vec<_>>()[..] {
            [owner, "*"] if repo::is_name(owner) => Self::Owner(owner.into()),
            [owner, name] if repo::is_name(owner) && repo::is_name(name) => {
                Self::Repo(owner.into(), name.into())
            }
            _ => Self::Unknown(text.clone()),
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
        Entry::Unknown(_) => return false,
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
    /// Nor here, while an entry of `refuse` says nothing: it may mean this one.
    Unsure(String),
}

/// What a question takes, what it asks and the values: for each entry, as `r1`…
fn about(entries: &[Entry]) -> (Vec<String>, Vec<String>, Map<String, Value>) {
    let (mut takes, mut asks, mut vars) = (Vec::new(), Vec::new(), Map::new());
    for (n, entry) in (1..).zip(entries) {
        let (owner, name) = match entry {
            Entry::Repo(owner, name) => (owner, Some(name)),
            Entry::Owner(owner) => (owner, None),
            Entry::Unknown(_) => continue,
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
    (takes, asks, vars)
}

/// One question for the repository of the call (`r0`) and for each entry.
fn question(owner: &str, name: &str, entries: &[Entry]) -> (String, Value) {
    let (mut takes, mut asks, mut vars) = about(entries);
    takes.insert(0, "$o0: String!, $n0: String!".into());
    asks.insert(
        0,
        "r0: repository(owner: $o0, name: $n0) { id nameWithOwner owner { id } }".into(),
    );
    vars.extend([("o0".into(), json!(owner)), ("n0".into(), json!(name))]);
    let query = format!(
        "query({}) {{\n  {}\n}}",
        takes.join(", "),
        asks.join("\n  ")
    );
    (query, Value::Object(vars))
}

/// Whether an entry has this name, without a look at GitHub.
fn is_named(full: &str, entry: &Entry) -> bool {
    match entry {
        Entry::Repo(owner, name) => full.eq_ignore_ascii_case(&format!("{owner}/{name}")),
        Entry::Owner(owner) => {
            let now = full.split('/').next().unwrap_or_default();
            now.eq_ignore_ascii_case(owner)
        }
        Entry::Unknown(_) => false,
    }
}

/// `refuse` first, then whatever can't be told, then `ask`. `written` is the
/// name in the call.
fn judge(data: &Value, written: &str, refuse: &[Entry], ask: &[Entry], complete: bool) -> Place {
    let there = &data["r0"];
    // What is refused is so by its name too, while GitHub says nothing of it.
    if refuse.iter().any(|entry| is_named(written, entry)) {
        return Place::Closed(written.into());
    }
    let id_of = |n: usize| data[format!("r{n}")]["id"].as_str();
    let is_it = |n: usize, entry: &Entry, id: &str, owner: &str| match entry {
        Entry::Repo(..) => id_of(n) == Some(id),
        Entry::Owner(_) => id_of(n) == Some(owner),
        Entry::Unknown(_) => false,
    };
    let of_call = (
        there["id"].as_str(),
        there["owner"]["id"].as_str(),
        there["nameWithOwner"].as_str(),
    );
    if let (Some(id), Some(owner), Some(full)) = of_call {
        let mut refused = (1..).zip(refuse);
        if refused.any(|(n, entry)| is_it(n, entry, id, owner) || is_named(full, entry)) {
            return Place::Closed(full.into());
        }
    }
    // It may be the one of the call: before anything that a yes would open. What
    // can't be read comes first, since that holds for every host.
    let mut lost = (1..).zip(refuse).filter(|(n, _)| id_of(*n).is_none());
    let first = lost.clone().find(|(_, entry)| entry.is_unknown());
    if let Some((_, entry)) = first.or_else(|| lost.next()) {
        return Place::Unsure(wrong(entry, &Value::Null, "refuse"));
    }
    let (Some(id), Some(owner), Some(full)) = of_call else {
        let why = "GitHub does not say which repository that is";
        return Place::Ask(why.into(), None);
    };
    let ask_for = |why: &str| Place::Ask(why.into(), Some(full.into()));
    if !complete {
        return ask_for("a list of repository_rules is missing or can't be read");
    }
    for (first, list, entries) in [(1, "refuse", refuse), (1 + refuse.len(), "ask", ask)] {
        let mut all = (first..).zip(entries);
        if let Some((n, entry)) = all.find(|(n, entry)| !is_known(data, *n, entry)) {
            return ask_for(&wrong(entry, &data[format!("r{n}")], list));
        }
    }
    let mut asked = (1 + refuse.len()..).zip(ask);
    if asked.any(|(n, entry)| is_it(n, entry, id, owner)) {
        return ask_for("it is on repository_rules.ask");
    }
    Place::Open(full.into())
}

fn entries(list: &Option<Vec<String>>) -> Vec<Entry> {
    list.iter().flatten().map(Entry::from).collect()
}

/// What is wrong with an entry, for whoever corrects the list. `now`: what GitHub
/// says of it.
fn wrong(entry: &Entry, now: &Value, list: &str) -> String {
    let (name, now) = match entry {
        Entry::Repo(owner, name) => (format!("{owner}/{name}"), now["nameWithOwner"].as_str()),
        Entry::Owner(owner) => (format!("{owner}/*"), now["login"].as_str()),
        Entry::Unknown(text) => {
            if let Some(given) = text.strip_prefix(NO_LIST) {
                return format!(
                    "repository_rules.{list} is no list, but {}",
                    quoted(given, 80)
                );
            }
            return format!(
                "{} in repository_rules.{list} is neither owner/name nor owner/*",
                quoted(text, 80)
            );
        }
    };
    match now {
        Some(now) => format!("{name} in repository_rules.{list} is {now} at GitHub now"),
        None => format!("GitHub shows this worker no {name}, which is in repository_rules.{list}"),
    }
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
    let place = judge(&found.data, &written, &refuse, &ask, complete);
    Ok(match host {
        Some(_) => elsewhere(place, &refuse, &found.data),
        None => place,
    })
}

/// The lists name repositories on the host gh itself uses. Another one need not
/// know the entries, but the worker has to be able to read them.
fn elsewhere(place: Place, refuse: &[Entry], data: &Value) -> Place {
    let asks = |full| Place::Ask("it is on a host of its own".into(), full);
    match place {
        Place::Open(full) => asks(Some(full)),
        Place::Unsure(_) if !refuse.iter().any(Entry::is_unknown) => {
            asks(data["r0"]["nameWithOwner"].as_str().map(Into::into))
        }
        place => place,
    }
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

/// Where neither of two functions does anything, whatever a person said.
fn stopped(place: Place, written: &str, nothing: &str) -> Error {
    match place {
        Place::Unsure(why) => {
            tracing::warn!(%why, "an entry of repository_rules is not known: nothing is done");
            failure(
                "rules_unreadable",
                format!(
                    "{nothing} {why}, so nobody can tell whether {written} is meant. Whoever runs this worker has to correct the entry, or give the worker access to it. Until then give the change to your person."
                ),
            )
        }
        Place::Closed(full) | Place::Open(full) | Place::Ask(full, _) => failure(
            "takes_none",
            format!(
                "{nothing} {full} is on the list of projects where this worker opens, edits and merges nothing, such as those that take no work by AI. Give the change to your person instead."
            ),
        ),
    }
}

/// The ids of what the two lists have. What moves a branch gives a new commit to each
/// open pull request that comes from it, also in the original of a fork, and there
/// the lists may say that a person decides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marks(Vec<(String, &'static str)>);

fn marks(data: &Value, refuse: &[Entry], ask: &[Entry]) -> Marks {
    let lists = std::iter::repeat_n("refuse", refuse.len());
    let lists = lists.chain(std::iter::repeat_n("ask", ask.len()));
    let id = |n: usize| data[format!("r{n}")]["id"].as_str().map(str::to_string);
    Marks(
        (1..)
            .zip(lists)
            .filter_map(|(n, list)| Some((id(n)?, list)))
            .collect(),
    )
}

impl Marks {
    /// Why a person is asked: `pulls` are all open pull requests from that branch,
    /// each with its repository and the owner of that.
    pub(crate) fn reached(&self, pulls: &Value) -> Option<String> {
        let nodes = pulls["nodes"].as_array();
        let Some(nodes) = nodes.filter(|nodes| pulls["totalCount"] == nodes.len()) else {
            return Some(
                "GitHub does not say which open pull requests come from that branch".into(),
            );
        };
        nodes.iter().find_map(|pull| {
            let there = &pull["repository"];
            let ids = (there["id"].as_str(), there["owner"]["id"].as_str());
            let ((Some(id), Some(owner)), Some(name)) = (ids, there["nameWithOwner"].as_str())
            else {
                return Some("GitHub does not say where a pull request from that branch goes".into());
            };
            let (_, list) = self.0.iter().find(|(mark, _)| mark == id || mark == owner)?;
            Some(format!(
                "an open pull request from that branch goes into {name}, which is on repository_rules.{list}"
            ))
        })
    }
}

/// Why nothing is done there whatever a person says, as far as the name in the call
/// shows it: for a line, which has no time to ask GitHub.
pub(crate) async fn refused_by_name(iii: &IIIClient, to: &repo::Repo) -> Option<&'static str> {
    let rules = fetch_config(iii).await.ok()?.repository_rules;
    let refuse = entries(&rules.refuse);
    let (_, owner, name) = to.parts();
    let written = format!("{owner}/{name}");
    if refuse.iter().any(|entry| is_named(&written, entry)) {
        return Some(
            "It is on repository_rules.refuse, where nothing is opened, edited or merged.",
        );
    }
    let is_open = refuse.iter().any(Entry::is_unknown);
    is_open.then_some("An entry of repository_rules.refuse can't be read, and it may be the one.")
}

/// An error where `refuse` has the repository, for what opens something there and has
/// no second function to ask about.
pub(crate) async fn refuse(iii: &IIIClient, cfg: &Config, to: &repo::Repo) -> Result<(), Error> {
    let Some(lists) = Lists::of(iii, to, true, true, NOTHING).await? else {
        return Ok(());
    };
    let (host, owner, name) = to.parts();
    let (query, vars) = question(owner, name, &lists.refuse);
    let found = graphql(cfg, host, &query, vars).await?;
    lists.judge(&found.data, to, NOTHING).map(|_| ())
}

/// The lists as they count for one of the other writes. They are asked about in
/// the one question that it has for GitHub anyway.
pub(crate) struct Lists {
    refuse: Vec<Entry>,
    ask: Vec<Entry>,
    complete: bool,
    /// Nothing is written on `refuse`, whatever a person said. For any other write
    /// it counts like `ask`.
    refuses: bool,
}

impl Lists {
    /// None when no list has a say: a person was asked (`asked`), and `refuse` does
    /// not hold for it.
    pub(crate) async fn of(
        iii: &IIIClient,
        to: &repo::Repo,
        refuses: bool,
        asked: bool,
        nothing: &str,
    ) -> Result<Option<Self>, Error> {
        if asked && !refuses {
            return Ok(None);
        }
        Ok(Some(Self::new(
            lists(iii, to.as_str(), asked, nothing).await?,
            refuses,
            asked,
        )))
    }

    pub(crate) fn new(rules: RepositoryRules, refuses: bool, asked: bool) -> Self {
        let RepositoryRules { ask, refuse, .. } = rules;
        // What `ask` is for has happened.
        let ask = if asked { Some(Vec::new()) } else { ask };
        Self {
            complete: ask.is_some() && refuse.is_some(),
            refuse: entries(&refuse),
            ask: entries(&ask),
            refuses,
        }
    }

    /// For [`Self::judge`]: what a question that has the repository as `r0`, with
    /// its owner, takes and asks beside that, and the values.
    pub(crate) fn question(&self) -> (Vec<String>, Vec<String>, Map<String, Value>) {
        let all: Vec<Entry> = self.refuse.iter().chain(&self.ask).cloned().collect();
        about(&all)
    }

    pub(crate) fn marks(&self, data: &Value) -> Marks {
        marks(data, &self.refuse, &self.ask)
    }

    /// Why a person is asked: none where nothing is in the way. An error where
    /// nothing is written at all.
    pub(crate) fn judge(
        &self,
        data: &Value,
        to: &repo::Repo,
        nothing: &str,
    ) -> Result<Option<String>, Error> {
        let (host, owner, name) = to.parts();
        let written = format!("{owner}/{name}");
        let mut place = judge(data, &written, &self.refuse, &self.ask, self.complete);
        if host.is_some() {
            place = elsewhere(place, &self.refuse, data);
        }
        match place {
            Place::Open(_) => Ok(None),
            Place::Ask(why, _) => Ok(Some(why)),
            place if self.refuses => Err(stopped(place, to.as_str(), nothing)),
            Place::Closed(_) => Ok(Some("it is on repository_rules.refuse".into())),
            Place::Unsure(why) => Ok(Some(why)),
        }
    }
}

/// What a merge may do in a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Standing {
    /// No list has anything about it: its id.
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
        bots.map(|bot| Entry::from(&bot.repository)).collect(),
        entries(&rules.ask_merge),
    ]
}

/// Why `ask_merge` has a person asked: none where it has no say. A mistake in it asks
/// everywhere. `first`: the place of its first entry in the question.
fn asks_to_merge(data: &Value, first: usize, listed: &[Entry]) -> Option<String> {
    let mut all = (first..).zip(listed);
    let lost = all.clone().find(|(n, entry)| !is_known(data, *n, entry));
    if let Some((n, entry)) = lost {
        return Some(wrong(entry, &data[format!("r{n}")], "ask_merge"));
    }
    let there = &data["r0"];
    let is_it = |(n, entry): (usize, &Entry)| {
        let here = match entry {
            Entry::Owner(_) => &there["owner"]["id"],
            _ => &there["id"],
        };
        data[format!("r{n}")]["id"] == *here
    };
    all.any(is_it)
        .then(|| "it is on repository_rules.ask_merge".into())
}

/// What is wrong with an entry of `queue`, which takes one repository each: an
/// owner's whole is nobody's look at all of them.
fn wrong_bot(data: &Value, n: usize, entry: &Entry) -> Option<String> {
    match entry {
        Entry::Owner(owner) => Some(format!(
            "{owner}/* in repository_rules.queue is no owner/name"
        )),
        _ if is_known(data, n, entry) => None,
        _ => Some(wrong(entry, &data[format!("r{n}")], "queue")),
    }
}

/// An error when nothing is merged there at all. `is_elsewhere`: on a host that
/// is not the one of the lists.
fn stand(
    data: &Value,
    written: &str,
    rules: &RepositoryRules,
    is_elsewhere: bool,
) -> Result<Standing, Place> {
    let [refuse, ask, queue, ask_merge] = of_merging(rules);
    let complete = rules.refuse.is_some() && rules.ask.is_some();
    let mut place = judge(data, written, &refuse, &ask, complete);
    if is_elsewhere {
        place = elsewhere(place, &refuse, data);
    }
    match place {
        Place::Closed(_) | Place::Unsure(_) => return Err(place),
        Place::Ask(why, _) => return Ok(Standing::Asks(why)),
        Place::Open(_) => {}
    }
    let id = |n: usize| data[format!("r{n}")]["id"].as_str();
    let first = 1 + refuse.len() + ask.len();
    if let Some(why) = asks_to_merge(data, first + queue.len(), &ask_merge) {
        return Ok(Standing::Asks(why));
    }
    let bots = (first..).zip(&queue);
    if let Some(why) = bots
        .clone()
        .find_map(|(n, entry)| wrong_bot(data, n, entry))
    {
        return Ok(Standing::Asks(why));
    }
    let is_it = |n: usize| id(n).is_some() && id(n) == id(0);
    let told = bots.map(|(n, _)| n).zip(rules.queue.iter().flatten());
    let told: Vec<&Landing> = told
        .filter(|(n, _)| is_it(*n))
        .map(|(_, bot)| bot)
        .collect();
    let here = id(0).unwrap_or_default().to_string();
    Ok(match told[..] {
        [] => Standing::Merges(here),
        [bot] => Standing::Queues(here, bot.clone()),
        _ => Standing::Asks("it is on repository_rules.queue more than once".into()),
    })
}

/// What the lists say of a merge there. `asked`: a person was.
pub(crate) async fn standing(
    iii: &IIIClient,
    cfg: &Config,
    to: &repo::Repo,
    asked: bool,
    nothing: &str,
) -> Result<(Standing, Marks), Error> {
    let rules = lists(iii, to.as_str(), asked, nothing).await?;
    let (host, owner, name) = to.parts();
    let (query, vars) = question(owner, name, &of_merging(&rules).concat());
    let found = graphql(cfg, host, &query, vars).await?;
    let written = format!("{owner}/{name}");
    let stands = stand(&found.data, &written, &rules, host.is_some());
    let stands = stands.map_err(|place| stopped(place, &written, nothing))?;
    let marks = marks(&found.data, &entries(&rules.refuse), &entries(&rules.ask));
    Ok((stands, marks))
}

/// The bots that land there, or why nobody can tell. Without a list of them none
/// does, and GitHub is not asked.
pub(crate) async fn bots(
    iii: &IIIClient,
    cfg: &Config,
    to: &repo::Repo,
) -> Result<Result<Vec<Landing>, String>, Error> {
    let Ok(now) = fetch_config(iii).await else {
        return Ok(Err("repository_rules can't be read".into()));
    };
    // As without the whole entry: then nobody knows what was in it.
    if now.repository_rules.ask.is_none() {
        return Ok(Err("repository_rules.ask is missing".into()));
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

fn which(data: &Value, entries: &[Entry], told: Vec<Landing>) -> Result<Vec<Landing>, String> {
    let id = |n: usize| data[format!("r{n}")]["id"].as_str();
    if id(0).is_none() {
        return Err("GitHub does not say which repository that is".into());
    }
    let mut all = (1..).zip(entries);
    if let Some(why) = all.find_map(|(n, entry)| wrong_bot(data, n, entry)) {
        return Err(why);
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

/// What the configuration says that a merge deploys in a repository, by its name.
/// None when it can't be read.
pub(crate) async fn deploys(iii: &IIIClient, to: &repo::Repo) -> Option<Vec<String>> {
    let rules = fetch_config(iii).await.ok()?.repository_rules;
    let listed = rules.deploys.unwrap_or_default().into_iter();
    let there = listed.filter(|one| one.repository.trim().eq_ignore_ascii_case(to.as_str()));
    let what = there.map(|one| one.what.trim().to_string());
    Some(what.filter(|what| !what.is_empty()).collect())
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
        place @ (Place::Closed(_) | Place::Unsure(_)) => {
            return Err(stopped(place, &written, NOTHING));
        }
        Place::Unsure(why) => {
            tracing::warn!(%why, "an entry of repository_rules is not known: nothing is opened");
            return Err(failure(
                "rules_unreadable",
                format!(
                    "Nothing was opened. {why}, so nobody can tell whether {written} is meant. Whoever runs this worker has to correct the entry, or give the worker access to it. Until then give the change to your person."
                ),
            ));
        }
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
    refusal(why)
}

fn refusal(why: &str) -> String {
    format!("GitHub: open a pull request. {why} It is refused, whatever you answer.")
}

/// The same, or that a list refuses it, when that is there in time.
async fn describe_now(iii: &IIIClient, held: &Held) -> String {
    let said = describe(held);
    let Ok(Strict(call)) = Strict::<CreateRequest>::deserialize(&held.arguments) else {
        return said;
    };
    let within = Duration::from_millis(held.within_ms.unwrap_or(300).min(4_000));
    let refused = tokio::time::timeout(within, refused_by_name(iii, &call.repo)).await;
    refused.ok().flatten().map_or(said, refusal)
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
    let client = iii.clone();
    iii.register_function(
        DESCRIBE_ID,
        iii_sdk::RegisterFunction::new_async(move |held: Held| {
            let client = client.clone();
            async move { Ok::<_, Error>(json!({ "summary": describe_now(&client, &held).await })) }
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
            assert_eq!(entries(&[odd]), [Entry::Unknown(odd.into())], "{odd}");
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
        assert!(matches!(gone("r1", "a/b"), Place::Unsure(..)));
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
        for gone in ["r0", "r3", "r4"] {
            let got = judged(|d| d[gone] = Value::Null, true);
            assert!(matches!(got, Place::Ask(..)), "{gone}: {got:?}");
        }
        for gone in ["r1", "r2"] {
            let got = judged(|d| d[gone] = Value::Null, true);
            assert!(matches!(got, Place::Unsure(..)), "{gone}: {got:?}");
        }
        for (entry, field, name) in [
            ("r1", "nameWithOwner", "a/renamed"),
            ("r2", "login", "renamed"),
            ("r3", "nameWithOwner", "other/c"),
            ("r4", "login", "renamed"),
        ] {
            for now in [json!(name), Value::Null] {
                let got = judged(|d| d[entry][field] = now.clone(), true);
                let Place::Ask(why, _) = got else {
                    panic!("{entry}: {got:?}")
                };
                let list = if matches!(entry, "r1" | "r2") {
                    "refuse"
                } else {
                    "ask"
                };
                assert!(why.contains(&format!("repository_rules.{list}")), "{why}");
                assert!(!now.is_string() || why.contains(name), "{why}");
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

    /// `r1` is refused, `r2` asks, `r3` and `r4` have a bot.
    fn stood(change: impl FnOnce(&mut Value, &mut RepositoryRules)) -> Result<Standing, Place> {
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
            ask: Some(vec!["b/b".into()]),
            refuse: Some(vec!["a/a".into()]),
            queue: Some(vec![bot("c/c"), bot("d/d")]),
            ask_merge: None,
            deploys: None,
        };
        change(&mut data, &mut rules);
        stand(&data, "acme/shop", &rules, false)
    }

    #[test]
    fn a_merge_goes_by_the_lists() {
        let why = |got: Result<Standing, Place>| match got {
            Ok(Standing::Asks(why)) => why,
            got => panic!("{got:?}"),
        };
        let is =
            |n: &'static str| move |d: &mut Value, _: &mut RepositoryRules| d[n]["id"] = json!("R");
        assert_eq!(stood(|_, _| {}), Ok(Standing::Merges("R".into())));
        assert_eq!(stood(is("r1")), Err(Place::Closed("acme/shop".into())));
        assert!(why(stood(is("r2"))).contains("repository_rules.ask"));
        for (n, label) in [("r3", "land c/c"), ("r4", "land d/d")] {
            let Ok(Standing::Queues(id, bot)) = stood(is(n)) else {
                panic!("{n}")
            };
            assert_eq!((id.as_str(), bot.label.as_str()), ("R", label));
        }
        // Told by two of them: nobody knows which.
        let twice = stood(|d, _| {
            d["r3"]["id"] = json!("R");
            d["r4"]["id"] = json!("R");
        });
        assert!(why(twice).contains("more than once"));
        // Refused wins, and then the person.
        let refused = stood(|d, _| {
            for n in ["r1", "r2", "r3"] {
                d[n]["id"] = json!("R");
            }
        });
        assert_eq!(refused, Err(Place::Closed("acme/shop".into())));
        let both = stood(|d, _| {
            d["r2"]["id"] = json!("R");
            d["r3"]["id"] = json!("R");
        });
        assert!(why(both).contains("repository_rules.ask"));
        // A mistake in any of them, and which one it is.
        for (n, words) in [
            ("r2", "b/b, which is in repository_rules.ask"),
            ("r3", "c/c, which is in repository_rules.queue"),
            ("r4", "d/d, which is in repository_rules.queue"),
        ] {
            let got = why(stood(|d, _| d[n] = Value::Null));
            assert!(got.contains(words), "{got}");
        }
        let renamed = stood(|d, _| d["r3"]["nameWithOwner"] = json!("c/now"));
        assert!(why(renamed).contains("c/c in repository_rules.queue is c/now"));
        assert!(!why(stood(|d, _| d["r0"] = Value::Null)).is_empty());
        for entry in ["c/*", "c", "", "https://github.com/c/c"] {
            let got = why(stood(|_, rules| {
                rules.queue.as_mut().unwrap()[0].repository = entry.into();
            }));
            assert!(got.contains("repository_rules.queue"), "{got}");
        }
        for missing in [
            |rules: &mut RepositoryRules| rules.ask = None,
            |rules: &mut RepositoryRules| rules.refuse = None,
        ] {
            let got = why(stood(|d, rules| {
                missing(rules);
                *d = json!({ "r0": d["r0"], "r1": d["r1"], "r2": d["r3"], "r3": d["r4"] });
                if rules.refuse.is_none() {
                    d["r1"] = json!({ "id": "R2", "nameWithOwner": "b/b" });
                }
            }));
            assert!(got.contains("is missing"), "{got}");
        }
        // Without a bot at all.
        let none = stood(|_, rules| rules.queue = None);
        assert_eq!(none, Ok(Standing::Merges("R".into())));
    }

    /// `r5` is a repository of the list for merging alone, and `r6` an owner.
    #[test]
    fn a_list_for_merging_alone_asks_about_a_merge() {
        let stood = |change: &dyn Fn(&mut Value)| {
            stood(|data, rules| {
                rules.ask_merge = Some(vec!["e/e".into(), "f/*".into()]);
                data["r5"] = json!({ "id": "R5", "nameWithOwner": "E/e" });
                data["r6"] = json!({ "id": "O6", "login": "f" });
                change(data);
            })
        };
        let why = |got: Result<Standing, Place>| match got {
            Ok(Standing::Asks(why)) => why,
            got => panic!("{got:?}"),
        };
        let on_it = "it is on repository_rules.ask_merge";
        assert_eq!(stood(&|_| {}), Ok(Standing::Merges("R".into())));
        assert_eq!(why(stood(&|d| d["r5"]["id"] = json!("R"))), on_it);
        assert_eq!(why(stood(&|d| d["r6"]["id"] = json!("O"))), on_it);
        // An owner's id is no repository's.
        let other = stood(&|d| d["r5"]["id"] = json!("O"));
        assert_eq!(other, Ok(Standing::Merges("R".into())));
        // Before the bot, and after the other two.
        for (n, wants) in [("r3", on_it), ("r2", "it is on repository_rules.ask")] {
            let both = stood(&|d| {
                d[n]["id"] = json!("R");
                d["r5"]["id"] = json!("R");
            });
            assert_eq!(why(both), wants);
        }
        let refused = stood(&|d| {
            d["r1"]["id"] = json!("R");
            d["r5"]["id"] = json!("R");
        });
        assert_eq!(refused, Err(Place::Closed("acme/shop".into())));
        // A mistake in it asks everywhere, and says which.
        for (n, now, words) in [
            (
                "r5",
                Value::Null,
                "e/e, which is in repository_rules.ask_merge",
            ),
            (
                "r6",
                Value::Null,
                "f/*, which is in repository_rules.ask_merge",
            ),
            (
                "r5",
                json!({ "id": "R5", "nameWithOwner": "e/now" }),
                "e/e in repository_rules.ask_merge is e/now",
            ),
        ] {
            let got = why(stood(&|d| d[n] = now.clone()));
            assert!(got.contains(words), "{got}");
        }
    }

    /// It may be the one of the call, and a yes would merge there.
    #[test]
    fn nothing_is_merged_while_an_entry_of_refuse_says_nothing() {
        let unsure = |got: Result<Standing, Place>, word: &str| {
            assert!(
                matches!(&got, Err(Place::Unsure(why)) if why.contains(word)),
                "{got:?}"
            );
        };
        unsure(stood(|d, _| d["r1"] = Value::Null), "a/a");
        // GitHub is not asked about one that can't be read.
        let odd = |d: &mut Value, rules: &mut RepositoryRules| {
            d["r1"] = Value::Null;
            rules.refuse = Some(vec!["a".into()]);
        };
        unsure(stood(odd), "\"a\"");
        // Another host need not know an entry that can be read, and asks.
        let rules = |entry: &str| RepositoryRules {
            ask: Some(Vec::new()),
            refuse: Some(vec![entry.into()]),
            queue: None,
            ask_merge: None,
            deploys: None,
        };
        let data =
            json!({ "r0": { "id": "R", "nameWithOwner": "acme/shop", "owner": { "id": "O" } } });
        let there = stand(&data, "acme/shop", &rules("a/a"), true);
        assert!(matches!(there, Ok(Standing::Asks(_))), "{there:?}");
        unsure(stand(&data, "acme/shop", &rules("a"), true), "\"a\"");
        let error = stopped(
            Place::Unsure("x".into()),
            "acme/shop",
            "Nothing was merged.",
        );
        let said = format!("{error:?}");
        assert!(
            said.contains("rules_unreadable") && said.contains("Nothing was merged."),
            "{said}"
        );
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

    /// By id, and not by the names that GitHub gives.
    #[test]
    fn a_branch_counts_for_where_its_pull_requests_go() {
        let data =
            json!({ "r1": { "id": "R1" }, "r2": { "id": "O2" }, "r3": null, "r4": { "id": "R4" } });
        let marks = marks(&data, &entries(&["a/a", "b/*"]), &entries(&["c/c", "d/d"]));
        let pull = |id: &str, owner: &str| json!({ "repository": { "id": id, "nameWithOwner": "x/y", "owner": { "id": owner } } });
        let reached = |pulls: Vec<Value>| {
            marks.reached(&json!({ "totalCount": pulls.len(), "nodes": pulls }))
        };
        assert_eq!(reached(vec![]), None);
        assert_eq!(reached(vec![pull("R9", "O9")]), None);
        for (id, owner, list) in [
            ("R1", "O9", "refuse"),
            ("R9", "O2", "refuse"),
            ("R4", "O9", "ask"),
        ] {
            let why = reached(vec![pull("R9", "O9"), pull(id, owner)]).unwrap();
            assert!(
                why.ends_with(&format!(
                    "goes into x/y, which is on repository_rules.{list}"
                )),
                "{why}"
            );
        }
        // Not told, or cut off.
        for part in [
            "/repository",
            "/repository/id",
            "/repository/nameWithOwner",
            "/repository/owner",
            "/repository/owner/id",
        ] {
            let mut one = pull("R9", "O9");
            *one.pointer_mut(part).unwrap() = Value::Null;
            assert!(reached(vec![one]).is_some(), "{part}");
        }
        for list in [
            Value::Null,
            json!({ "totalCount": 101, "nodes": [] }),
            json!({ "nodes": [] }),
        ] {
            assert!(marks.reached(&list).is_some(), "{list}");
        }
    }

    /// It may be the one of the call, and a yes would open it there: before all
    /// that a yes opens.
    #[test]
    fn an_entry_of_refuse_that_says_nothing_comes_first() {
        let unsure = |got: Place, says: &str| {
            assert!(
                matches!(&got, Place::Unsure(why) if why.contains(says)),
                "{got:?}"
            );
        };
        unsure(judged(|d| d["r1"] = Value::Null, false), "a/a");
        unsure(judged(|d| d["r2"] = Value::Null, true), "b/*");
        let both = |d: &mut Value| {
            d["r0"] = Value::Null;
            d["r1"] = Value::Null;
            d["r3"] = Value::Null;
        };
        unsure(judged(both, true), "a/a");
        // What can't be read is said first: it holds for every host.
        let refuse = entries(&["acme/gone", "ghe.example.com/acme/shop"]);
        let data = json!({ "r0": { "id": "R", "nameWithOwner": "a/b", "owner": { "id": "O" } } });
        unsure(
            judge(&data, "a/b", &refuse, &[], true),
            "ghe.example.com/acme/shop",
        );
        // One that has another name by now is known by its id.
        let got = judged(
            |d| {
                d["r1"]["nameWithOwner"] = json!("a/renamed");
                d["r1"]["id"] = json!("R");
            },
            true,
        );
        assert_eq!(got, Place::Closed("Acme/Shop".into()));
    }

    #[test]
    fn an_entry_that_is_not_known_is_named() {
        let says =
            |entry: &str, now: Value| wrong(&Entry::from(&entry.to_string()), &now, "refuse");
        for (entry, now, words) in [
            (
                "acme",
                Value::Null,
                "\"acme\" in repository_rules.refuse is neither owner/name nor owner/*",
            ),
            (
                "acme/old",
                json!({ "nameWithOwner": "acme/new" }),
                "acme/old in repository_rules.refuse is acme/new at GitHub now",
            ),
            (
                "acme/gone",
                Value::Null,
                "GitHub shows this worker no acme/gone, which is in repository_rules.refuse",
            ),
            (
                "acne/*",
                Value::Null,
                "GitHub shows this worker no acne/*, which is in repository_rules.refuse",
            ),
            (
                "acne/*",
                json!({ "login": "acme" }),
                "acne/* in repository_rules.refuse is acme at GitHub now",
            ),
            (
                "a\n\u{202e}b",
                Value::Null,
                "\"a\\n\\u{202e}b\" in repository_rules.refuse is neither owner/name nor owner/*",
            ),
        ] {
            assert_eq!(says(entry, now), words);
        }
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
