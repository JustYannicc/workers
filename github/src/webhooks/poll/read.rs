//! One look at many pull requests, in the shape of webhook deliveries.
//!
//! A look asks GitHub once for all of them. What changed since the look before
//! becomes the deliveries a webhook would have sent, so that
//! [`normalize`](crate::webhooks::normalize) and the notification policies
//! treat both alike.

use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::reads::gh::{Problem, Rate, graphql};
use crate::webhooks::types::{Inbox, Watch};
use crate::webhooks::{Failure, Result};

/// Pull requests in one request. GitHub gives a query ten seconds.
pub(super) const AT_ONCE: usize = 20;
/// Pages of 100 checks read for one commit, as for the webhooks' baseline.
const CHECK_PAGES: usize = 5;

/// A run that waits for approval has no checks yet: only its suite shows it.
const WATCHED: &str = "fragment Watched on PullRequest {
  number title url state isDraft merged updatedAt headRefOid mergeable mergeStateStatus
  author { ...By }
  commits(last: 1) { nodes { commit { oid
    statusCheckRollup { contexts(first: 100) { ...Contexts } }
    checkSuites(last: 50) { nodes {
      status conclusion createdAt updatedAt workflowRun { databaseId runAttempt url workflow { name } }
    } }
  } } }
}
fragment Contexts on StatusCheckRollupContextConnection {
  pageInfo { hasNextPage endCursor }
  nodes {
    __typename
    ... on CheckRun {
      databaseId name status conclusion startedAt completedAt url
      pendingDeploymentRequest { waitTimer currentUserCanApprove }
    }
    ... on StatusContext { context state targetUrl createdAt updatedAt }
  }
}
fragment By on Actor { __typename login }";

/// The replies in a thread are reviews too, so the latest reviews hold every
/// new comment on the code.
const REMARKS: &str = "fragment Remarks on PullRequest {
  comments(last: 50, orderBy: { field: UPDATED_AT, direction: ASC }) { nodes {
    fullDatabaseId url body createdAt lastEditedAt author { ...By }
  } }
  reviews(last: 20) { nodes {
    fullDatabaseId url body state createdAt submittedAt lastEditedAt updatedAt author { ...By }
    comments(first: 50) { nodes {
      fullDatabaseId url body path line originalLine createdAt lastEditedAt author { ...By }
    } }
  } }
}";

/// The request for `count` pull requests; without `remarks`, only their state
/// and their checks.
pub(crate) fn query(count: usize, remarks: bool) -> String {
    let (mut vars, mut fields) = (Vec::new(), String::new());
    let also = if remarks { " ...Remarks" } else { "" };
    for i in 0..count {
        vars.push(format!("$o{i}: String!, $n{i}: String!, $p{i}: Int!"));
        fields.push_str(&format!(
            "  r{i}: repository(owner: $o{i}, name: $n{i}) {{ pullRequest(number: $p{i}) {{ ...Watched{also} }} }}\n"
        ));
    }
    let remarks = if remarks { REMARKS } else { "" };
    format!(
        "query({}) {{\n  rateLimit {{ limit remaining resetAt }}\n{fields}}}\n{WATCHED}\n{remarks}",
        vars.join(", ")
    )
}

/// A later page of one commit's checks.
pub(crate) fn more_checks_query() -> String {
    let contexts = WATCHED
        .split_once("fragment Contexts")
        .map_or("", |(_, rest)| rest);
    let contexts = contexts.split_once("\nfragment By").map_or("", |(c, _)| c);
    format!(
        "query($owner: String!, $name: String!, $oid: GitObjectID!, $after: String!) {{
  repository(owner: $owner, name: $name) {{ object(oid: $oid) {{ ... on Commit {{
    statusCheckRollup {{ contexts(first: 100, after: $after) {{ ...Contexts }} }}
  }} }} }}
}}
fragment Contexts{contexts}"
    )
}

/// Something a person or a bot wrote.
struct Remark {
    /// The webhook event it comes as, and the field of its body.
    event: &'static str,
    field: &'static str,
    id: u64,
    /// When others could first read it, and when it last changed.
    first: String,
    at: String,
    item: Value,
}

impl Remark {
    /// Comments and reviews count their ids apart.
    fn key(&self) -> String {
        format!("{}:{}", self.event, self.id)
    }
}

