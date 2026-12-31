//! `--repository-rules` for the writes beside `github::pr::create`: what is
//! harmless in the account's own repositories, and not elsewhere.
//!
//! An approval policy sees the name of a function alone. So with the flag each
//! of [`TABLE`] is two of them. The open one keeps its name: right before it
//! writes, it asks GitHub whose repository that is, and refuses with
//! `ask_first` where its row does not let it run. `…-any` does the same thing
//! anywhere, and is the one a person is asked about.
//!
//! The lists `ask` and `refuse` of `repository_rules` come before all that: on
//! `ask` every open one refuses, and on `refuse` neither one of a pair opens an
//! issue there or edits what is there.
//!
//! GitHub's ids are compared, never names. What it leaves out of an answer
//! counts against the call: a mistake asks more often, never less.

mod asked;
mod branches;
mod calls;
mod conditions;
mod follows;
mod gists;
mod local;
mod memory;
mod merging;
mod skipped;
mod workflows;

use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use serde_json::{Map, Value, json};

use self::calls::{ForBot, Needs, Write};
use self::memory::Key;
pub(crate) use self::workflows::OF_COMMIT;
use self::workflows::{Acts, Also, OF_START};
use super::line::{Heard, Held, Said};
use super::rules::Lists;
use super::strict::Strict;
use super::{FunctionSpec, actions, attention, commits, issue, pr, rules, spec, writes};
use crate::config::{Config, RepositoryRules};
use crate::configuration::ConfigCell;
use crate::events::{self, CalledEmitter};
use crate::reads::gh::{failure, graphql, rest};
use crate::reads::who;
use crate::repo::Repo;

pub use self::asked::ASKED;
pub use self::gists::GISTS;

/// Where the open one of a row runs. Each also asks when a text has an `@` or
/// the call assigns somebody or takes them off, since they are told, and when it
/// can set off an auto-merge or a workflow that listens to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lets {
    /// The repository is the signed-in account's own.
    Own,
    /// So it is, or the account opened the pull request.
    OwnPull,
    /// Its own, and an open pull request of its own branches started the run.
    OwnPullRun,
    /// Its own and private, and nobody else has access.
    OnlyMe,
}

impl Lets {
    fn place(self) -> &'static str {
        match self {
            Self::Own => "in repositories of the signed-in account",
            Self::OwnPull => {
                "in repositories of the signed-in account, and on pull requests it opened"
            }
            Self::OwnPullRun => {
                "in repositories of the signed-in account, for a run that an open pull request started"
            }
            Self::OnlyMe => {
                "in private repositories of the signed-in account that nobody else can see"
            }
        }
    }
}

/// One write, and what lets it run without a question.
pub struct Row {
    pub id: &'static str,
    pub any: &'static str,
    describe: &'static str,
    any_desc: &'static str,
    pub lets: Lets,
    desc: &'static str,
}

macro_rules! row {
    ($id:literal, $lets:ident, $desc:expr) => {
        Row {
            id: $id,
            any: concat!($id, "-any"),
            describe: concat!($id, "-any::describe"),
            any_desc: concat!(
                "Does what ",
                $id,
                " does, where a person has to be asked first: that one refuses with ask_first there and names this function. Takes the same."
            ),
            lets: Lets::$lets,
            desc: $desc,
        }
    };
}

pub const TABLE: [Row; 17] = [
    row!("github::branch::create", Own, commits::BRANCH_DESC),
    // Nothing under `.github/`.
    row!("github::commit::create", Own, commits::COMMIT_DESC),
    row!(
        "github::pr::edit",
        OwnPull,
        "Edit a pull request's title, body, or base branch. Labels are github::pr::label's."
    ),
    row!("github::pr::label", Own, pr::LABEL_DESC),
    row!("github::issue::label", Own, issue::LABEL_DESC),
    row!(
        "github::pr::disable-auto-merge",
        Own,
        writes::DISABLE_AUTO_DESC
    ),
    row!("github::run::cancel", Own, actions::RUN_CANCEL_DESC),
    row!("github::run::rerun", OwnPullRun, actions::RUN_RERUN_DESC),
    row!("github::issue::create", OnlyMe, issue::CREATE_DESC),
    row!(
        "github::issue::edit",
        OnlyMe,
        "Edit the title, body, assignees, or milestone of an issue, or of a pull request. Labels are github::issue::label's, or github::pr::label's."
    ),
    row!("github::issue::close", OnlyMe, issue::CLOSE_DESC),
    row!("github::issue::reopen", OnlyMe, issue::REOPEN_DESC),
    row!("github::issue::comment", OnlyMe, issue::COMMENT_DESC),
    row!("github::pr::comment", OnlyMe, pr::COMMENT_DESC),
    row!("github::pr::reply", OnlyMe, attention::REPLY_DESC),
    row!("github::pr::review", OnlyMe, pr::REVIEW_DESC),
    row!("github::pr::ready", OnlyMe, writes::READY_DESC),
];

