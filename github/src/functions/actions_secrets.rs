//! The secrets of a repository that its workflows run with: their names and dates.
//! Storing one is in `set`. No value is ever read here: GitHub gives none back.

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::functions::collaborators::{Place, ask, cannot_tell, place_in};
use crate::reads::gh::{self, failure, rest};
use crate::repo::{Environment, Repo, SecretName, ValueFrom};

mod set;
mod vault;

pub(crate) use set::Set;
use set::SetNow;

pub const LIST_ID: &str = "github::actions-secret::list";
pub const LIST_DESC: &str = "Read-only. The secrets that the workflows of a repository run with, or those of one of its environments: names and dates, never a value. Also the names that come from its organization. With `name` and `value_from` it answers `now` too, as github::actions-secret::set takes it: copy it as it is. That is refused for a value that is not meant for this worker alone.";

const EACH: usize = 100;
/// More pages than this are not read.
const PAGES: usize = 10;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListRequest {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// One of its environments. Without it, what belongs to the repository itself.
    #[serde(default)]
    pub environment: Option<Environment>,
    /// The name that github::actions-secret::set is to store a value under.
    #[serde(default)]
    pub name: Option<SecretName>,
    /// Where that value is: `secret://NAME`.
    #[serde(default)]
    pub value_from: Option<ValueFrom>,
}

/// `github::actions-secret::list` response.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListResponse {
    pub place: Place,
    pub whose: Whose,
    /// The environment that was asked for.
    pub environment: Option<EnvironmentNow>,
    /// What is stored there.
    pub stored: Vec<Stored>,
    /// Of an environment: what the repository itself has. A workflow gets these where
    /// the environment has none of that name.
    pub of_the_repository: Vec<Stored>,
    /// What the organization gives this repository. A workflow gets these where
    /// neither has one of that name.
    pub of_the_organization: Vec<Stored>,
    /// With `name` and `value_from`: the `now` of github::actions-secret::set.
    pub now: Option<SetNow>,
}

/// One of them. Nobody can read its value back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Stored {
    pub name: String,
    /// When a value was last stored under it.
    pub last_set: String,
}

/// Whose repository it is, for the signed-in account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    Yours,
    /// It belongs to an organization that the signed-in account is a member of.
    YourOrganization,
    /// Somebody else's, or GitHub doesn't say.
    NotYours,
}

/// An environment of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentNow {
    /// As GitHub writes it.
    pub name: String,
    /// Whether somebody has to say yes before a workflow gets what is stored in it.
    pub reviewed: bool,
    /// Whether an admin of the repository can go on without that yes.
    pub admins_can_skip: bool,
}

pub(crate) const PLACE_QUERY: &str = "query($owner: String!, $name: String!) {
  viewer { login }
  r0: repository(owner: $owner, name: $name) {
    databaseId nameWithOwner url visibility viewerPermission
    owner { __typename login ... on Organization { viewerIsAMember } }
  }
}";

/// All that can be read of it at GitHub.
struct Seen {
    place: Place,
    whose: Whose,
    environment: Option<EnvironmentNow>,
    stored: Vec<Stored>,
    of_the_repository: Vec<Stored>,
    of_the_organization: Vec<Stored>,
}

/// The path of them after the repository's name.
fn path_of(environment: Option<&Environment>) -> String {
    match environment {
        None => "actions/secrets".into(),
        Some(environment) => format!("environments/{}/secrets", environment.in_a_path()),
    }
}

fn whose_is(place: &Place, is_a_member: &Value) -> Whose {
    if place.of_an_organization {
        return match is_a_member {
            Value::Bool(true) => Whose::YourOrganization,
            _ => Whose::NotYours,
        };
    }
    match place.owner().eq_ignore_ascii_case(&place.signed_in_as) {
        true => Whose::Yours,
        false => Whose::NotYours,
    }
}

/// All the names at a path, or an error.
async fn stored_at(cfg: &Config, repo: &gh::Repo, what: &str) -> Result<Vec<Stored>, Error> {
    let mut found = Vec::new();
    for page in 1..=PAGES {
        let path = repo.path(&format!("{what}?per_page={EACH}&page={page}"));
        let answer = rest(cfg, repo.host.as_deref(), &path).await?;
        let total = answer["total_count"].as_u64();
        let (Some(total), Some(all)) = (total, answer["secrets"].as_array()) else {
            return Err(cannot_tell("which names there are"));
        };
        for one in all {
            let named = one["name"].as_str().zip(one["updated_at"].as_str());
            let (name, last_set) = named.ok_or_else(|| cannot_tell("which names there are"))?;
            found.push(Stored {
                name: name.to_string(),
                last_set: last_set.to_string(),
            });
        }
        if found.len() as u64 == total {
            return Ok(found);
        }
        if all.len() < EACH {
            break;
        }
    }
    Err(cannot_tell("there are more names than it shows"))
}

/// What GitHub says of an environment. A rule that it doesn't know here counts as none:
/// nobody is told of a yes that nobody has to give.
fn environment_in(said: &Value) -> Option<EnvironmentNow> {
    let is_a_review = |rule: &Value| {
        let reviewers = rule["reviewers"].as_array();
        rule["type"] == "required_reviewers" && reviewers.is_some_and(|all| !all.is_empty())
    };
    let rules = said["protection_rules"].as_array();
    let reviewed = rules.is_some_and(|rules| rules.iter().any(is_a_review));
    Some(EnvironmentNow {
        name: said["name"].as_str()?.to_string(),
        reviewed,
        admins_can_skip: reviewed && said["can_admins_bypass"] != false,
    })
}