/// One pull request, as this look found it.
pub(crate) struct Look {
    /// In the shape of `GET /repos/{owner}/{repo}/pulls/{number}`.
    pub pr: Value,
    pub draft: bool,
    /// The checks of the head commit by snapshot key, each with the event a
    /// webhook brings it in. `None`: this look could not tell.
    checks: Option<Vec<(String, &'static str, Value)>>,
    /// `None`: not asked for.
    remarks: Option<Vec<Remark>>,
}

/// The answer for each pull request asked for, in order.
pub(crate) struct Looks {
    pub found: Vec<std::result::Result<Look, Problem>>,
    pub rate: Option<Rate>,
}

pub(super) async fn look(cfg: &Config, things: &[(String, u64)], remarks: bool) -> Result<Looks> {
    let mut vars = Map::new();
    for (i, (repo, number)) in things.iter().enumerate() {
        let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
        vars.insert(format!("o{i}"), json!(owner));
        vars.insert(format!("n{i}"), json!(name));
        vars.insert(format!("p{i}"), json!(number));
    }
    let answer = graphql(
        cfg,
        None,
        &query(things.len(), remarks),
        Value::Object(vars),
    )
    .await
    .map_err(Failure::read)?;
    let mut found = Vec::new();
    for (i, (repo, _)) in things.iter().enumerate() {
        let node = &answer.data[format!("r{i}")]["pullRequest"];
        if node.is_null() {
            let problem = answer.missing.iter().find(|(n, _)| *n == i);
            found.push(Err(problem.map_or_else(
                || Problem {
                    code: "not_found".into(),
                    message: "GitHub shows no such pull request".into(),
                },
                |(_, problem)| problem.clone(),
            )));
            continue;
        }
        let rest = later_checks(cfg, repo, node).await?;
        found.push(Ok(Look::read(node, rest)));
    }
    Ok(Looks {
        found,
        rate: Rate::read(&answer.data),
    })
}

/// The checks after the first hundred. `None` when there are more than we read.
async fn later_checks(cfg: &Config, repo: &str, node: &Value) -> Result<Option<Vec<Value>>> {
    let commit = &node["commits"]["nodes"][0]["commit"];
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    let mut page = commit["statusCheckRollup"]["contexts"]["pageInfo"].clone();
    let mut rest = Vec::new();
    for _ in 1..CHECK_PAGES {
        if page["hasNextPage"] != true {
            break;
        }
        let vars = json!({ "owner": owner, "name": name, "oid": commit["oid"], "after": page["endCursor"] });
        let answer = graphql(cfg, None, &more_checks_query(), vars)
            .await
            .map_err(Failure::read)?;
        let contexts = &answer.data["repository"]["object"]["statusCheckRollup"]["contexts"];
        rest.extend(nodes(contexts).cloned());
        page = contexts["pageInfo"].clone();
    }
    Ok((page["hasNextPage"] != true).then_some(rest))
}

fn nodes(connection: &Value) -> impl Iterator<Item = &Value> {
    connection["nodes"].as_array().into_iter().flatten()
}
fn lower(value: &Value) -> Option<String> {
    value.as_str().map(str::to_ascii_lowercase)
}
fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
/// GraphQL writes a large id as text.
fn id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}
/// The login as webhooks write it: GraphQL leaves out a bot's `[bot]`.
fn user(author: &Value) -> Value {
    let login = author["login"].as_str().unwrap_or("ghost");
    if author["__typename"] == "Bot" && !login.ends_with("[bot]") {
        json!({ "login": format!("{login}[bot]") })
    } else {
        json!({ "login": login })
    }
}

impl Look {
    /// `later`: the checks after the first page, `None` when some are unread.
    fn read(node: &Value, later: Option<Vec<Value>>) -> Self {
        let state = if node["state"] == "OPEN" {
            "open"
        } else {
            "closed"
        };
        let head = &node["headRefOid"];
        let commit = &node["commits"]["nodes"][0]["commit"];
        let contexts = &commit["statusCheckRollup"]["contexts"];
        // Right after a push the newest commit can still be the one before.
        let checks = later.filter(|_| commit["oid"] == *head).map(|later| {
            nodes(contexts)
                .chain(&later)
                .filter_map(|c| check(c, head))
                .chain(nodes(&commit["checkSuites"]).filter_map(|s| workflow_run(s, head)))
                .collect()
        });
        Self {
            pr: json!({
                "number": node["number"],
                "title": node["title"],
                "html_url": node["url"],
                "state": state,
                "merged": node["merged"],
                "updated_at": node["updatedAt"],
                "mergeable": match node["mergeable"].as_str() {
                    Some("MERGEABLE") => Some(true),
                    Some("CONFLICTING") => Some(false),
                    _ => None,
                },
                "mergeable_state": lower(&node["mergeStateStatus"]),
                "head": { "sha": head },
                "user": user(&node["author"]),
            }),
            draft: node["isDraft"] == true,
            checks,
            remarks: node.get("comments").map(|_| remarks(node)),
        }
    }

