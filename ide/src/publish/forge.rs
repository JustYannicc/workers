//! The host's side: the pull request of a branch, asked of the worker that is
//! signed in there.
//!
//! `github` and `gitlab` are workers of their own and may be missing. Then the
//! host's page for a new pull request is all there is.

use std::time::Duration;

use serde_json::{Value, json};
use url::Url;

use super::address::{Address, clean};
use super::checkout::{Checkout, Place};
use super::wire::PullRequest;
use super::workers::{Workers, is_missing, words};

const LOOK_TIMEOUT: Duration = Duration::from_secs(25);
const CREATE_TIMEOUT: Duration = Duration::from_secs(90);
const FIELDS: &str = "number,title,url,state,isDraft,headRefOid,headRepositoryOwner";

#[derive(Clone)]
enum Kind {
    /// The repository as the `github` worker takes it.
    GitHub { repo: String },
    /// The account that is connected on that GitLab.
    GitLab { account: String },
}

/// Where the branch's pull request is.
#[derive(Clone)]
pub(super) struct Forge {
    kind: Option<Kind>,
    /// Where the branch is.
    from: Address,
    /// Where it goes: the same, or the original of a fork.
    into: Address,
}

/// What the host's worker says about a branch.
pub(super) enum Found {
    One(PullRequest),
    None,
    /// No worker for this host runs here.
    NoWorker,
    /// It didn't answer.
    Unknown(String),
}

impl Forge {
    /// `None` when the branch goes to no host, such as a folder.
    pub async fn of(workers: &dyn Workers, place: &Place) -> Option<Self> {
        let from = place.push_address()?.clone();
        let into = place.base_address()?.clone();
        let (host, scope) = (into.host.clone()?, into.scope.clone()?);
        from.scope.as_ref()?;
        let kind = if host == "github.com" {
            Some(Kind::GitHub { repo: scope })
        } else if let Some(account) = gitlab_account(workers, &host).await {
            Some(Kind::GitLab { account })
        } else if looks_like(&host, &["github", "ghe."]) {
            let repo = format!("{host}/{scope}");
            Some(Kind::GitHub { repo })
        } else {
            None
        };
        Some(Self { kind, from, into })
    }

    /// Whether a pull request can come of it: a worker opens one, or a person
    /// does on the host's page.
    pub fn can_open(&self, place: &Place) -> bool {
        self.kind.is_some() || self.page(place).is_some()
    }

    /// Whether a worker could open one. GitLab's has no place for the project a
    /// fork's goes into.
    pub fn is_served(&self, place: &Place) -> bool {
        match self.kind {
            Some(Kind::GitHub { .. }) => true,
            Some(Kind::GitLab { .. }) => !place.is_fork(),
            None => false,
        }
    }

    /// The branch's open pull request, or the one that was merged with exactly
    /// this commit.
    pub async fn find(&self, workers: &dyn Workers, checkout: &Checkout, place: &Place) -> Found {
        let (Some(branch), Some(head)) = (&place.branch, &place.head) else {
            return Found::None;
        };
        let answer = match &self.kind {
            Some(Kind::GitHub { repo }) => self.ask_github(workers, repo, branch).await,
            Some(Kind::GitLab { account }) => self.ask_gitlab(workers, account, branch).await,
            None => return Found::NoWorker,
        };
        let all = match answer {
            Ok(all) => all,
            Err(found) => return found,
        };
        let mut merged = None;
        for one in all {
            let is_open = one.shown.is_open();
            if is_open && (one.surely_ours || is_part_of(checkout, &one.head, head).await) {
                return Found::One(one.shown);
            }
            if one.shown.state == "merged" && one.head == *head {
                merged.get_or_insert(one.shown);
            }
        }
        merged.map_or(Found::None, Found::One)
    }

