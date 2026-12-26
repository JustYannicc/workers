//! What GitHub is asked about a pull request that is to be merged.

use std::time::Duration;

use chrono::{DateTime, Utc};
use iii_sdk::errors::Error;
use serde_json::{Map, Value, json};

use super::super::super::pr::MergeRequest;
use super::super::super::writes::whole_commit;
use super::github::{Github, of_github};
use super::{along, around, checks, landing, owner, pulls};
use crate::config::Config;
use crate::reads::gh::{args, graphql, graphql_at, push_host, rest, run};
use crate::repo::Repo;

/// What is asked about a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum About {
    /// A person decided: only what they read, and what would stop it anyway.
    Asked,
    /// All that a merge without a question rests on.
    Merge,
    /// The same, for a bot.
    Queue,
}

/// Where the open pull requests go that come from the branch it goes into: a merge
/// gives each a new commit.
const FEEDS: &str = "from: associatedPullRequests(states: OPEN, first: 100) { totalCount nodes { repository { id nameWithOwner owner { id } } } }";

/// What a tree is told by.
const ROOT: &str = "tree { entries { name type mode oid } }";

/// `delete`: also who else needs the branch it comes from. `since`: also what was
/// there when that one split off. `on_host`: a server of its own may know no
/// stacks yet.
fn question(about: About, delete: bool, since: bool, on_host: bool) -> String {
    let mut takes = String::from("$owner: String!, $name: String!, $number: Int!");
    let mut item = String::from(
        "title repository { id nameWithOwner } state isDraft headRefOid headRefName baseRefName mergeStateStatus isMergeQueueEnabled
        body closingIssuesReferences(first: 100) { totalCount nodes { repository { id } } }",
    );
    if !on_host {
        item.push_str(" stack { id }");
    }
    let mut asks = String::new();
    if about != About::Asked {
        item.push_str(&format!(
            "
        author {{ ... on User {{ id }} ... on Bot {{ id }} }} isCrossRepository headRepository {{ id }} createdAt
        baseRef {{ target {{ oid ... on Commit {{ {ROOT} }} }} {} }} mergeable reviewDecision isInMergeQueue
        autoMergeRequest(includeStack: true) {{ enabledAt }}
        headRef {{
          ever: associatedPullRequests {{ totalCount }}
          open: associatedPullRequests(states: OPEN) {{ totalCount }}
        }}
        timelineItems(itemTypes: [BASE_REF_CHANGED_EVENT, AUTOMATIC_BASE_CHANGE_SUCCEEDED_EVENT]) {{ filteredCount }}
        again: timelineItems(last: 1, itemTypes: [REOPENED_EVENT, READY_FOR_REVIEW_EVENT]) {{ nodes {{
          ... on ReopenedEvent {{ createdAt }}
          ... on ReadyForReviewEvent {{ createdAt }}
        }} }}
        potentialMergeCommit {{ {ROOT} parents(first: 3) {{ nodes {{ oid {ROOT} }} }} }}
        commits(last: 1) {{ nodes {{ commit {{ {ROOT} {} }} }} }}",
            FEEDS,
            checks::of_commit()
        ));
        asks.push_str(" owner { __typename id } defaultBranchRef { name }");
    }
    if about == About::Asked {
        // For the answer: which workflows were skipped.
        item.push_str(&format!(
            " commits(last: 1) {{ nodes {{ commit {{ oid {} }} }} }}",
            checks::of_suites()
        ));
    }
    if about == About::Merge {
        asks.push_str(&format!(" autoMergeAllowed {}", owner::OF_OTHERS));
    }
    if about == About::Queue {
        takes.push_str(", $label: String!");
        item.push_str(&format!("\n        {}", landing::OF_PULL));
        asks.push_str(" label(name: $label) { name }");
    }
    if delete {
        takes.push_str(", $head: String!");
        asks.push_str("\n    into: pullRequests(baseRefName: $head, states: OPEN) { totalCount }");
    }
    if since {
        takes.push_str(", $since: GitObjectID!");
        asks.push_str(&format!(
            "\n    since: object(oid: $since) {{ oid ... on Commit {{ {ROOT} }} }}"
        ));
    }
    format!(
        "query({takes}) {{
  viewer {{ id }}
  r0: repository(owner: $owner, name: $name) {{
    id nameWithOwner{asks}
    item: issueOrPullRequest(number: $number) {{
      __typename
      ... on Issue {{ title repository {{ id nameWithOwner }} }}
      ... on PullRequest {{
        {item}
      }}
    }}
  }}
}}"
    )
}

const ENDS_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  r0: repository(owner: $owner, name: $name) {
    item: issueOrPullRequest(number: $number) {
      ... on PullRequest { headRefName headRefOid baseRefName baseRef { target { oid } } }
    }
  }
}";

