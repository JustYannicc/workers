//! `github::items::sources`: which accounts there are, and what a list of one
//! can be asked for.

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::format::{Kind, Problem, ProblemCode};
use super::me::{Host, hosts, me};
use super::problems::invalid;
use super::search::ListRequest;
use crate::config::Config;
use crate::reads::gh::Repo;

pub const SOURCES_ID: &str = "github::items::sources";
pub const SOURCES_DESC: &str = "Read-only. The GitHub accounts whose pull requests and issues github::items::list can list, one for each host, with the filters and orders it takes. One that cannot be read is there with its `problem`, such as not_signed_in with where to sign in.";

/// The names of [`Filters`](super::search::Filters).
const FILTERS: [&str; 8] = [
    "author",
    "assignee",
    "reviewer",
    "labels",
    "not_labels",
    "draft",
    "review",
    "checks",
];

/// Takes nothing.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SourcesRequest {}

/// `github::items::sources` response.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SourcesResponse {
    pub sources: Vec<Source>,
}

/// An account on a host.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Source {
    /// Opaque, and the same after a restart.
    pub id: String,
    /// `github`.
    pub provider: String,
    /// What people call it.
    pub name: String,
    pub host: String,
    /// The login; missing while it is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The `id` of this account where it is somebody: in `author`, `assignees`
    /// and `who`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub me: Option<String>,
    pub kinds: Vec<Kind>,
    /// What `state` can be. `merged` is only for pull requests.
    pub states: Vec<String>,
    /// The filters it can apply. `reviewer`, `draft`, `review` and `checks` are
    /// only for pull requests.
    pub filters: Vec<String>,
    pub sorts: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
}

fn names<const N: usize>(all: [&str; N]) -> Vec<String> {
    all.map(str::to_string).to_vec()
}

pub(crate) async fn sources(cfg: &Config) -> Result<SourcesResponse, Error> {
    let mut sources = Vec::new();
    for host in hosts(cfg).await.0 {
        let me = me(cfg, host.told.as_deref()).await;
        let asked = host.asked(me.as_ref().ok().map(|me| &**me));
        sources.push(Source {
            id: asked.source.clone(),
            provider: "github".into(),
            name: if asked.name == "github.com" {
                "GitHub".into()
            } else {
                asked.name.clone()
            },
            host: asked.name.clone(),
            account: asked.account.clone(),
            me: asked.account.clone(),
            kinds: vec![Kind::PullRequest, Kind::Issue],
            states: names(["open", "closed", "merged", "all"]),
            filters: names(FILTERS),
            sorts: names(["updated", "created", "oldest"]),
            problem: me.err().map(|e| Problem::of(cfg, &asked, &e, None)),
        });
    }
    Ok(SourcesResponse { sources })
}

/// Which sources are asked, each with its repositories.
pub(super) async fn chosen(
    cfg: &Config,
    r: &ListRequest,
    problems: &mut Vec<Problem>,
) -> Result<Vec<(Host, Vec<Repo>)>, Error> {
    let (mut all, unnamed) = hosts(cfg).await;
    if let Some(ids) = &r.sources {
        let known: Vec<String> = all.iter().map(Host::source).collect();
        if let Some(other) = ids.iter().find(|id| !known.contains(id)) {
            return Err(invalid(format!(
                "There is no source {other}: github::items::sources names them."
            )));
        }
        all.retain(|host| ids.contains(&host.source()));
    }
    let alone = all.len() == 1;
    let mut sources: Vec<(Host, Vec<Repo>)> =
        all.into_iter().map(|host| (host, Vec::new())).collect();
    let places: Vec<Repo> = r.places.iter().flatten().map(Repo::of_place).collect();
    if places.is_empty() {
        return Ok(sources);
    }
    for mut place in places {
        let its = sources.iter_mut().find(|(host, _)| match &place.host {
            Some(name) => host.is_called(name),
            None => alone || host.told.is_none(),
        });
        // gh knows its own host, and isn't told it.
        if its.as_ref().is_some_and(|(host, _)| host.told.is_none()) {
            place.host = None;
        }
        match its {
            Some((_, repos)) if repos.iter().any(|r| r.lower() == place.lower()) => {}
            Some((_, repos)) => repos.push(place),
            None => {
                let place = place.full();
                problems.push(match &unnamed {
                    // It may be on gh's own host, which did not say its name.
                    Some(why) if sources.iter().any(|(host, _)| host.told.is_none()) => {
                        Problem::of(cfg, &Host::unnamed().asked(None), why, Some(&place))
                    }
                    _ => {
                        let said = format!("{place} is on none of the hosts that were asked.");
                        Problem {
                            place: Some(place),
                            ..Problem::plain(ProblemCode::Invalid, said)
                        }
                    }
                });
            }
        }
    }
    sources.retain(|(_, repos)| !repos.is_empty());
    // The same question however a page puts them.
    sources.iter_mut().for_each(|(_, repos)| in_order(repos));
    Ok(sources)
}

fn in_order(repos: &mut [Repo]) {
    repos.sort_by_cached_key(|repo| repo.full().to_ascii_lowercase());
}