    /// The deliveries of the checks as they are. A check the snapshot already
    /// has this way is dropped by `normalize`.
    fn check_deliveries(&self, repo: &str) -> Vec<Inbox> {
        let checks = self.checks.iter().flatten();
        checks
            .map(|(key, event, body)| delivery(repo, event, key, body.clone()))
            .collect()
    }

    /// Everything that is news to `w`, as deliveries. On its first look only
    /// the checks, for the snapshot: what was there before is not news.
    pub(super) fn deliveries(&self, w: &Watch) -> Vec<Inbox> {
        let repo = &w.spec.repo;
        let Some(through) = &w.progress.remarks_through else {
            return self.check_deliveries(repo);
        };
        let mut news = Vec::new();
        let (was, updated) = (&w.snapshot, string(&self.pr["updated_at"]));
        let mut changed = |action: &str| {
            let body =
                json!({ "action": action, "number": self.pr["number"], "pull_request": self.pr });
            let source = format!("pull_request:{action}:{updated}");
            news.push(delivery(repo, "pull_request", &source, body));
        };
        if was.head_sha.as_deref() != self.pr["head"]["sha"].as_str() {
            changed("synchronize");
        }
        if w.progress.draft != self.draft {
            changed(if self.draft {
                "converted_to_draft"
            } else {
                "ready_for_review"
            });
        }
        if was.state.as_deref() != self.pr["state"].as_str()
            || (self.pr["merged"] == true && !was.merged)
        {
            changed(if self.pr["state"] == "open" {
                "reopened"
            } else {
                "closed"
            });
        }
        news.extend(self.check_deliveries(repo));
        for r in self.remarks.iter().flatten() {
            // GitHub's times are whole seconds: at the boundary the ids tell.
            let new = |at: &String| {
                at > through || (at == through && !w.progress.remark_ids.contains(&r.key()))
            };
            if !new(&r.at) {
                continue;
            }
            let action = match (r.field, new(&r.first)) {
                ("review", _) if r.item["state"] == "dismissed" => "dismissed",
                ("review", true) => "submitted",
                (_, true) => "created",
                (_, false) => "edited",
            };
            let mut body = json!({
                "action": action,
                "number": w.spec.number,
                "issue": { "number": w.spec.number, "pull_request": {} },
            });
            body[r.field] = r.item.clone();
            let source = format!("{}:{}:{}", r.event, r.id, r.at);
            news.push(delivery(repo, r.event, &source, body));
        }
        news
    }

    /// Keeps in `w` how far this look got, so that the next one, also after a
    /// restart, brings only what came later.
    pub(super) fn remember(&self, w: &mut Watch) {
        w.progress.draft = self.draft;
        // A check that ran again has a new id; the old one's result is over.
        if let Some(checks) = &self.checks
            && w.snapshot.head_sha.as_deref() == self.pr["head"]["sha"].as_str()
        {
            w.snapshot
                .ci
                .retain(|key, _| checks.iter().any(|(now, _, _)| now == key));
        }
        let Some(remarks) = &self.remarks else {
            return;
        };
        let through = w.progress.remarks_through.get_or_insert_default();
        for r in remarks {
            if r.at > *through {
                through.clone_from(&r.at);
                w.progress.remark_ids.clear();
            }
            if r.at == *through {
                w.progress.remark_ids.insert(r.key());
            }
        }
    }
}

fn delivery(repo: &str, event: &str, source: &str, body: Value) -> Inbox {
    Inbox {
        repo: repo.into(),
        event: event.into(),
        delivery: format!("poll:{source}"),
        body,
    }
}