    async fn ask_github(
        &self,
        workers: &dyn Workers,
        repo: &str,
        branch: &str,
    ) -> Result<Vec<Candidate>, Found> {
        let head = format!("--head={branch}");
        let args = [
            "pr", "list", "-R", repo, &head, "--state", "all", "--limit", "30", "--json", FIELDS,
        ];
        let payload = json!({ "args": args, "timeout_ms": 20_000 });
        let answer = workers.call("github::exec", payload, LOOK_TIMEOUT).await;
        let answer = answer.map_err(|error| self.no_answer(&error))?;
        if answer["exit_code"].as_i64() != Some(0) {
            let why = answer["stderr"].as_str().unwrap_or_default();
            return Err(Found::Unknown(self.clean(why)));
        }
        let list = answer["stdout"].as_str().unwrap_or_default();
        let list: Vec<Value> = serde_json::from_str(list)
            .map_err(|_| Found::Unknown("the answer can't be read".to_string()))?;
        let owner = self.head_owner();
        Ok(list
            .iter()
            // Another fork can have a branch of that name.
            .filter(|one| {
                one["headRepositoryOwner"]["login"]
                    .as_str()
                    .is_some_and(|login| login.eq_ignore_ascii_case(owner))
            })
            .filter_map(|one| {
                let state = match one["state"].as_str()? {
                    "OPEN" if one["isDraft"] == json!(true) => "draft",
                    "OPEN" => "open",
                    "MERGED" => "merged",
                    _ => "closed",
                };
                Candidate::read(one, ["number", "url", "headRefOid"], state, true)
            })
            .collect())
    }

    async fn ask_gitlab(
        &self,
        workers: &dyn Workers,
        account: &str,
        branch: &str,
    ) -> Result<Vec<Candidate>, Found> {
        let payload = json!({
            "account": account,
            "project": self.into.scope,
            "source_branch": branch,
            "state": "all",
            "per_page": 30,
        });
        let answer = workers
            .call("gitlab::mr::list", payload, LOOK_TIMEOUT)
            .await;
        let answer = answer.map_err(|error| self.no_answer(&error))?;
        let Some(list) = answer["merge_requests"].as_array() else {
            return Err(Found::Unknown("the answer can't be read".to_string()));
        };
        Ok(list
            .iter()
            .filter_map(|one| {
                let state = match one["state"].as_str()? {
                    "opened" if one["draft"] == json!(true) => "draft",
                    "opened" => "open",
                    "merged" => "merged",
                    _ => "closed",
                };
                // The answer doesn't say which fork it comes from.
                Candidate::read(one, ["iid", "web_url", "sha"], state, false)
            })
            .collect())
    }

    fn no_answer(&self, error: &iii_sdk::errors::Error) -> Found {
        if is_missing(error) {
            Found::NoWorker
        } else {
            Found::Unknown(self.clean(&words(error)))
        }
    }

    /// Opens a pull request. `Ok(None)`: no worker here can.
    pub async fn create(
        &self,
        workers: &dyn Workers,
        place: &Place,
        title: &str,
        body: &str,
    ) -> Result<Option<PullRequest>, String> {
        if !self.is_served(place) {
            return Ok(None);
        }
        let branch = place.branch.as_deref().unwrap_or_default();
        let (function, payload) = match &self.kind {
            Some(Kind::GitHub { repo }) => {
                let head = if place.is_fork() {
                    format!("{}:{branch}", self.head_owner())
                } else {
                    branch.to_string()
                };
                (
                    "github::pr::create",
                    json!({
                        "repo": repo,
                        "title": title,
                        "body": body,
                        "head": head,
                        "base": place.base_branch,
                    }),
                )
            }
            Some(Kind::GitLab { account }) => {
                let mut payload = json!({
                    "account": account,
                    "project": self.into.scope,
                    "source_branch": branch,
                    "title": title,
                    "description": body,
                });
                if let Some(base) = &place.base_branch {
                    payload["target_branch"] = json!(base);
                }
                ("gitlab::mr::create", payload)
            }
            None => return Ok(None),
        };
        let answer = match workers.call(function, payload, CREATE_TIMEOUT).await {
            Ok(answer) => answer,
            Err(error) if is_missing(&error) => return Ok(None),
            Err(error) => return Err(self.clean(&words(&error))),
        };
        let url = match &self.kind {
            // gh prints the address, after what else it has to say.
            Some(Kind::GitHub { .. }) => answer["output"]
                .as_str()
                .and_then(|said| said.lines().rev().find(|line| line.starts_with("https://"))),
            _ => answer["web_url"].as_str(),
        };
        let number = url.and_then(|url| url.trim().rsplit('/').next()?.parse().ok());
        match (url, number) {
            (Some(url), Some(number)) => Ok(Some(PullRequest {
                number,
                url: url.trim().to_string(),
                title: title.to_string(),
                state: "open".to_string(),
            })),
            _ => Err("the host didn't say which pull request it opened".to_string()),
        }
    }

