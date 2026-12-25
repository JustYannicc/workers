//! `github::items::sources`: which accounts there are, and what a list of one
//! can be asked for.

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::format::{Kind, Problem};
use super::me::{hosts, me};
use super::search::FILTERS;
use crate::config::Config;

pub const SOURCES_ID: &str = "github::items::sources";
pub const SOURCES_DESC: &str = "Read-only. The GitHub accounts whose pull requests and issues github::items::list can list, one for each host, with the filters and orders it takes. One that cannot be read is there with its `problem`, such as not_signed_in with where to sign in.";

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
            kinds: vec![Kind::PullRequest, Kind::Issue],
            states: names(["open", "closed", "merged", "all"]),
            filters: names(FILTERS),
            sorts: names(["updated", "created", "oldest"]),
            problem: me.err().map(|e| Problem::of(cfg, &asked, &e, None)),
        });
    }
    Ok(SourcesResponse { sources })
}