/// What can have changed while the rest was looked up.
fn once_more() -> String {
    format!(
        "query($owner: String!, $name: String!, $number: Int!) {{
  r0: repository(owner: $owner, name: $name) {{
    item: issueOrPullRequest(number: $number) {{
      ... on PullRequest {{
        state isDraft headRefOid baseRefName mergeStateStatus mergeable reviewDecision
        commits(last: 1) {{ nodes {{ commit {{ {ROOT} {} }} }} }}
      }}
    }}
  }}
}}",
        checks::of_commit()
    )
}

/// Looks at the checks again, right before the merge. What GitHub leaves out counts
/// as not told.
pub(super) async fn again(
    cfg: &Config,
    to: &Repo,
    number: u64,
    seen: &mut Seen,
) -> Result<(), Error> {
    let (host, owner, name) = to.parts();
    let vars = json!({ "owner": owner, "name": name, "number": number });
    let mut found = graphql(cfg, host, &once_more(), vars).await?;
    if let Some(commit) = found.data.pointer_mut("/r0/item/commits/nodes/0/commit") {
        checks::read_on(cfg, to, number, commit).await;
    }
    seen.whole &= found.problems.is_empty() && found.missing.is_empty();
    let now = found.data["r0"]["item"].as_object();
    match (now, seen.data["r0"]["item"].as_object_mut()) {
        (Some(now), Some(item)) => item.extend(now.clone()),
        _ => seen.whole = false,
    }
    Ok(())
}

/// The documents, for a test against GitHub's schema.
pub(in super::super) fn documents() -> Vec<(&'static str, String)> {
    let mut all = vec![
        ("merging", question(About::Merge, true, true, false)),
        ("merging, a bot", question(About::Queue, false, true, false)),
        (
            "merging, asked",
            question(About::Asked, false, false, false),
        ),
        ("merging, its ends", ENDS_QUERY.into()),
        ("merging, once more", once_more()),
    ];
    all.extend(around::documents());
    all.extend(checks::documents());
    all.extend(along::documents());
    all.extend(pulls::documents());
    all
}

/// The two commits that are merged, and how they came apart. A look counts only
/// while it is still about these two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ends {
    /// The branch it comes from, and its newest commit.
    pub name: String,
    pub head: String,
    /// The branch it goes into, and the newest commit of that.
    pub into: String,
    pub tip: String,
    /// Where the two split off, by GitHub: one such commit, if there are more.
    pub since: Option<String>,
    /// Every commit it brings has one parent alone, and GitHub gave all of them:
    /// then there is no other such commit.
    pub is_line: bool,
    /// The message of each commit it brings: none unless GitHub gave all of them.
    pub messages: Option<Vec<String>>,
    /// The id of each of them, by the same measure.
    pub commits: Option<Vec<String>>,
}

/// What GitHub said, and whether that is all that was asked.
pub(super) struct Seen {
    pub data: Value,
    pub whole: bool,
    pub ends: Option<Ends>,
    /// Who is asked to join the repository. Only REST knows, and only a merge
    /// without a question asks.
    pub invited: Value,
    /// When that was, by GitHub's clock.
    pub at: Option<DateTime<Utc>>,
}

impl Seen {
    pub(super) fn there(&self) -> &Value {
        &self.data["r0"]
    }
    pub(super) fn item(&self) -> &Value {
        &self.data["r0"]["item"]
    }
    /// The open pull requests that come from the branch it goes into.
    pub(super) fn feeds(&self) -> &Value {
        &self.item()["baseRef"]["from"]
    }
    /// Whether the pull request is still what `ends` says: what its commits are, and
    /// what is on the newest one, are two looks.
    pub(super) fn is_about(&self, ends: &Ends) -> bool {
        let item = self.item();
        item["headRefOid"] == ends.head.as_str() && item["baseRefName"] == ends.into.as_str()
    }
}

/// What GitHub's comparison of two commits says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Compared {
    /// Where they split off.
    pub since: String,
    /// Whether what came since is one line.
    pub is_line: bool,
    /// The message of each of those, when these are all.
    pub messages: Option<Vec<String>>,
    /// The id of each, when these are all.
    pub commits: Option<Vec<String>>,
}

pub(super) fn compared(found: &Value) -> Option<Compared> {
    let parents = found["parents"].as_array()?;
    let is_whole = found["total"] == parents.len();
    let all = |texts: &Value| {
        let texts = texts.as_array()?.iter();
        let texts: Option<Vec<_>> = texts.map(|one| one.as_str().map(str::to_string)).collect();
        texts.filter(|all| is_whole && all.len() == parents.len())
    };
    found["messages"].as_array()?;
    Some(Compared {
        since: found["since"].as_str()?.to_string(),
        is_line: is_whole && parents.iter().all(|many| *many == 1),
        messages: all(&found["messages"]),
        commits: all(&found["shas"]),
    })
}

