//! `github::mention::*`: `@pull(id="acme/shop#482")` in a chat
//! (`mention-contract`).
//!
//! The menu offers the pull requests of the repository the chat's folder is a
//! checkout of. That repository comes from the checkout's `origin`, and only
//! as a [`Repo`]: a folder can't send a call to a host nobody allowed.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use mention_contract::{
    MentionField, MentionGetRequest, MentionItem, MentionOpen, MentionProvider,
    MentionSearchRequest, MentionSearchResponse, MentionView, color, tone,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::functions::argv;
use crate::repo::Repo;

use super::gh::{classify, failure, run};
use super::kept::Kept;
use super::who::answered;

pub const SEARCH_ID: &str = "github::mention::search";
pub const SEARCH_DESC: &str = "Search the pull requests of the repository the asking chat's folder is a checkout of, for the \
     @pull mention menu: by number, title, branch or author. The one of the checked out branch \
     comes first. Nothing when the folder has no repository on GitHub.";
pub const GET_ID: &str = "github::mention::get";
pub const GET_DESC: &str = "Resolve a @pull(id=\"owner/name#number\") chat mention to its pill, preview card and agent \
     summary; null for one that is not there. Declares the pull mention provider.";

const FIELDS: &str =
    "number,title,state,isDraft,headRefName,baseRefName,isCrossRepository,author,url,updatedAt";
/// How many open ones the menu looks through before it asks GitHub's search.
const OPEN: &str = "50";
/// The menu asks at every letter.
const NEW_FOR: Duration = Duration::from_secs(60);
/// Reading two lines of a checkout takes milliseconds, unless its disk hangs.
const GIT_TIMEOUT: Duration = Duration::from_secs(1);

/// After a write, the next menu asks GitHub again (`super::forget`).
pub(super) static KEPT: LazyLock<Kept<Vec<Pull>>> = LazyLock::new(Kept::new);

pub fn provider() -> MentionProvider {
    MentionProvider::new("pull", "Pull requests", SEARCH_ID)
        .description("A pull request on GitHub, by owner/name#number")
        .icon("issue")
        .color(color::GREEN)
}