impl Row {
    /// Whether it writes nothing on `refuse` either way: what opens something there,
    /// or changes what somebody opened.
    fn is_refused(&self) -> bool {
        // Out of draft it asks for somebody's time.
        [
            issue::CREATE_ID,
            issue::EDIT_ID,
            pr::EDIT_ID,
            writes::READY_ID,
        ]
        .contains(&self.id)
    }
}

fn row<W: Write>() -> &'static Row {
    static ROWS: [Row; 17] = TABLE;
    let found = ROWS.iter().find(|row| row.id == W::ID);
    found.expect("every write has its row")
}

/// Runs `$run::<Request>` for each write of the table.
macro_rules! each_write {
    ($run:ident($($arg:expr),*)) => {
        $run::<commits::BranchRequest>($($arg),*);
        $run::<commits::CommitRequest>($($arg),*);
        $run::<pr::EditRequest>($($arg),*);
        $run::<pr::LabelRequest>($($arg),*);
        $run::<issue::LabelRequest>($($arg),*);
        $run::<writes::DisableAutoRequest>($($arg),*);
        $run::<actions::RunCancelRequest>($($arg),*);
        $run::<actions::RunRerunRequest>($($arg),*);
        $run::<issue::CreateRequest>($($arg),*);
        $run::<issue::EditRequest>($($arg),*);
        $run::<issue::CloseRequest>($($arg),*);
        $run::<issue::ReopenRequest>($($arg),*);
        $run::<issue::CommentRequest>($($arg),*);
        $run::<pr::CommentRequest>($($arg),*);
        $run::<attention::ReplyRequest>($($arg),*);
        $run::<pr::ReviewRequest>($($arg),*);
        $run::<writes::ReadyRequest>($($arg),*);
    };
}

// ---- the look ----

const NOTHING: &str = "Nothing was written.";
const ELSEWHERE: &str = "it is on a host of its own";
/// What the line has to hold.
const TOO_LONG: &str = "The repository and the names in the call have to fit into the line a person reads, and here they don't.";

/// The one question before a write: for `-any` only which repository and which
/// item that is, since a person decided the rest. `workflows`: also those, for a
/// call that one may start with.
/// `lists`: also what they have to be compared with.
fn question(
    lets: Option<Lets>,
    workflows: bool,
    needs: &Needs,
    lists: Option<&(Vec<String>, Vec<String>)>,
) -> String {
    let mut takes = String::from("$owner: String!, $name: String!");
    let mut asks = String::from("id databaseId nameWithOwner isPrivate isFork owner { id }");
    let mut ask = |more: &str| {
        asks.push_str("\n    ");
        asks.push_str(more);
    };
    if needs.number.is_some() {
        takes.push_str(", $number: Int!");
        let mut more = String::new();
        if lets == Some(Lets::OwnPull) {
            more.push_str(" author { ... on User { id } ... on Bot { id } }");
        }
        if lets.is_some() && needs.merges {
            more.push_str(" autoMergeRequest(includeStack: true) { enabledAt }");
        }
        if lets.is_some() && needs.words.is_some() {
            more.push_str(" headRefName body");
        }
        if matches!(needs.bot, Some(ForBot::Words)) {
            more.push_str(" labels(first: 100) { totalCount nodes { name } }");
        }
        if workflows && matches!(needs.acts.also, Some(Also::Pull(_))) {
            more.push_str(&format!(
                " headRefOid commits(last: 1) {{ nodes {{ commit {OF_COMMIT} }} }} baseRef {{ target {OF_COMMIT} }}"
            ));
        }
        ask(&format!(
            "item: issueOrPullRequest(number: $number) {{
      __typename
      ... on Issue {{ title repository {{ id nameWithOwner }} }}
      ... on PullRequest {{ title repository {{ id nameWithOwner }}{more} }}
    }}"
        ));
    }
    if lets == Some(Lets::OnlyMe) {
        ask("collaborators(first: 2, affiliation: ALL) { totalCount nodes { id } }");
    }
    if workflows && needs.acts.any() {
        ask(&format!("head: object(expression: \"HEAD\") {OF_COMMIT}"));
    }
    if workflows && needs.acts.pushed().is_some() {
        takes.push_str(", $pushed: String!");
        let of = match needs.acts.also {
            Some(Also::Commit(_)) => OF_COMMIT,
            _ => OF_START,
        };
        ask(&format!("pushed: object(expression: $pushed) {of}"));
    }
    if workflows && needs.acts.onto().is_some() {
        takes.push_str(", $onto: String!");
        ask(&format!(
            "onto: ref(qualifiedName: $onto) {{ target {OF_COMMIT} }}"
        ));
    }
    if lets.is_some() && needs.start.is_some() {
        takes.push_str(", $start: String!");
        ask("defaultBranchRef { compare(headRef: $start) { status } }");
    }
    const PULLS: &str = "{ totalCount nodes { state baseRefName repository { id } autoMergeRequest(includeStack: true) { enabledAt } } }";
    if lets.is_some() && needs.branch.is_some() {
        takes.push_str(", $branch: String!, $base: String!");
        // Also where each goes, for the lists.
        let feeds = PULLS.replace(
            "repository { id }",
            "repository { id nameWithOwner owner { id } }",
        );
        ask(&format!(
            "branch: ref(qualifiedName: $branch) {{
      associatedPullRequests(states: OPEN, first: 100) {feeds}
    }}
    into: pullRequests(baseRefName: $base, states: OPEN, first: 100) {PULLS}"
        ));
    }
    if lets.is_some() && needs.again {
        takes.push_str(", $commit: String!");
        ask(&format!(
            "defaultBranchRef {{ name }}
    commit: object(expression: $commit) {OF_COMMIT}
    ran: object(expression: $commit) {{
      ... on Commit {{ associatedPullRequests(first: 100) {PULLS} }}
    }}"
        ));
    }
    let mut more = String::new();
    if let Some((of_lists, entries)) = lists {
        takes.extend(of_lists.iter().map(|one| format!(", {one}")));
        more.extend(entries.iter().map(|one| format!("\n  {one}")));
    }
    format!(
        "query({takes}) {{\n  viewer {{ id }}\n  r0: repository(owner: $owner, name: $name) {{\n    {asks}\n  }}{more}\n}}"
    )
}