/// A check, as its key in the snapshot, its webhook event and that one's body.
fn check(context: &Value, head: &Value) -> Option<(String, &'static str, Value)> {
    if context["__typename"] == "StatusContext" {
        let name = context["context"].as_str()?;
        let state = match context["state"].as_str()? {
            "EXPECTED" => "pending".into(),
            state => state.to_ascii_lowercase(),
        };
        let at = context["updatedAt"]
            .as_str()
            .or_else(|| context["createdAt"].as_str());
        let body = json!({
            "sha": head, "context": name, "state": state,
            "target_url": context["targetUrl"], "updated_at": at,
        });
        return Some((format!("status:{name}"), "status", body));
    }
    let id = id(&context["databaseId"])?;
    let mut status = lower(&context["status"])?;
    // One that waits for a timer goes on by itself.
    let held = &context["pendingDeploymentRequest"];
    if status == "waiting" && held["currentUserCanApprove"] != true && held["waitTimer"] != 0 {
        status = "pending".into();
    }
    let action = if status == "completed" {
        "completed"
    } else {
        "created"
    };
    let body = json!({ "action": action, "check_run": {
        "id": id, "name": context["name"], "head_sha": head, "status": status,
        "conclusion": lower(&context["conclusion"]), "html_url": context["url"],
        "started_at": context["startedAt"], "completed_at": context["completedAt"],
    } });
    Some((format!("check_run:{id}"), "check_run", body))
}

/// The workflow run of a check suite. The suites of other apps have none, and
/// can stay queued for good.
fn workflow_run(suite: &Value, head: &Value) -> Option<(String, &'static str, Value)> {
    let run = &suite["workflowRun"];
    let id = id(&run["databaseId"])?;
    let status = lower(&suite["status"])?;
    let (action, at) = match status.as_str() {
        "completed" => ("completed", &suite["updatedAt"]),
        // It changes with every step of a running one, which is no news.
        "in_progress" => ("in_progress", &suite["createdAt"]),
        _ => ("requested", &suite["createdAt"]),
    };
    let body = json!({ "action": action, "workflow_run": {
        "id": id, "name": run["workflow"]["name"], "head_sha": head, "status": status,
        "conclusion": lower(&suite["conclusion"]), "run_attempt": run["runAttempt"],
        "html_url": run["url"], "updated_at": at,
    } });
    Some((format!("workflow_run:{id}"), "workflow_run", body))
}

/// What was written on the pull request, the oldest first.
fn remarks(node: &Value) -> Vec<Remark> {
    let mut all = Vec::new();
    let mut push = |event, field, first: String, at: String, node: &Value, more: Value| {
        let Some(id) = id(&node["fullDatabaseId"]) else {
            return;
        };
        let mut item = json!({
            "id": id, "html_url": node["url"], "body": node["body"], "user": user(&node["author"]),
        });
        for (key, value) in more.as_object().into_iter().flatten() {
            item[key] = value.clone();
        }
        all.push(Remark {
            event,
            field,
            id,
            at: at.max(first.clone()),
            first,
            item,
        });
    };
    for c in nodes(&node["comments"]) {
        let (first, edited) = (string(&c["createdAt"]), string(&c["lastEditedAt"]));
        push("issue_comment", "comment", first, edited, c, json!({}));
    }
    for r in nodes(&node["reviews"]) {
        // One that is still being written is nobody else's to read.
        if r["state"] == "PENDING" {
            continue;
        }
        let first = string(if r["submittedAt"].is_string() {
            &r["submittedAt"]
        } else {
            &r["createdAt"]
        });
        // Taking a review back is no edit of its text.
        let changed = if r["state"] == "DISMISSED" {
            &r["updatedAt"]
        } else {
            &r["lastEditedAt"]
        };
        let state = json!({ "state": lower(&r["state"]) });
        push(
            "pull_request_review",
            "review",
            first.clone(),
            string(changed),
            r,
            state,
        );
        for c in nodes(&r["comments"]) {
            // Written while the review was, and readable since it was sent.
            let shown = string(&c["createdAt"]).max(first.clone());
            let place = json!({
                "path": c["path"], "line": c["line"], "original_line": c["originalLine"],
            });
            let edited = string(&c["lastEditedAt"]);
            push(
                "pull_request_review_comment",
                "comment",
                shown,
                edited,
                c,
                place,
            );
        }
    }
    all.sort_by(|a, b| a.at.cmp(&b.at));
    all
}