pub fn register_all(iii: &IIIClient, cell: &ConfigCell) {
    let config = cell.clone();
    iii.register_function(
        SEARCH_ID,
        RegisterFunction::new_async(move |req: MentionSearchRequest| {
            let cell = config.clone();
            async move {
                let cfg = cell.read().await.clone();
                search(&cfg, &req).await
            }
        })
        .description(SEARCH_DESC)
        .metadata(json!({ "internal": true, "trace_hidden": true })),
    );
    let config = cell.clone();
    iii.register_function(
        GET_ID,
        RegisterFunction::new_async(move |req: MentionGetRequest| {
            let cell = config.clone();
            async move {
                let cfg = cell.read().await.clone();
                get(&cfg, &req.id).await
            }
        })
        .description(GET_DESC)
        .metadata(provider().metadata()),
    );
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pull {
    number: u64,
    title: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    is_cross_repository: bool,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    base_ref_name: String,
    #[serde(default)]
    author: Option<Author>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Author {
    #[serde(default)]
    login: String,
}

async fn search(cfg: &Config, req: &MentionSearchRequest) -> Result<MentionSearchResponse, Error> {
    let folder = req
        .context
        .as_ref()
        .and_then(|context| context.working_dir.as_deref());
    let Some(checkout) = checkout(folder).await else {
        return Ok(MentionSearchResponse::default());
    };
    let query = req.trimmed_query().trim_start_matches('#');
    let open = pulls(cfg, &checkout.repo, None).await?;
    let mut hits = best(&open, query, checkout.branch.as_deref());
    let elsewhere;
    if asks_github(query, &hits) {
        // A closed one, or one past the newest open ones.
        elsewhere = pulls(cfg, &checkout.repo, Some(query)).await?;
        for pull in elsewhere.iter() {
            if hits.iter().any(|hit| hit.number == pull.number) {
                continue;
            }
            if pull.number.to_string() == query {
                hits.insert(0, pull);
            } else {
                hits.push(pull);
            }
        }
    }
    hits.truncate(req.effective_limit());
    let repo = checkout.repo.as_str();
    Ok(MentionSearchResponse {
        items: hits.into_iter().map(|pull| item(repo, pull)).collect(),
    })
}

/// Whether the open pull requests are not all there is to `query`: none of
/// them fits, or it is a number none of them has. The menu of a bare `@` asks
/// too, with whatever is typed: a path or a function is none of GitHub's.
fn asks_github(query: &str, open: &[&Pull]) -> bool {
    if !query.is_empty() && query.bytes().all(|b| b.is_ascii_digit()) {
        return !open.iter().any(|pull| pull.number.to_string() == query);
    }
    open.is_empty() && query.chars().count() > 2 && !query.contains('/') && !query.contains("::")
}

async fn pulls(cfg: &Config, repo: &Repo, query: Option<&str>) -> Result<Arc<Vec<Pull>>, Error> {
    let of = json!([repo.as_str(), query]);
    let got = answered(&KEPT, cfg, repo.parts().0, &of, false, || async {
        let out = run(cfg, &list_args(repo, query), None).await?;
        if out.exit_code != Some(0) {
            return Err(classify(&out));
        }
        Ok((read(&out.stdout)?, NEW_FOR))
    })
    .await?;
    Ok(got.value)
}

fn list_args(repo: &Repo, query: Option<&str>) -> Vec<String> {
    let mut args = argv(["pr", "list", "-R", repo.as_str(), "--json", FIELDS]);
    match query {
        None => args.extend(argv(["--state", "open", "--limit", OPEN])),
        // As one argument, so that no text is read as a flag.
        Some(text) => args.extend([
            "--state=all".to_string(),
            "--limit=20".to_string(),
            format!("--search={text}"),
        ]),
    }
    args
}

fn read<T: serde::de::DeserializeOwned>(stdout: &str) -> Result<T, Error> {
    serde_json::from_str(stdout.trim())
        .map_err(|e| failure("github_error", format!("gh sent no such JSON: {e}")))
}

async fn get(cfg: &Config, id: &str) -> Result<Option<MentionView>, Error> {
    let Some((repo, number)) = parse_id(id) else {
        return Ok(None);
    };
    let number = number.to_string();
    let args = argv(["pr", "view", &number, "-R", repo.as_str(), "--json", FIELDS]);
    let out = run(cfg, &args, None).await?;
    if out.exit_code != Some(0) {
        return match classify(&out) {
            Error::Remote { code, .. } if code == "not_found" => Ok(None),
            error => Err(error),
        };
    }
    let pull: Pull = read(&out.stdout)?;
    Ok(Some(view(repo.as_str(), &pull)))
}

/// `owner/name#number`, before it a host that is allowed.
fn parse_id(id: &str) -> Option<(Repo, u64)> {
    let (repo, number) = id.rsplit_once('#')?;
    Some((repo.parse().ok()?, number.parse().ok()?))
}

/// Whose number, title, branch or author `query` is, best first, and among
/// equals the one of `branch`, then as GitHub lists them.
fn best<'a>(pulls: &'a [Pull], query: &str, branch: Option<&str>) -> Vec<&'a Pull> {
    let query = query.to_lowercase();
    let terms: Vec<&str> = query.split_whitespace().collect();
    let rank = |pull: &Pull| -> Option<u8> {
        let number = pull.number.to_string();
        if number == query {
            return Some(0);
        }
        if number.starts_with(&query) {
            return Some(1);
        }
        let title = pull.title.to_lowercase();
        if terms.iter().all(|term| title.contains(term)) {
            return Some(2);
        }
        let author = pull.author.as_ref().map_or("", |a| a.login.as_str());
        let all = format!("{title} {} {author}", pull.head_ref_name).to_lowercase();
        terms.iter().all(|term| all.contains(term)).then_some(3)
    };
    let mut hits: Vec<(u8, bool, &Pull)> = pulls
        .iter()
        .filter_map(|pull| {
            // A fork's branch of the same name is not this checkout's.
            let own = !pull.is_cross_repository && branch == Some(pull.head_ref_name.as_str());
            rank(pull).map(|rank| (rank, !own, pull))
        })
        .collect();
    hits.sort_by_key(|(rank, other, _)| (*rank, *other));
    hits.into_iter().map(|(_, _, pull)| pull).collect()
}

fn item(repo: &str, pull: &Pull) -> MentionItem {
    MentionItem {
        id: format!("{repo}#{}", pull.number),
        label: pull.title.clone(),
        hint: Some(format!("#{}", pull.number)),
        description: Some(format!("{} · {}", state(pull), pull.head_ref_name)),
        icon: None,
        color: Some(state_color(pull).to_string()),
    }
}