/// The documents, for a test against GitHub's schema.
pub(crate) fn documents() -> Vec<(&'static str, String)> {
    let needs = |also| Needs {
        acts: Acts {
            labels: true,
            also,
            ..Acts::default()
        },
        ..Needs::default()
    };
    let item = |also| Needs {
        number: Some(1),
        ..needs(also)
    };
    let edit = Needs {
        merges: true,
        words: Some([None, None]),
        bot: Some(ForBot::Words),
        ..item(Some(Also::Pull(Some(""))))
    };
    let start = Needs {
        start: Some(""),
        ..needs(Some(Also::Start("")))
    };
    let branch = Needs {
        branch: Some(""),
        ..needs(Some(Also::Commit("")))
    };
    let again = Needs {
        again: true,
        ..needs(Some(Also::Run))
    };
    let own = |lets, needs: &Needs| question(Some(lets), true, needs, None);
    let (takes, asks, _) = Lists::new(
        RepositoryRules {
            ask: Some(vec!["acme/*".into()]),
            refuse: Some(vec!["acme/docs".into()]),
            ..RepositoryRules::default()
        },
        false,
        false,
    )
    .question();
    let listed = (takes, asks);
    let mut all = merging::documents();
    all.extend(asked::documents());
    all.extend([
        ("own", own(Lets::Own, &needs(None))),
        ("own, a start", own(Lets::Own, &start)),
        ("own, a branch", own(Lets::Own, &branch)),
        ("own, a run", own(Lets::OwnPullRun, &again)),
        ("own, a pull request", own(Lets::OwnPull, &edit)),
        ("own, only me", own(Lets::OnlyMe, &item(None))),
        ("own, asked", question(None, false, &item(None), None)),
        (
            "own, on the lists",
            question(Some(Lets::Own), true, &needs(None), Some(&listed)),
        ),
        (
            "own, described",
            question(None, true, &item(Some(Also::Pull(None))), None),
        ),
    ]);
    all
}

/// What GitHub said, and whether that is all that was asked.
struct Seen {
    data: Value,
    whole: bool,
    /// The run it is about, which GraphQL does not find by its number.
    run: Value,
    /// Who is asked to join, and may read all of it once they say yes. Only
    /// REST knows.
    invited: Value,
}

async fn look(
    cfg: &Config,
    to: &Repo,
    lets: Option<Lets>,
    workflows: bool,
    needs: &Needs<'_>,
    lists: Option<&Lists>,
) -> Result<Seen, Error> {
    let (host, owner, name) = to.parts();
    let mut vars = Map::from_iter([("owner".into(), json!(owner)), ("name".into(), json!(name))]);
    if let Some(number) = needs.number {
        vars.insert("number".into(), json!(number));
    }
    if let Some(pushed) = needs.acts.pushed().filter(|_| workflows) {
        vars.insert("pushed".into(), json!(pushed));
    }
    if let Some(onto) = needs.acts.onto().filter(|_| workflows) {
        vars.insert("onto".into(), json!(onto));
    }
    // Before who has access: somebody who joins in between is on one of the two
    // lists, and with no answer a person is asked.
    let mut invited = Value::Null;
    if lets == Some(Lets::OnlyMe) {
        let path = format!("repos/{owner}/{name}/invitations");
        invited = rest(cfg, host, &path).await.unwrap_or_default();
    }
    let mut run = Value::Null;
    if lets.is_some() {
        if let Some(start) = needs.start {
            vars.insert("start".into(), json!(start));
        }
        if let Some(branch) = needs.branch {
            vars.insert("branch".into(), json!(format!("refs/heads/{branch}")));
            vars.insert("base".into(), json!(branch));
        }
        if let Some(id) = needs.run {
            run = the_run(cfg, to, id).await?;
        }
        if needs.again {
            let commit = run["head_sha"].as_str().unwrap_or_default();
            vars.insert("commit".into(), json!(commit));
        }
    }
    let lists = lists.map(|lists| {
        let (takes, asks, values) = lists.question();
        vars.extend(values);
        (takes, asks)
    });
    let question = question(lets, workflows, needs, lists.as_ref());
    let found = graphql(cfg, host, &question, Value::Object(vars)).await?;
    Ok(Seen {
        whole: found.problems.is_empty() && found.missing.is_empty(),
        data: found.data,
        run,
        invited,
    })
}