/// GraphQL compares too, and does not say where they split off.
async fn compare(cfg: &Config, to: &Repo, tip: &str, head: &str) -> Option<Compared> {
    let whole = |sha| whole_commit("commit", Some(sha)).ok().flatten();
    let (tip, head) = (whole(tip)?, whole(head)?);
    let (host, owner, name) = to.parts();
    // One page, the longest there is. With more commits it asks.
    let path = format!("repos/{owner}/{name}/compare/{tip}...{head}?per_page=250");
    const ASKS: &str = "{since: .merge_base_commit.sha, total: .total_commits, parents: [.commits[].parents | length], messages: [.commits[].commit.message], shas: [.commits[].sha]}";
    let mut args = args(["api", &path, "--jq", ASKS]);
    push_host(&mut args, host);
    let out = run(cfg, &args, None).await.ok()?;
    if out.exit_code != Some(0) {
        return None;
    }
    compared(&serde_json::from_str(out.stdout.trim()).ok()?)
}

/// None when GitHub does not say what its ends are.
pub(super) async fn ends(cfg: &Config, to: &Repo, number: u64) -> Result<Option<Ends>, Error> {
    let (_, owner, name) = to.parts();
    let vars = json!({ "owner": owner, "name": name, "number": number });
    let found = graphql(cfg, to.parts().0, ENDS_QUERY, vars).await?;
    let item = &found.data["r0"]["item"];
    let told = [
        &item["headRefName"],
        &item["headRefOid"],
        &item["baseRefName"],
        &item["baseRef"]["target"]["oid"],
    ];
    let [Some(name), Some(head), Some(into), Some(tip)] =
        told.map(|told| told.as_str().map(str::to_string))
    else {
        return Ok(None);
    };
    let compared = compare(cfg, to, &tip, &head).await;
    let is_line = compared.as_ref().is_some_and(|it| it.is_line);
    let (since, messages, commits) = compared.map_or((None, None, None), |it| {
        (Some(it.since), it.messages, it.commits)
    });
    Ok(Some(Ends {
        name,
        head,
        into,
        tip,
        since,
        is_line,
        messages,
        commits,
    }))
}

pub(super) async fn look(
    cfg: &Config,
    to: &Repo,
    call: &MergeRequest,
    about: About,
    label: Option<&str>,
) -> Result<Seen, Error> {
    let (host, owner, name) = to.parts();
    let mut vars = Map::from_iter([
        ("owner".into(), json!(owner)),
        ("name".into(), json!(name)),
        ("number".into(), json!(call.number)),
    ]);
    // Before who can write there: somebody who joins in between is on one of the
    // two lists, and with no answer a person is asked.
    let (ends, invited) = tokio::join!(
        async {
            match about {
                About::Asked => Ok(None),
                _ => ends(cfg, to, call.number).await,
            }
        },
        async {
            match about {
                About::Merge => {
                    let path = format!("repos/{owner}/{name}/invitations");
                    rest(cfg, host, &path).await.unwrap_or_default()
                }
                _ => Value::Null,
            }
        }
    );
    let ends = ends?;
    let delete = about != About::Asked && call.delete_branch == Some(true);
    if delete {
        let head = ends.as_ref().map(|ends| ends.name.as_str());
        vars.insert("head".into(), json!(head.unwrap_or_default()));
    }
    if about == About::Queue {
        vars.insert("label".into(), json!(label));
    }
    let since = ends.as_ref().and_then(|ends| ends.since.as_ref());
    if let Some(since) = since {
        vars.insert("since".into(), json!(since));
    }
    let question = question(about, delete, since.is_some(), host.is_some());
    let (mut found, at) = graphql_at(cfg, host, &question, Value::Object(vars)).await?;
    if let Some(commit) = found.data.pointer_mut("/r0/item/commits/nodes/0/commit") {
        checks::read_on(cfg, to, call.number, commit).await;
    }
    Ok(Seen {
        whole: found.problems.is_empty() && found.missing.is_empty(),
        data: found.data,
        ends,
        invited,
        at,
    })
}

/// Before GitHub is asked once more: asking is what makes it work it out.
pub(super) const AGAIN_AFTER: Duration = Duration::from_secs(2);

/// Whether GitHub has yet to work out what comes of the merge, or something moved
/// while it was asked. `rests`: a merge without a question rests on it.
pub(super) fn is_working(seen: &Seen, rests: bool) -> bool {
    let item = seen.item();
    let is_unsaid =
        rests && item["mergeable"] != "CONFLICTING" && of_github(seen) == Err(Github::NotTold);
    item["state"] == "OPEN" && (item["mergeStateStatus"] == "UNKNOWN" || is_unsaid)
}