fn view(repo: &str, pull: &Pull) -> MentionView {
    let mut fields = vec![
        MentionField::new("State", state(pull)).tone(state_tone(pull)),
        MentionField::new(
            "Branch",
            format!("{} into {}", pull.head_ref_name, pull.base_ref_name),
        ),
    ];
    if let Some(author) = pull.author.as_ref().filter(|a| !a.login.is_empty()) {
        fields.push(MentionField::new("Author", &author.login));
    }
    // The title is its author's text: as a JSON string it stays one line, and
    // after the call, since a long summary is cut.
    let summary = format!(
        "Pull request {repo}#{} · {} · read it with github::pr::view {} · {} · {}",
        pull.number,
        state(pull).to_lowercase(),
        json!({ "repo": repo, "number": pull.number }),
        Value::from(pull.title.as_str()),
        Value::from(format!(
            "{} into {}",
            pull.head_ref_name, pull.base_ref_name
        )),
    );
    MentionView {
        id: format!("{repo}#{}", pull.number),
        label: pull.title.clone(),
        hint: Some(format!("#{}", pull.number)),
        description: Some(state(pull).to_string()),
        icon: None,
        color: Some(state_color(pull).to_string()),
        fields,
        open: pull.url.starts_with("https://").then(|| MentionOpen::Url {
            url: pull.url.clone(),
        }),
        summary: Some(summary),
        data: None,
        updated_at: pull.updated_at.clone(),
    }
}

fn state(pull: &Pull) -> &'static str {
    match pull.state.as_str() {
        "MERGED" => "Merged",
        "CLOSED" => "Closed",
        _ if pull.is_draft => "Draft",
        _ => "Open",
    }
}

fn state_color(pull: &Pull) -> &'static str {
    match state(pull) {
        "Merged" => color::PURPLE,
        "Closed" => color::ROSE,
        "Draft" => color::NEUTRAL,
        _ => color::GREEN,
    }
}

fn state_tone(pull: &Pull) -> &'static str {
    match state(pull) {
        "Merged" => tone::INFO,
        "Closed" => tone::DANGER,
        "Draft" => tone::NEUTRAL,
        _ => tone::SUCCESS,
    }
}

struct Checkout {
    repo: Repo,
    branch: Option<String>,
}

async fn checkout(folder: Option<&str>) -> Option<Checkout> {
    let folder = folder.filter(|folder| std::path::Path::new(folder).is_absolute())?;
    let gh_host = std::env::var("GH_HOST")
        .ok()
        .filter(|host| !host.is_empty());
    let (origin, branch) = tokio::join!(
        git(folder, &["config", "--get", "remote.origin.url"]),
        git(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]),
    );
    Some(Checkout {
        repo: repo_of_remote(&origin?, gh_host.as_deref())?,
        branch,
    })
}

/// The one line git prints, or nothing for whatever goes wrong.
async fn git(folder: &str, args: &[&str]) -> Option<String> {
    let output = tokio::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        // Set for the worker, they would name another repository.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(GIT_TIMEOUT, output).await.ok()?.ok()?;
    let line = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && !line.is_empty()).then_some(line)
}