async fn the_run(cfg: &Config, to: &Repo, id: u64) -> Result<Value, Error> {
    let (host, owner, name) = to.parts();
    let path = format!("repos/{owner}/{name}/actions/runs/{id}");
    rest(cfg, host, &path).await
}

/// Why a person is asked: none when the open one may write.
fn judge(lets: Lets, needs: &Needs, seen: &Seen) -> Option<String> {
    let there = &seen.data["r0"];
    let id = |value: &Value| value["id"].as_str().map(str::to_string);
    let ids = (id(&seen.data["viewer"]), id(there), id(&there["owner"]));
    let (Some(me), Some(repo), Some(owner)) = ids else {
        return Some("GitHub does not say whose repository that is".into());
    };
    let item = &there["item"];
    if needs.number.is_some() && id(&item["repository"]).as_ref() != Some(&repo) {
        return Some("GitHub does not say where that number leads".into());
    }
    if owner != me {
        let is_mine = lets == Lets::OwnPull && id(&item["author"]).as_ref() == Some(&me);
        if !is_mine {
            return Some("it is not the signed-in account's own".into());
        }
    }
    if !seen.whole {
        return Some("GitHub kept a part of its answer back".into());
    }
    if lets == Lets::OnlyMe && there["isPrivate"] != true {
        return Some("GitHub does not call it private, so others may read it".into());
    }
    // Who has access to the original can have it to a private fork.
    if lets == Lets::OnlyMe && there["isFork"] != false {
        return Some("it is a fork, which others may read".into());
    }
    if lets == Lets::OnlyMe {
        let access = &there["collaborators"];
        let alone = access["totalCount"] == 1
            && access["nodes"]
                .as_array()
                .is_some_and(|nodes| nodes.len() == 1 && id(&nodes[0]).as_ref() == Some(&me));
        if !alone {
            return Some("GitHub does not say that nobody else has access to it".into());
        }
        if seen.invited.as_array().is_none_or(|all| !all.is_empty()) {
            return Some("somebody is invited to it, or GitHub does not say".into());
        }
    }
    if needs
        .words
        .is_some_and(|words| merging::closing::after_edit(there, words))
    {
        return Some("with that text its merge closes issues in other repositories".into());
    }
    if needs.acts.any()
        && let Some(why) = workflows::start(there, &needs.acts)
    {
        return Some(format!("this may start something there: {why}"));
    }
    // A commit of somebody's fork can be named in the original too, and what
    // is in it would run as a branch of its own.
    let compared = &there["defaultBranchRef"]["compare"]["status"];
    if needs.start.is_some() && compared != "BEHIND" && compared != "IDENTICAL" {
        return Some("the commit it starts at is not one of its default branch".into());
    }
    if needs.run.is_some()
        && let Some(why) = judge_run(needs.again, there, &seen.run)
    {
        return Some(why.into());
    }
    let path = seen.run["path"].as_str().unwrap_or_default();
    if needs.again && !workflows::is_read(there, path) {
        return Some("the workflow of the run is none of those that can be read".into());
    }
    // GitHub says `null` where there is none.
    let mut pulls = Vec::new();
    if needs.merges && item["__typename"] != "Issue" {
        pulls.push(item);
    }
    let mut lists = Vec::new();
    if needs.branch.is_some() {
        // One that is not there has none: the write says so.
        if !there["branch"].is_null() {
            lists.push((&there["branch"]["associatedPullRequests"], false));
        }
        lists.push((&there["into"], false));
    }
    if needs.again {
        lists.push((&there["ran"]["associatedPullRequests"], true));
    }
    for (list, ran) in lists {
        let Some(nodes) = list["nodes"].as_array() else {
            return Some("GitHub does not say which pull requests it belongs to".into());
        };
        if list["totalCount"] != nodes.len() {
            return Some("it belongs to more pull requests than can be looked at".into());
        }
        // A commit of a fork belongs to a pull request of the original too. What
        // is pushed to one's own fork may show there; what runs may not. And
        // what ran when one was merged or closed may be a release.
        let is_open_here = |pull: &Value| {
            id(&pull["repository"]).as_ref() == Some(&repo) && pull["state"] == "OPEN"
        };
        if ran && (nodes.is_empty() || !nodes.iter().all(is_open_here)) {
            return Some(
                "the commit it ran on is not one of open pull requests of this repository alone"
                    .into(),
            );
        }
        // GitHub took the workflows from that one too.
        let default = &there["defaultBranchRef"]["name"];
        let is_into_default = |pull: &Value| default.is_string() && pull["baseRefName"] == *default;
        if ran && !nodes.iter().all(is_into_default) {
            return Some("its pull request goes into another branch than the default one".into());
        }
        pulls.extend(nodes);
    }
    let is_off = |pull: &&Value| pull.get("autoMergeRequest").is_some_and(Value::is_null);
    if !pulls.iter().all(is_off) {
        return Some("auto-merge is on, or GitHub does not say, and this may merge it".into());
    }
    None
}