    /// The host's own page for a new pull request of this branch.
    pub fn page(&self, place: &Place) -> Option<String> {
        let branch = place.branch.as_deref()?;
        let host = self.into.host.as_deref()?;
        let (from, into) = (self.from.scope.as_deref()?, self.into.scope.as_deref()?);
        let mut page = Url::parse(&format!("https://{host}/")).ok()?;
        if matches!(self.kind, Some(Kind::GitLab { .. })) || looks_like(host, &["gitlab"]) {
            page.set_path(&format!("{from}/-/merge_requests/new"));
            page.query_pairs_mut()
                .append_pair("merge_request[source_branch]", branch);
        } else if matches!(self.kind, Some(Kind::GitHub { .. })) {
            let head = if place.is_fork() {
                format!("{}:{branch}", self.head_owner())
            } else {
                branch.to_string()
            };
            let between = match &place.base_branch {
                Some(base) => format!("{base}...{head}"),
                None => head,
            };
            page.set_path(&format!("{into}/compare/{between}"));
            page.set_query(Some("expand=1"));
        } else if host == "bitbucket.org" {
            page.set_path(&format!("{from}/pull-requests/new"));
            page.query_pairs_mut().append_pair("source", branch);
        } else {
            return None;
        }
        Some(page.into())
    }

    fn head_owner(&self) -> &str {
        let scope = self.from.scope.as_deref().unwrap_or_default();
        scope.split('/').next().unwrap_or_default()
    }

    fn clean(&self, text: &str) -> String {
        clean(&self.into.clean(&self.from.clean(text)))
            .trim()
            .to_string()
    }
}

struct Candidate {
    shown: PullRequest,
    head: String,
    surely_ours: bool,
}

impl Candidate {
    fn read(
        one: &Value,
        [number, url, head]: [&str; 3],
        state: &str,
        surely_ours: bool,
    ) -> Option<Self> {
        let url = one[url].as_str()?;
        // It becomes a link to click.
        let is_page = url.starts_with("https://") || url.starts_with("http://");
        is_page.then(|| {
            Some(Self {
                shown: PullRequest {
                    number: one[number].as_u64()?,
                    url: url.to_string(),
                    title: clean(one["title"].as_str().unwrap_or_default()),
                    state: state.to_string(),
                },
                head: one[head].as_str().unwrap_or_default().to_string(),
                surely_ours,
            })
        })?
    }
}

/// Whether a host's name says what runs there. One without a dot is an alias
/// from somebody's ssh settings, and no worker knows it.
fn looks_like(host: &str, names: &[&str]) -> bool {
    host.contains('.') && names.iter().any(|name| host.contains(name))
}

/// Whether `commit` is one that `head` stands on.
async fn is_part_of(checkout: &Checkout, commit: &str, head: &str) -> bool {
    let is_id = !commit.is_empty() && commit.bytes().all(|byte| byte.is_ascii_hexdigit());
    commit == head
        || (is_id
            && checkout.commit(commit).await.is_ok_and(|c| c.is_some())
            && checkout
                .git
                .value(&["merge-base", "--is-ancestor", commit, head])
                .await
                .is_ok_and(|part| part.is_some()))
}

/// The account on that GitLab, the default one first. Every GitLab has its
/// own, so none is guessed: another one could have a project of that name.
async fn gitlab_account(workers: &dyn Workers, host: &str) -> Option<String> {
    let payload = json!({ "service": "gitlab" });
    let answer = workers
        .call("connect::accounts::list", payload, LOOK_TIMEOUT)
        .await
        .ok()?;
    let there: Vec<&Value> = answer["accounts"]
        .as_array()?
        .iter()
        .filter(|account| {
            account["status"] == json!("connected")
                && account["site"]
                    .as_str()
                    .is_some_and(|site| site.eq_ignore_ascii_case(host))
                && account["services"]
                    .as_array()
                    .is_some_and(|services| services.contains(&json!("gitlab")))
        })
        .collect();
    let first = there
        .iter()
        .find(|account| account["default"] == json!(true))
        .or(there.first())?;
    first["account"].as_str().map(str::to_string)
}