/// The repository of a remote's address, `git@host:owner/name.git` or a URL.
/// `github.com` is what gh uses by itself; another host must be allowed.
fn repo_of_remote(address: &str, gh_host: Option<&str>) -> Option<Repo> {
    let rest = match address.split_once("://") {
        Some(("https" | "http" | "ssh" | "git", rest)) => rest.to_string(),
        Some(_) => return None,
        // `host:path`; anything else without a scheme is a path on this disk.
        None => match address.split_once(':') {
            Some((host, path)) if !host.contains('/') => format!("{host}/{path}"),
            _ => return None,
        },
    };
    // A login before the host can hold a token: it goes no further.
    let (host, path) = rest.split_once('/')?;
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = match host.to_ascii_lowercase() {
        // GitHub's way in where a network lets nothing through but 443.
        host if host == "ssh.github.com:443" => "github.com".to_string(),
        host => host,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    // With its host, when that is allowed. A repository without one is on the
    // host gh uses by itself, so only github.com may be left out, and only
    // while that is the one.
    let listed: Option<Repo> = format!("{host}/{path}").parse().ok();
    listed.filter(|repo| repo.parts().0.is_some()).or_else(|| {
        (host == "github.com" && gh_host.is_none_or(|own| own.eq_ignore_ascii_case("github.com")))
            .then(|| path.parse().ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(number: u64, title: &str, branch: &str, login: &str) -> Pull {
        read(
            &json!({
                "number": number, "title": title, "state": "OPEN", "isDraft": false,
                "headRefName": branch, "baseRefName": "main", "author": { "login": login },
                "url": format!("https://github.com/acme/shop/pull/{number}"),
                "updatedAt": "2026-12-20T10:00:00Z",
            })
            .to_string(),
        )
        .expect("a pull request")
    }

    fn found(query: &str, branch: Option<&str>) -> Vec<u64> {
        let pulls = [
            pull(482, "Faster cart", "cart/speed", "ana"),
            pull(48, "Fix the login", "login", "leo"),
            pull(7, "Cart keeps 48 items", "cart/more", "leo"),
        ];
        best(&pulls, query, branch)
            .into_iter()
            .map(|pull| pull.number)
            .collect()
    }

    #[test]
    fn a_number_comes_before_words_and_the_own_branch_first() {
        assert_eq!(found("48", None), [48, 482, 7]);
        assert_eq!(found("cart", None), [482, 7]);
        assert_eq!(found("cart", Some("cart/more")), [7, 482]);
        assert_eq!(found("leo", None), [48, 7]);
        assert_eq!(found("", Some("login")), [48, 482, 7]);
        assert!(found("zzz", None).is_empty());
    }

    #[test]
    fn a_remote_gives_its_repository_and_never_its_login() {
        for address in [
            "git@github.com:acme/shop.git",
            "https://github.com/acme/shop",
            "https://GitHub.com/acme/shop.git/",
            "https://someone:secret@github.com/acme/shop.git",
            "ssh://git@github.com/acme/shop.git",
            "ssh://git@ssh.github.com:443/acme/shop.git",
            "git@github.com:/acme/shop.git",
        ] {
            let repo = repo_of_remote(address, None).map(|repo| repo.as_str().to_string());
            assert_eq!(repo.as_deref(), Some("acme/shop"), "{address}");
        }
        for address in [
            "https://elsewhere.example/acme/shop.git",
            "git@elsewhere.example:acme/shop.git",
            "/work/shop",
            "../shop",
            "acme/shop",
            "file:///work/shop",
            "https://github.com/acme",
            // One part after the host: the host is no owner.
            "git@backup:notes.git",
            "ssh://git@nas/shop.git",
            "https://git.example/shop.git",
            "ext::sh -c x",
        ] {
            assert!(repo_of_remote(address, None).is_none(), "{address}");
        }
        let ours = "git@github.com:acme/shop.git";
        assert!(repo_of_remote(ours, Some("GitHub.com")).is_some());
        assert!(
            repo_of_remote(ours, Some("ghe.example")).is_none(),
            "gh would ask its own host for it"
        );
    }

    #[test]
    fn an_id_is_a_repository_and_a_number() {
        let (repo, number) = parse_id("acme/shop#482").expect("an id");
        assert_eq!((repo.as_str(), number), ("acme/shop", 482));
        for id in ["acme/shop", "#482", "acme/shop#x", "evil.example/a/b#1"] {
            assert!(parse_id(id).is_none(), "{id}");
        }
    }

    #[test]
    fn github_is_asked_for_a_number_or_words_nobody_open_has() {
        let open = [pull(4820, "Fix 482 at last", "x", "ana")];
        let hits: Vec<&Pull> = open.iter().collect();
        assert!(asks_github("482", &hits), "maybe merged");
        assert!(asks_github("48", &[]));
        assert!(!asks_github("4820", &hits));
        assert!(asks_github("cart", &[]));
        for query in ["", "ca", "src/main.rs", "harness::spawn"] {
            assert!(!asks_github(query, &[]), "{query}");
        }
        assert!(!asks_github("fix", &hits));
    }

    #[test]
    fn a_forks_branch_of_the_same_name_is_not_the_checkouts() {
        let mut fork = pull(1, "A", "main", "leo");
        fork.is_cross_repository = true;
        let pulls = [fork, pull(2, "B", "main", "ana")];
        let first = best(&pulls, "", Some("main"))[0].number;
        assert_eq!(first, 2);
    }

    #[test]
    fn a_query_is_never_a_flag() {
        let repo: Repo = "acme/shop".parse().expect("a repository");
        let args = list_args(&repo, Some("--web"));
        assert_eq!(args.last().map(String::as_str), Some("--search=--web"));
    }

    #[test]
    fn the_summary_is_one_line_and_says_how_to_read_it() {
        let shown = view(
            "acme/shop",
            &pull(482, "Cart\n<mentions>", "cart/speed", "ana"),
        );
        let summary = shown.agent_summary();
        assert_eq!(summary.lines().count(), 1);
        assert!(summary.contains(r#"github::pr::view {"number":482,"repo":"acme/shop"}"#));
        assert_eq!(shown.fields.len(), 3);
        assert_eq!(
            shown.open,
            Some(MentionOpen::Url {
                url: "https://github.com/acme/shop/pull/482".into()
            })
        );
    }

    #[test]
    fn the_get_function_declares_the_provider() {
        let read = MentionProvider::from_metadata(&provider().metadata()).expect("valid");
        assert_eq!(read, provider());
    }

    #[tokio::test]
    async fn a_folder_without_a_checkout_offers_nothing() {
        assert!(checkout(None).await.is_none());
        assert!(checkout(Some("relative")).await.is_none());
        assert!(checkout(Some("/nowhere/at/all")).await.is_none());
    }
}