/// A run that is seen in a fork can be about a pull request of the original.
/// `again`: it is to run once more, with what it may do.
fn judge_run(again: bool, there: &Value, run: &Value) -> Option<&'static str> {
    let here = &there["databaseId"];
    let is_here = here.is_u64()
        && run["repository"]["id"] == *here
        && run["pull_requests"].as_array().is_some_and(|pulls| {
            let base = |pull: &Value| pull["base"]["repo"]["id"] == *here;
            pulls.iter().all(base)
        });
    if !is_here {
        return Some("GitHub does not say that the run is about this repository alone");
    }
    if !again {
        return None;
    }
    if run["event"] != "pull_request" {
        return Some("no pull request started that run");
    }
    if run["head_repository"]["id"] != *here {
        return Some("the run has the code of another repository, or GitHub does not say");
    }
    // Somebody has to let it run first. Null while it runs.
    let waits = |field: &str| {
        run.get(field).is_none_or(|is| *is == "action_required") || run["status"].is_null()
    };
    (waits("status") || waits("conclusion")).then_some("the run waits for somebody's yes")
}

// ---- the call ----

/// What the call says to the person, with what it may set off.
fn says<W: Write>(call: &W) -> Said {
    let needs = call.needs();
    Said {
        starts: needs.acts.any(),
        publishes: needs.again,
        merges: needs.merges || needs.again || needs.branch.is_some(),
        bot: needs.bot.is_some(),
        ..call.says()
    }
}

/// Why the call asks by what it says itself, wherever it goes.
fn tells<W: Write>(call: &W) -> Option<&'static str> {
    if call.may_name() {
        return Some("a text has an @, or a letter written as a number, and who is named is told");
    }
    call.needs().asks
}

/// Why a person is asked in a repository where a bot lands: `github::pr::merge`
/// tells it, once nothing is left open, and nobody else does so by the way. The
/// label may still be on from before, so any text could. `on`: the labels of the
/// pull request.
async fn tells_a_bot(
    iii: &IIIClient,
    cfg: &Config,
    to: &Repo,
    told: ForBot<'_>,
    on: Option<Vec<String>>,
) -> Result<Option<String>, Error> {
    if told.tells(None, on.as_deref()) == Some(false) {
        return Ok(None);
    }
    let bots = match rules::bots(iii, cfg, to).await? {
        Ok(bots) => bots,
        Err(why) => return Ok(Some(format!("a bot may land there: {why}"))),
    };
    let tells = told.tells(Some(&bots), on.as_deref()) != Some(false);
    Ok(tells.then(|| match told {
        ForBot::Words => {
            "a bot lands there, and its label is on, or GitHub does not say: it would merge with the new words".into()
        }
        _ => "a bot lands there, and this may tell it something: only github::pr::merge does".into(),
    }))
}

/// The repository under the name GitHub has for it now, when `there` is what was
/// asked for. An error when the call means something else than what was read.
/// `any`: the function a person was asked about, when one was.
fn place(
    there: &Value,
    written: &Repo,
    number: Option<u64>,
    any: Option<&str>,
    nothing: &str,
) -> Result<Option<Repo>, Error> {
    let name = there["nameWithOwner"].as_str();
    let (host, owner, repo) = written.parts();
    let on_host = |name: &str| host.map_or(name.into(), |host| format!("{host}/{name}"));
    let item = &there["item"]["repository"];
    let is_known = there["id"].is_string() && name.is_some();
    if any.is_some() && !(is_known && (number.is_none() || item["id"].is_string())) {
        // The person read a name, and nobody knows what it means.
        return Err(failure(
            "github_error",
            format!(
                "{nothing} GitHub does not say which repository {} is, or where the number leads. Try again later.",
                written.as_str()
            ),
        ));
    }
    // An issue that was transferred is still found where it was.
    if let (Some(number), Some(to)) = (number, item["nameWithOwner"].as_str())
        && is_known
        && item["id"] != there["id"]
    {
        return Err(failure(
            "moved",
            format!(
                "{nothing} {}#{number} is in {} now. Call it again with that repository, and the number it has there.",
                written.as_str(),
                on_host(to)
            ),
        ));
    }
    let Some(name) = name else { return Ok(None) };
    if let Some(any) = any
        && !name.eq_ignore_ascii_case(&format!("{owner}/{repo}"))
    {
        // The person read the other name.
        return Err(failure(
            "moved",
            format!(
                "{nothing} {} is {} now. Call {any} again with that name, so that the person reads which one it is.",
                written.as_str(),
                on_host(name),
            ),
        ));
    }
    if host.is_some() {
        return Ok(None);
    }
    let now = name.parse();
    now.map(Some)
        .map_err(|why: &str| failure("github_error", why))
}