async fn environment_at(
    cfg: &Config,
    repo: &gh::Repo,
    environment: &Environment,
) -> Result<EnvironmentNow, Error> {
    let path = repo.path(&format!("environments/{}", environment.in_a_path()));
    let said = match rest(cfg, repo.host.as_deref(), &path).await {
        Err(Error::Remote { code, .. }) if code == "not_found" => {
            return Err(failure(
                "no_such_environment",
                "GitHub shows no environment of that name in this repository.",
            ));
        }
        said => said?,
    };
    let is_it = |found: &EnvironmentNow| found.name.eq_ignore_ascii_case(environment.as_str());
    let found = environment_in(&said).filter(is_it);
    found.ok_or_else(|| cannot_tell("which environment that is"))
}

/// The names of a repository or of one of its environments, and what is behind them.
async fn look_at(
    cfg: &Config,
    repo: &Repo,
    environment: Option<&Environment>,
) -> Result<Seen, Error> {
    let repo = gh::Repo::from(repo);
    let data = ask(cfg, &repo, PLACE_QUERY, json!({})).await?;
    let place = place_in(&data)?;
    let whose = whose_is(&place, &data["r0"]["owner"]["viewerIsAMember"]);
    let path = path_of(environment);
    // It first: without it there is nothing to read in it.
    let environment = match environment {
        None => None,
        Some(environment) => Some(environment_at(cfg, &repo, environment).await?),
    };
    let stored = stored_at(cfg, &repo, &path).await?;
    let of_the_repository = match environment {
        None => Vec::new(),
        Some(_) => stored_at(cfg, &repo, &path_of(None)).await?,
    };
    let of_the_organization = match place.of_an_organization {
        false => Vec::new(),
        true => stored_at(cfg, &repo, "actions/organization-secrets").await?,
    };
    Ok(Seen {
        place,
        whose,
        environment,
        stored,
        of_the_repository,
        of_the_organization,
    })
}

// ---- registration ----

async fn list(iii: &IIIClient, cfg: &Config, request: ListRequest) -> Result<ListResponse, Error> {
    // Whether that value can go there at all, before GitHub is asked.
    let wanted = match (&request.name, &request.value_from) {
        (Some(name), Some(from)) => Some((name, vault::mark_of(iii, from, &cfg.token).await?)),
        _ => None,
    };
    let seen = look_at(cfg, &request.repo, request.environment.as_ref()).await?;
    let now = wanted.map(|(name, mark)| SetNow::of(&seen, name, mark));
    Ok(ListResponse {
        place: seen.place,
        whose: seen.whose,
        environment: seen.environment,
        stored: seen.stored,
        of_the_repository: seen.of_the_repository,
        of_the_organization: seen.of_the_organization,
        now,
    })
}

/// The read. It calls nothing after it ran, as the reads of a page do.
pub(crate) fn register(iii: &IIIClient, cell: &ConfigCell) {
    let (client, cell) = (iii.clone(), cell.clone());
    iii.register_function(
        LIST_ID,
        RegisterFunction::new_async(move |request: ListRequest| {
            let (client, cell) = (client.clone(), cell.clone());
            async move {
                let cfg = cell.read().await.clone();
                list(&client, &cfg, request).await
            }
        })
        .description(LIST_DESC)
        .metadata(crate::titles::metadata(LIST_ID)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_is_said_only_where_there_is_one() {
        let someone = json!({ "type": "required_reviewers", "reviewers": [{ "type": "User" }] });
        let nobody = json!({ "type": "required_reviewers", "reviewers": [] });
        let timer = json!({ "type": "wait_timer", "wait_timer": 30 });
        for (rules, skip, wants) in [
            (json!([timer, someone]), json!(true), (true, true)),
            (json!([someone]), json!(false), (true, false)),
            // What it doesn't say is not said to be so.
            (json!([someone]), json!(null), (true, true)),
            (json!([nobody, timer]), json!(true), (false, false)),
            (json!([]), json!(true), (false, false)),
            (json!(null), json!(true), (false, false)),
        ] {
            let said = json!({
                "name": "registry", "protection_rules": rules, "can_admins_bypass": skip
            });
            let found = environment_in(&said).unwrap();
            assert_eq!((found.reviewed, found.admins_can_skip), wants, "{said}");
        }
        assert_eq!(environment_in(&json!({ "protection_rules": [] })), None);
    }

    #[test]
    fn it_is_yours_only_where_github_says_so() {
        let place = |name: &str, of_an_organization| Place {
            host: None,
            id: 1,
            name: name.into(),
            visibility: "private".into(),
            of_an_organization,
            signed_in_as: "mira".into(),
        };
        for (name, of_an_organization, member, wants) in [
            ("Mira/shop", false, json!(null), Whose::Yours),
            ("bo-lee/shop", false, json!(true), Whose::NotYours),
            ("acme/shop", true, json!(true), Whose::YourOrganization),
            ("acme/shop", true, json!(false), Whose::NotYours),
            ("acme/shop", true, json!(null), Whose::NotYours),
            ("mira/shop", true, json!(null), Whose::NotYours),
        ] {
            let place = place(name, of_an_organization);
            assert_eq!(whose_is(&place, &member), wants, "{name}, {member}");
        }
    }
}