/// GitHub ties a merge to a commit, and never to its text or the branch it goes
/// into. So no merge looks while an edit is at work, which may send the pull
/// request into another branch or have it close an issue elsewhere, and no edit
/// while a merge is: one lock for all of them, since a repository can have more
/// than one name. It is let go of however a call ends.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Waits for it as long as one run of gh may take.
async fn turn(cfg: &Config, nothing: &str) -> Result<tokio::sync::MutexGuard<'static, ()>, Error> {
    let most = Duration::from_millis(cfg.resolve_timeout(None));
    let turn = tokio::time::timeout(most, TURN.lock()).await;
    turn.map_err(|_| {
        failure(
            "busy",
            format!("{nothing} Another merge or edit is still at work. Try again in a moment."),
        )
    })
}

/// `asked`: a person was, since only the `-any` one gets here so.
async fn write<W: Write>(
    iii: &IIIClient,
    cfg: &Config,
    mut call: W,
    asked: bool,
) -> Result<W::Done, Error> {
    let row = row::<W>();
    let written = call.repo().clone();
    let ask_first = |why: &str| {
        failure(
            "ask_first",
            format!(
                "{NOTHING} A person has to be asked first about {}: {why}. {} takes the same and asks.",
                written.as_str(),
                row.any
            ),
        )
    };
    if let Some((code, why)) = call.needs().refused {
        return Err(failure(code, format!("{NOTHING} {why}")));
    }
    if asked && says(&call).line(&Heard::default()).is_none() {
        return Err(failure("too_long", format!("{NOTHING} {TOO_LONG}")));
    }
    // The account is the one of the host gh itself uses, and so are the lists.
    let is_elsewhere = written.parts().0.is_some();
    if !asked && is_elsewhere && !row.is_refused() {
        return Err(ask_first(ELSEWHERE));
    }

    let account = match asked {
        true => None,
        false => who::account(cfg, None).await.ok(),
    };
    // Until it is written.
    let _turn = match row.id {
        // The edit of an issue takes the number of a pull request too.
        pr::EDIT_ID | issue::EDIT_ID => Some(turn(cfg, NOTHING).await?),
        _ => None,
    };
    // Not before it is its turn: they may change while it waits.
    let lists = Lists::of(iii, &written, row.is_refused(), asked, NOTHING).await?;
    let began = Instant::now();
    let lets = (!asked && !is_elsewhere).then_some(row.lets);
    let seen = look(
        cfg,
        &written,
        lets,
        lets.is_some(),
        &call.needs(),
        lists.as_ref(),
    )
    .await?;
    let listed = match &lists {
        Some(lists) => lists.judge(&seen.data, &written, NOTHING)?,
        None => None,
    };
    if !asked && is_elsewhere {
        return Err(ask_first(listed.as_deref().unwrap_or(ELSEWHERE)));
    }
    let there = &seen.data["r0"];
    let any = asked.then_some(row.any);
    let now = place(there, &written, call.needs().number, any, NOTHING)?;
    // gh takes the number of a pull request there too, and nobody would hear
    // that it is one. The line of the edit says that it may be.
    let is_of_issues = row.id.starts_with("github::issue::") && row.id != issue::EDIT_ID;
    if is_of_issues && there["item"]["__typename"] == "PullRequest" {
        return Err(failure(
            "is_a_pull_request",
            format!("{NOTHING} That number is a pull request: use the functions of github::pr."),
        ));
    }
    if let Some(now) = &now {
        // What was looked at is what is written to.
        *call.repo() = now.clone();
    }
    if let Some(lets) = lets {
        let needs = call.needs();
        // What a list says comes first: nothing else about the call matters then. A
        // branch that is not there has no pull request, and the write says so.
        let branch = &there["branch"];
        let feeds = needs.branch.is_some() && !branch.is_null();
        let listed = listed.or_else(|| {
            let lists = lists.as_ref().filter(|_| feeds)?;
            let pulls = &branch["associatedPullRequests"];
            lists.marks(&seen.data).reached(pulls)
        });
        let why = listed.or_else(|| tells(&call).map(str::to_string));
        let mut why = why.or_else(|| judge(lets, &needs, &seen));
        if let (None, Some(told)) = (&why, needs.bot) {
            let to = now.as_ref().unwrap_or(&written);
            why = tells_a_bot(iii, cfg, to, told, labels(&there["item"])).await?;
        }
        if let Some(why) = why {
            // The person is asked next, and reads what was seen here.
            if let Some(before) = account
                && who::account_now(cfg, None).await.ok().as_ref() == Some(&before)
            {
                let to = now.as_ref().unwrap_or(&written);
                let key = Key::of(&before.key, to, row.id, &needs);
                memory::remember(key, heard(&seen, &needs), began);
            }
            return Err(ask_first(&why));
        }
        let looked_at = match needs.acts.also {
            Some(_) => &there["pushed"]["oid"],
            None => &there["head"]["oid"],
        };
        if let Some(commit) = looked_at.as_str() {
            call.start_at(commit);
        }
    }
    let id = if asked { row.any } else { row.id };
    let done = call.carry_out(id, cfg).await;
    // Even a failed one may have written something.
    crate::reads::forget();
    done
}

// ---- the line for the person ----

/// The gate waits half a second for a line, its own lookups included.
const WITHIN_MS: u64 = 300;

/// The labels that are on a pull request, when GitHub gave all of them. An issue
/// has none that a bot goes by.
fn labels(item: &Value) -> Option<Vec<String>> {
    if item["__typename"] == "Issue" {
        return Some(Vec::new());
    }
    let nodes = item["labels"]["nodes"].as_array()?;
    let names = nodes
        .iter()
        .map(|one| one["name"].as_str().map(str::to_string));
    let names: Option<Vec<_>> = names.collect();
    names.filter(|names| item["labels"]["totalCount"] == names.len())
}

/// What a look has for the line. What GitHub left out of the workflows counts as
/// one that listens: `start` says so itself.
fn heard(seen: &Seen, needs: &Needs) -> Heard {
    let there = &seen.data["r0"];
    let text = |value: &Value| value.as_str().map(str::to_string);
    Heard {
        title: text(&there["item"]["title"]).or_else(|| text(&seen.run["name"])),
        event: text(&seen.run["event"]),
        labels: labels(&there["item"]),
        listens: needs
            .acts
            .any()
            .then(|| workflows::start(there, &needs.acts).is_some()),
        ..Heard::default()
    }
}

/// Every write of the worker makes what was seen before it old.
pub(crate) fn forget() {
    memory::forget();
}

/// What the open one saw a moment ago, or what GitHub says when it comes in
/// time. The title does not wait for the workflows, which take twice as long.
async fn hear(
    cfg: &Config,
    to: &Repo,
    function: &'static str,
    needs: &Needs<'_>,
    within: Duration,
) -> Heard {
    let until = tokio::time::Instant::now() + within;
    let account = tokio::time::timeout_at(until, who::account(cfg, to.parts().0)).await;
    if let Ok(Ok(account)) = account
        && let Some(heard) = memory::recall(&Key::of(&account.key, to, function, needs))
    {
        return heard;
    }
    let title = async {
        needs.number?;
        let seen = tokio::time::timeout_at(until, look(cfg, to, None, false, needs, None)).await;
        seen.ok()?.ok()
    };
    let workflows = async {
        if !needs.acts.any() {
            return None;
        }
        let seen = tokio::time::timeout_at(until, look(cfg, to, None, true, needs, None)).await;
        seen.ok()?.ok()
    };
    let run = async {
        let run = tokio::time::timeout_at(until, the_run(cfg, to, needs.run?)).await;
        run.ok()?.ok()
    };
    let (title, seen, run) = tokio::join!(title, workflows, run);
    let named = Seen {
        data: title.map(|seen| seen.data).unwrap_or_default(),
        whole: true,
        run: run.unwrap_or_default(),
        invited: Value::Null,
    };
    Heard {
        listens: seen.and_then(|seen| heard(&seen, needs).listens),
        ..heard(&named, needs)
    }
}

/// The call that a line is for, or the line of one that is refused whatever the
/// person answers.
fn readable<W: Write>(arguments: Value) -> Result<W, String> {
    let refused = |why: &str| {
        let any = row::<W>().any;
        format!("GitHub: {any}. {why} It is refused, whatever you answer.")
    };
    let Ok(Strict(call)) = serde_json::from_value::<Strict<W>>(arguments) else {
        return Err(refused("The call can't be read."));
    };
    if let Some((_, why)) = call.needs().refused {
        return Err(refused(why));
    }
    match says(&call).line(&Heard::default()) {
        Some(_) => Ok(call),
        None => Err(refused(TOO_LONG)),
    }
}

/// The line, and whether a workflow may start with it.
async fn describe<W: Write>(iii: &IIIClient, cfg: &Config, held: Held) -> (String, bool) {
    let row = row::<W>();
    let within = Duration::from_millis(held.within_ms.unwrap_or(WITHIN_MS).min(4_000));
    let mut call = match readable::<W>(held.arguments) {
        Ok(call) => call,
        Err(line) => return (line, false),
    };
    let said = says(&call);
    let to = call.repo().clone();
    let refused = async {
        if !row.is_refused() {
            return None;
        }
        let refused = tokio::time::timeout(within, rules::refused_by_name(iii, &to));
        refused.await.ok().flatten()
    };
    let needs = call.needs();
    let bots = async {
        needs.bot?;
        let bots = tokio::time::timeout(within, rules::bots_by_name(iii, &to)).await;
        bots.ok()?
    };
    // The gate waits once, and not for one after the other.
    let hears = hear(cfg, &to, row.id, &needs, within);
    let (mut heard, bots, refused) = tokio::join!(hears, bots, refused);
    if let Some(why) = refused {
        let line = format!(
            "GitHub: {}. {why} It is refused, whatever you answer.",
            row.any
        );
        return (line, false);
    }
    let told = needs.bot;
    heard.bot = told.and_then(|told| told.tells(bots.as_deref(), heard.labels.as_deref()));
    let changes_workflows = row.id == commits::COMMIT_ID && needs.asks.is_some();
    let closes = |words| !merging::closing::says(&to, words).is_empty();
    // The pages take a person's second click by this alone: whatever has a write
    // do more than its button says belongs in here.
    let may_start = said.publishes
        || needs.words.is_some_and(closes)
        || said.stranger
        || changes_workflows
        || (said.starts && heard.listens != Some(false))
        || (said.bot && heard.bot != Some(false));
    (said.line(&heard).unwrap_or_default(), may_start)
}

// ---- registration ----

fn open_desc(row: &Row) -> String {
    let except = match row.id {
        commits::COMMIT_ID => ", but for a change under .github",
        pr::REVIEW_ID => "; an approval needs commit_sha",
        pr::EDIT_ID | issue::EDIT_ID => {
            ", but for a text by which its merge closes an issue of another repository"
        }
        _ => "",
    };
    // What a yes would not change either.
    let refused = match row.is_refused() {
        true => " Projects that take no work by AI answer takes_none, and to both functions.",
        false => "",
    };
    format!(
        "{} Runs {}{except}. Everywhere else, in a repository on repository_rules.ask, and when it names somebody with an @, assigns them, or may set off an auto-merge or a workflow, it refuses with ask_first and names {}, which asks a person.{refused}",
        row.desc,
        row.lets.place(),
        row.any
    )
}

fn register_both<W: Write>(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    let row = row::<W>();
    for asked in [false, true] {
        let (client, cell, emitter) = (iii.clone(), cell.clone(), emitter.clone());
        let id = if asked { row.any } else { row.id };
        let mut metadata = crate::titles::metadata(id);
        let desc = if asked {
            metadata["approval_describe"] = json!(row.describe);
            row.any_desc.to_string()
        } else {
            open_desc(row)
        };
        let handler = move |Strict(mut call): Strict<W>| {
            let (client, cell, emitter) = (client.clone(), cell.clone(), emitter.clone());
            async move {
                let about = call.about();
                let repo = Some(call.repo().as_str().to_string());
                events::run_and_emit(&emitter, id, about, repo, true, async move {
                    let cfg = cell.read().await.clone();
                    write(&client, &cfg, call, asked).await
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
            let (summary, may_start) = describe::<W>(&client, &cfg, held).await;
            Ok::<_, Error>(json!({ "summary": summary, "may_start": may_start }))
        }
    };
    iii.register_function(
        row.describe,
        RegisterFunction::new_async(describer)
            .description(format!(
                "Describes a call of {} in one line, for the person who approves it. Changes nothing.",
                row.any
            ))
            .metadata(json!({ "internal": true, "read_only": true })),
    );
}

/// Both of each write, in place of the one there is without the flag.
pub(crate) fn register(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    each_write!(register_both(iii, cell, emitter));
    merging::register(iii, cell, emitter);
    asked::register(iii, cell, emitter);
    gists::register(iii, cell, emitter);
}

fn add_specs<W: Write>(all: &mut Vec<FunctionSpec>) {
    let row = row::<W>();
    if [pr::LABEL_ID, issue::LABEL_ID].contains(&row.id) {
        all.push(spec::<W, W::Done>(row.id, row.desc));
    }
    all.push(spec::<W, W::Done>(row.any, row.any_desc));
}

/// What the worker offers beside [`super::catalog`] while the rules are on.
pub fn catalog() -> Vec<FunctionSpec> {
    let mut all = Vec::new();
    each_write!(add_specs(&mut all));
    all.extend(merging::catalog());
    all.extend(asked::catalog());
    all.extend(gists::catalog());
    all
}

#[cfg(test)]
mod tests;
