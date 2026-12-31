//! Who has access to a repository. Giving it to somebody is in `invite`, taking it
//! from them in `remove`.
//!
//! GitHub's REST answers say only the highest role somebody has, whatever gives
//! it. GraphQL says each source: the repository itself, a team, the
//! organization. Only what the repository itself gives can be taken here, so a
//! person is told what stays.

use iii_person_approval::Wrong;
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::functions::rules::whole;
use crate::reads::gh::{self, failure, graphql, rest};
use crate::repo::{Login, Repo, is_name};

mod invite;
mod remove;

pub(crate) use invite::Invite;
pub(crate) use remove::Remove;

pub const LIST_ID: &str = "github::collaborator::list";
pub const LIST_DESC: &str = "Read-only. Who has access to a repository, and who is invited: the role of each, what gives it to them, and what stays when github::collaborator::remove takes the repository's own part away. Only for an admin of the repository. `place` and an entry of `people`, as they are, make the `now` of that function. With the `login` of somebody who has no access, `place` and `outside` make the `now` of github::collaborator::invite.";

/// The code when GitHub's answer is not whole. Never taken for "nobody".
pub(super) const CANNOT_TELL: &str = "cannot_tell";
const EACH: usize = 100;
/// More pages than this are not read.
const PAGES: usize = 10;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListRequest {
    /// Target repository, "owner/name".
    pub repo: Repo,
    /// Only this person. In an organization with more than a thousand people
    /// that finds everybody.
    pub login: Option<Login>,
}

/// `github::collaborator::list` response.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListResponse {
    pub place: Place,
    pub people: Vec<Person>,
    /// Open invitations to an address that GitHub names nobody for. They can be
    /// taken back on GitHub's page.
    pub invited_by_address: usize,
    /// True when there are more people than were read: ask for one by `login`.
    pub more: bool,
    /// Who `login` is, when they have no access and no invitation. Null as well when
    /// GitHub knows nobody of that name.
    pub outside: Option<Outsider>,
}

/// Somebody who has no access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Outsider {
    /// GitHub's number for them, which stays when they change their login.
    pub id: u64,
    pub login: String,
    /// What they call themselves. Anybody can call themselves anything.
    pub name: Option<String>,
    /// Whether they are a member of the organization that owns the repository. Null
    /// when GitHub doesn't say.
    pub member: Option<bool>,
}

/// Which repository it is, and who asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The server it is on, when that is not github.com.
    pub host: Option<String>,
    /// GitHub's number for it, which stays when it gets another name.
    pub id: u64,
    /// `owner/name`, as GitHub writes it now.
    pub name: String,
    /// `public`, `private` or `internal`.
    pub visibility: String,
    /// True when an organization owns it, false for a person's own.
    pub of_an_organization: bool,
    /// Who gh is signed in as.
    pub signed_in_as: String,
}

/// Somebody who has access, or is invited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// GitHub's number for them, which stays when they change their name.
    pub id: u64,
    pub login: String,
    /// What they can do there, all sources together: `read`, `triage`,
    /// `moderate`, `write`, `maintain`, `admin`, or the name of a role that the
    /// organization made. For an invitation, what it offers.
    pub role: String,
    /// The role that the repository itself gives them. This is what can be taken
    /// away; null when their access comes from elsewhere.
    pub here: Option<String>,
    /// What else gives them access. It stays.
    pub keeps: Vec<Source>,
    /// False when GitHub doesn't say what gives them access, or what it says
    /// doesn't explain their role.
    pub sources_known: bool,
    /// Their own copy of a repository that is not public. GitHub deletes it with
    /// their access. Not looked for in a public one.
    pub fork: Option<String>,
    /// The number of their invitation, while they have not said yes.
    pub invitation: Option<u64>,
    /// True when nobody but the signed-in account could write there without
    /// them. github::pr::merge can merge in such a repository without a question.
    pub nobody_else_writes: bool,
}

/// What gives somebody access besides the repository itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub role: String,
    /// `organization`, `team` or `enterprise_team`.
    pub through: String,
    /// The login of the organization, or `organization/team`.
    pub name: Option<String>,
}

impl Place {
    /// The name with the server before it, when that is not github.com.
    pub(super) fn full(&self) -> String {
        match &self.host {
            Some(host) => format!("{host}/{}", self.name),
            None => self.name.clone(),
        }
    }

    pub(super) fn owner(&self) -> &str {
        self.name.split('/').next().unwrap_or_default()
    }
}

/// Why `place` is not where the repository of a call is.
pub(super) fn wrong_place(repo: &Repo, place: &Place) -> Option<Wrong> {
    let (host, owner, name) = repo.parts();
    if !place.name.eq_ignore_ascii_case(&format!("{owner}/{name}")) {
        let why = "`now` is about another repository, or this one has another name by now: name it as GitHub does.";
        return Some(("other_name", why.into()));
    }
    // Without one it is on gh's own server, and `now` says which that is.
    let host = host.map(str::to_ascii_lowercase);
    let named = host.map(|host| (host != "github.com").then_some(host));
    if named.is_some_and(|named| named != place.host) {
        let why = "`now` is about a repository on another server.";
        return Some(("other_host", why.into()));
    }
    None
}

/// Whether what a line says of the place is what the read answers, so that nothing
/// in it passes for something else.
pub(super) fn is_as_read(place: &Place) -> bool {
    let is_host = |text: &str| text != "github.com" && text.split(':').all(is_name);
    is_name(&place.signed_in_as)
        && place.host.as_deref().is_none_or(is_host)
        && ["public", "private", "internal"].contains(&place.visibility.as_str())
}

/// A role as a person reads it.
fn role_word(role: &str) -> String {
    match role {
        "read" => "Read".into(),
        "triage" => "Triage".into(),
        "moderate" => "Moderate".into(),
        "write" => "Write".into(),
        "maintain" => "Maintain".into(),
        "admin" => "Admin".into(),
        other => whole(other),
    }
}

/// What each role adds to the one before it, by GitHub's own list of them.
const ALLOWS: [(usize, &str); 6] = [
    (0, "read it"),
    (1, "manage its issues"),
    (2, "edit others' issues and comments"),
    (3, "change its code or use its secrets"),
    (4, "push to protected branches, set up Pages and merging"),
    (5, "let others in, change its settings or delete it"),
];

// ---- the read ----

pub(crate) const PEOPLE_QUERY: &str =
    "query($owner: String!, $name: String!, $login: String, $after: String) {
  viewer { login }
  r0: repository(owner: $owner, name: $name) {
    databaseId nameWithOwner url visibility viewerPermission
    owner { __typename login }
    collaborators(first: 100, after: $after, affiliation: ALL, login: $login) {
      pageInfo { hasNextPage endCursor }
      edges {
        permission
        permissionSources {
          permission roleName
          source {
            __typename
            ... on Organization { login }
            ... on Team { slug organization { login } }
          }
        }
        node { databaseId login }
      }
    }
  }
}";

pub(crate) const FORKS_QUERY: &str = "query($owner: String!, $name: String!, $after: String) {
  r0: repository(owner: $owner, name: $name) {
    forks(first: 100, after: $after, ownerAffiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) {
      totalCount
      pageInfo { hasNextPage endCursor }
      nodes { nameWithOwner owner { login } }
    }
  }
}";

/// Who somebody is, and whether the asking account sees the members of the owner.
pub(crate) const PERSON_QUERY: &str = "query($owner: String!, $login: String!) {
  r1: user(login: $login) { databaseId login name }
  r2: repositoryOwner(login: $owner) { ... on Organization { viewerIsAMember } }
}";

pub(super) fn cannot_tell(why: &str) -> Error {
    failure(CANNOT_TELL, format!("GitHub's answer is not whole: {why}"))
}

/// GitHub's own roles, each with all that the one before it may, as far as a
/// line here says it.
const ROLES: [&str; 6] = ["read", "triage", "moderate", "write", "maintain", "admin"];

/// One name for each of GitHub's own roles, whichever of its answers it is from.
/// A name that an organization made stays as it is.
fn role_name(said: &str) -> String {
    let small = said.to_ascii_lowercase();
    match small.as_str() {
        "pull" => "read".into(),
        "push" => "write".into(),
        "triage_plus" => "moderate".into(),
        own if ROLES.contains(&own) => small,
        _ => said.into(),
    }
}

/// Whether an organization gave a role a name that means one of GitHub's own in
/// some answer. Nobody could tell which of the two a line is about.
fn is_mistakable(role_name: &str) -> bool {
    let small = role_name.trim().to_ascii_lowercase();
    ["pull", "push", "triage_plus", "none"].contains(&small.as_str())
        || (ROLES.contains(&small.as_str()) && role_name != role_name.trim())
}

/// How much a role allows; none for one that an organization made.
fn rank(role: &str) -> Option<usize> {
    ROLES.iter().position(|one| *one == role)
}

/// One that nobody can tell counts as one that may.
fn may_write(role: &str) -> bool {
    rank(role).is_none_or(|rank| rank >= 3)
}

/// The answer to a query about a repository, when all of it came.
pub(super) async fn ask(
    cfg: &Config,
    repo: &gh::Repo,
    query: &str,
    more: Value,
) -> Result<Value, Error> {
    let mut variables = json!({ "owner": repo.owner, "name": repo.name });
    if let (Some(all), Value::Object(more)) = (variables.as_object_mut(), more) {
        all.extend(more);
    }
    let mut answer = graphql(cfg, repo.host.as_deref(), query, variables).await?;
    if let Some((_, problem)) = answer.missing.pop() {
        return Err(failure("not_found", problem.message));
    }
    if let Some(problem) = answer.problems.pop() {
        return Err(cannot_tell(&problem.message));
    }
    Ok(answer.data)
}

/// Where the next page begins; none after the last.
fn next(connection: &Value) -> Result<Option<String>, Error> {
    match &connection["pageInfo"]["hasNextPage"] {
        Value::Bool(false) => Ok(None),
        Value::Bool(true) => match connection["pageInfo"]["endCursor"].as_str() {
            Some(after) => Ok(Some(after.to_string())),
            None => Err(cannot_tell("the next page has no beginning")),
        },
        _ => Err(cannot_tell("it doesn't say whether there is more")),
    }
}

/// The server of an address; `None` in it for github.com. gh's own one can be
/// another, so what the call names doesn't say it.
fn host_of(url: &str) -> Option<Option<String>> {
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    let is_plain = !host.is_empty() && host.split(':').all(is_name);
    let host = host.to_ascii_lowercase();
    is_plain.then(|| (host != "github.com").then_some(host))
}

/// Which repository an answer is about, whatever the account may there.
pub(super) fn place_in(data: &Value) -> Result<Place, Error> {
    let there = &data["r0"];
    let text = |value: &Value| value.as_str().map(str::to_string);
    let place = || {
        Some(Place {
            host: host_of(there["url"].as_str()?)?,
            id: there["databaseId"].as_u64()?,
            name: text(&there["nameWithOwner"])?,
            visibility: text(&there["visibility"])?.to_ascii_lowercase(),
            of_an_organization: match there["owner"]["__typename"].as_str()? {
                "Organization" => true,
                "User" => false,
                _ => return None,
            },
            signed_in_as: text(&data["viewer"]["login"])?,
        })
    };
    place().ok_or_else(|| cannot_tell("which repository that is"))
}

fn place_of(data: &Value) -> Result<Place, Error> {
    let place = place_in(data)?;
    if data["r0"]["viewerPermission"] != "ADMIN" {
        return Err(failure(
            "not_an_admin",
            format!(
                "{} is no admin of {}, and only those see who is invited and take access away",
                place.signed_in_as, place.name
            ),
        ));
    }
    Ok(place)
}

/// Who has access, before anything that one entry doesn't say is known.
fn person_of(edge: &Value, place: &Place) -> Result<Person, Error> {
    let person = &edge["node"];
    let (Some(id), Some(login), Some(all)) = (
        person["databaseId"].as_u64(),
        person["login"].as_str(),
        edge["permission"].as_str(),
    ) else {
        return Err(cannot_tell("who somebody is"));
    };
    let role = role_name(all);
    let mut here = None;
    let mut keeps: Vec<Source> = Vec::new();
    let mut is_clear = true;
    let sources = edge["permissionSources"].as_array();
    for source in sources.into_iter().flatten() {
        let permission = source["permission"].as_str().unwrap_or_default();
        let named = source["roleName"].as_str().filter(|name| !name.is_empty());
        let is_nothing = named.is_none_or(|name| name.eq_ignore_ascii_case("none"));
        if is_nothing && permission == "NONE" {
            continue;
        }
        is_clear &= !named.is_some_and(is_mistakable);
        let role = role_name(named.unwrap_or(permission));
        let of = &source["source"];
        let login = |of: &Value| of["login"].as_str().map(str::to_string);
        let (through, name) = match of["__typename"].as_str() {
            Some("Repository") => {
                is_clear &= here.is_none();
                here = Some(role);
                continue;
            }
            Some("Organization") => ("organization", login(of)),
            Some("Team") => {
                let team = of["slug"].as_str().zip(login(&of["organization"]));
                ("team", team.map(|(team, org)| format!("{org}/{team}")))
            }
            Some("EnterpriseTeam") => ("enterprise_team", None),
            _ => return Err(cannot_tell("what gives somebody access")),
        };
        keeps.push(Source {
            role,
            through: through.into(),
            name,
        });
    }
    keeps.sort();
    // One without a name may be another one of the same role.
    keeps.dedup_by(|one, other| one == other && one.name.is_some());
    // In a person's own repository there is nothing else that could give it.
    let is_owner = is_owner(place, login);
    if sources.is_none() && !place.of_an_organization && !is_owner {
        here = Some(role.clone());
    }
    let given = here.iter().chain(keeps.iter().map(|source| &source.role));
    let explained = is_owner || explains(&role, given);
    Ok(Person {
        id,
        login: login.to_string(),
        role,
        sources_known: is_clear && explained,
        here,
        keeps,
        fork: None,
        invitation: None,
        nobody_else_writes: false,
    })
}

/// Whether the roles that were given make up what somebody can do in all: the
/// highest of them is that. Of one that an organization made GitHub doesn't say
/// here how high it is, so with such a one it can't be more than not lower. None of
/// those is an admin: that has to come from a source of its own.
fn explains<'a>(role: &str, given: impl Iterator<Item = &'a String>) -> bool {
    let given: Vec<Option<usize>> = given.map(|one| rank(one)).collect();
    let highest = given.iter().flatten().max();
    let all = rank(role);
    if role == "admin" {
        return highest == all.as_ref();
    }
    if given.contains(&None) {
        return all.is_none() || highest <= all.as_ref();
    }
    highest.is_some() && highest == all.as_ref()
}

fn is_owner(place: &Place, login: &str) -> bool {
    !place.of_an_organization && place.owner().eq_ignore_ascii_case(login)
}

/// Who somebody without access is; none when GitHub knows nobody of that name.
async fn outsider(cfg: &Config, place: &Place, login: &str) -> Result<Option<Outsider>, Error> {
    let host = place.host.as_deref();
    let variables = json!({ "owner": place.owner(), "login": login });
    let answer = graphql(cfg, host, PERSON_QUERY, variables).await?;
    let person = &answer.data["r1"];
    if person.is_null() {
        let why = answer.missing.iter().find(|(n, _)| *n == 1);
        return match why.map(|(_, problem)| problem.code.as_str()) {
            Some("not_found") => Ok(None),
            _ => Err(cannot_tell("who that is")),
        };
    }
    let (Some(id), Some(login)) = (person["databaseId"].as_u64(), person["login"].as_str()) else {
        return Err(cannot_tell("who that is"));
    };
    let member = match place.of_an_organization {
        false => Some(false),
        // Others are told only of those who say it in public.
        true if answer.data["r2"]["viewerIsAMember"] != true => None,
        true => Some(is_member(cfg, host, place.owner(), login).await?),
    };
    Ok(Some(Outsider {
        id,
        login: login.to_string(),
        name: person["name"].as_str().map(str::to_string),
        member,
    }))
}

/// GitHub answers this one with nothing but a code.
async fn is_member(
    cfg: &Config,
    host: Option<&str>,
    organization: &str,
    login: &str,
) -> Result<bool, Error> {
    if !(is_name(organization) && is_name(login)) {
        return Err(cannot_tell("who that is"));
    }
    let mut args = gh::args(["api", &format!("orgs/{organization}/members/{login}")]);
    gh::push_host(&mut args, host);
    let out = gh::run(cfg, &args, None).await?;
    match out.exit_code {
        Some(0) => Ok(true),
        _ if out.stderr.contains("(HTTP 404)") => Ok(false),
        _ => Err(gh::classify(&out)),
    }
}

/// The people of a repository, or one of them, and whether there are more.
async fn people_of(
    cfg: &Config,
    repo: &gh::Repo,
    login: Option<&str>,
) -> Result<(Place, Vec<Person>, bool), Error> {
    let mut found = Vec::new();
    let mut after = None;
    let mut first = None;
    for _ in 0..PAGES {
        let more = json!({ "login": login, "after": after });
        let data = ask(cfg, repo, PEOPLE_QUERY, more).await?;
        let place = place_of(&data)?;
        let all = &data["r0"]["collaborators"];
        let edges = all["edges"].as_array();
        for edge in edges.ok_or_else(|| cannot_tell("who has access"))? {
            found.push(person_of(edge, &place)?);
        }
        after = next(all)?;
        first = Some(place);
        if after.is_none() {
            break;
        }
    }
    let place = first.ok_or_else(|| cannot_tell("which repository that is"))?;
    if let Some(login) = login {
        found.retain(|person| person.login.eq_ignore_ascii_case(login));
    }
    Ok((place, found, after.is_some()))
}

/// The open invitations: those of somebody, and how many have only an address.
async fn invited_to(cfg: &Config, repo: &gh::Repo) -> Result<(Vec<Person>, usize), Error> {
    let mut found = Vec::new();
    let mut by_address = 0;
    for page in 1..=PAGES {
        let path = repo.path(&format!("invitations?per_page={EACH}&page={page}"));
        let answer = rest(cfg, repo.host.as_deref(), &path).await?;
        let all = answer.as_array();
        let all = all.ok_or_else(|| cannot_tell("who is invited"))?;
        for one in all {
            let who = &one["invitee"];
            if who.is_null() {
                by_address += 1;
                continue;
            }
            let (Some(number), Some(id), Some(login), Some(role)) = (
                one["id"].as_u64(),
                who["id"].as_u64(),
                who["login"].as_str(),
                one["permissions"].as_str(),
            ) else {
                return Err(cannot_tell("who is invited"));
            };
            found.push(Person {
                id,
                login: login.to_string(),
                role: role_name(role),
                here: None,
                keeps: Vec::new(),
                sources_known: true,
                fork: None,
                invitation: Some(number),
                nobody_else_writes: false,
            });
        }
        if all.len() < EACH {
            return Ok((found, by_address));
        }
    }
    Err(cannot_tell("more than a thousand people are invited"))
}

/// The forks by the login of their owner: all of them, or an error.
async fn forks_of(cfg: &Config, repo: &gh::Repo) -> Result<Vec<(String, String)>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    for _ in 0..PAGES {
        let data = ask(cfg, repo, FORKS_QUERY, json!({ "after": after })).await?;
        let all = &data["r0"]["forks"];
        let nodes = all["nodes"].as_array();
        for fork in nodes.ok_or_else(|| cannot_tell("which forks there are"))? {
            let owner = fork["owner"]["login"].as_str();
            let Some((owner, name)) = owner.zip(fork["nameWithOwner"].as_str()) else {
                return Err(cannot_tell("whose a fork is"));
            };
            found.push((owner.to_string(), name.to_string()));
        }
        after = next(all)?;
        if after.is_none() {
            // One that this account may not see is counted and not shown.
            if all["totalCount"].as_u64() != Some(found.len() as u64) {
                return Err(cannot_tell("there are forks that it doesn't show"));
            }
            return Ok(found);
        }
    }
    Err(cannot_tell("it has more than a thousand forks"))
}

/// Who has access and who is invited, or the same of one person alone.
async fn look_at(cfg: &Config, repo: &Repo, login: Option<&str>) -> Result<ListResponse, Error> {
    let repo = gh::Repo::from(repo);
    // Before who has access: somebody who says yes in between is on one of the
    // two lists.
    let (invited, invited_by_address) = invited_to(cfg, &repo).await?;
    let (place, people, more) = people_of(cfg, &repo, login).await?;

    let mine = is_owner(&place, &place.signed_in_as);
    let everybody = match login {
        Some(_) if mine => people_of(cfg, &repo, None).await?,
        _ => (place.clone(), people.clone(), more),
    };
    let (_, everybody, are_more) = everybody;
    // Whether anybody else could write there without them.
    let is_alone_without = |theirs: &Person| {
        let is_other = |person: &Person| !person.login.eq_ignore_ascii_case(&theirs.login);
        let may = |person: &Person| {
            is_other(person) && !is_owner(&place, &person.login) && may_write(&person.role)
        };
        mine && !are_more
            && invited_by_address == 0
            && !is_owner(&place, &theirs.login)
            && !invited.iter().any(is_other)
            && !everybody.iter().any(may)
    };
    let is_wanted =
        |person: &&Person| login.is_none_or(|login| person.login.eq_ignore_ascii_case(login));
    let found = people.iter().chain(&invited).filter(is_wanted);
    let mut people: Vec<Person> = found
        .map(|person| Person {
            nobody_else_writes: is_alone_without(person),
            ..person.clone()
        })
        .collect();

    if place.visibility != "public" && people.iter().any(|person| person.invitation.is_none()) {
        for (owner, name) in forks_of(cfg, &repo).await? {
            let is_theirs = |person: &&mut Person| {
                person.invitation.is_none() && person.login.eq_ignore_ascii_case(&owner)
            };
            for person in people.iter_mut().filter(is_theirs) {
                person.fork = Some(name.clone());
            }
        }
    }
    let outside = match login {
        Some(login) if people.is_empty() && !more => outsider(cfg, &place, login).await?,
        _ => None,
    };
    Ok(ListResponse {
        place,
        people,
        invited_by_address,
        more,
        outside,
    })
}

// ---- registration ----

/// The read. It calls nothing after it ran, as the reads of a page do.
pub(crate) fn register(iii: &IIIClient, cell: &ConfigCell) {
    let cell = cell.clone();
    iii.register_function(
        LIST_ID,
        RegisterFunction::new_async(move |request: ListRequest| {
            let cell = cell.clone();
            async move {
                let cfg = cell.read().await.clone();
                look_at(
                    &cfg,
                    &request.repo,
                    request.login.as_ref().map(Login::as_str),
                )
                .await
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
    fn the_server_is_read_from_the_address() {
        assert_eq!(host_of("https://github.com/acme/shop"), Some(None));
        let own = Some(Some("ghe.example.com:8443".to_string()));
        assert_eq!(host_of("https://GHE.example.com:8443/acme/shop"), own);
        for odd in [
            "",
            "github.com/acme/shop",
            "http://github.com/a/b",
            "https:///a",
            "https://a b/c",
        ] {
            assert_eq!(host_of(odd), None, "{odd}");
        }
    }

    #[test]
    fn what_gives_somebody_access_is_told_apart() {
        let place = |of_an_organization| Place {
            host: None,
            id: 1,
            name: "acme/shop".into(),
            visibility: "private".into(),
            of_an_organization,
            signed_in_as: "mira".into(),
        };
        let source = |permission: &str, role: Value, of: Value| json!({ "permission": permission, "roleName": role, "source": of });
        let edge = |sources: Value| {
            json!({
                "permission": "MAINTAIN", "permissionSources": sources,
                "node": { "databaseId": 7, "login": "bo-lee" }
            })
        };
        let team =
            json!({ "__typename": "Team", "slug": "ops", "organization": { "login": "acme" } });
        let all = json!([
            source(
                "WRITE",
                json!("maintain"),
                json!({ "__typename": "Repository" })
            ),
            source("READ", json!("triage"), team),
            source(
                "READ",
                json!(null),
                json!({ "__typename": "Organization", "login": "acme" })
            ),
            source(
                "NONE",
                json!(null),
                json!({ "__typename": "Organization", "login": "acme" })
            ),
        ]);
        let person = person_of(&edge(all), &place(true)).unwrap();
        assert_eq!(person.role, "maintain");
        assert_eq!(person.here.as_deref(), Some("maintain"));
        let keeps: Vec<_> = person
            .keeps
            .iter()
            .map(|s| (&*s.role, s.name.as_deref()))
            .collect();
        assert_eq!(
            keeps,
            [("read", Some("acme")), ("triage", Some("acme/ops"))]
        );
        assert!(person.sources_known);

        // The same one twice is one. Two teams of the enterprise have no names.
        let enterprise = || json!({ "__typename": "EnterpriseTeam" });
        let team =
            || json!({ "__typename": "Team", "slug": "ops", "organization": { "login": "acme" } });
        let twice = json!([
            source("WRITE", json!("maintain"), team()),
            source("WRITE", json!("maintain"), team()),
            source("READ", json!("read"), enterprise()),
            source("READ", json!("read"), enterprise()),
        ]);
        let person = person_of(&edge(twice), &place(true)).unwrap();
        let through: Vec<_> = person.keeps.iter().map(|s| &*s.through).collect();
        assert_eq!(through, ["team", "enterprise_team", "enterprise_team"]);

        // What it says doesn't make up the role, or could mean two things.
        let repository = || json!({ "__typename": "Repository" });
        for (sources, wants) in [
            (
                json!([source("WRITE", json!("maintain"), repository())]),
                true,
            ),
            (
                json!([source("ADMIN", json!("Release crew"), repository())]),
                true,
            ),
            (json!([source("READ", json!("read"), repository())]), false),
            (
                json!([source("ADMIN", json!("admin"), repository())]),
                false,
            ),
            (json!([]), false),
            (json!([source("WRITE", json!("Push"), repository())]), false),
            (json!([source("READ", json!("None"), repository())]), false),
            (
                json!([
                    source("WRITE", json!("maintain"), repository()),
                    source("READ", json!("read"), repository())
                ]),
                false,
            ),
        ] {
            let person = person_of(&edge(sources.clone()), &place(true)).unwrap();
            assert_eq!(person.sources_known, wants, "{sources}");
        }

        // A role that an organization made is never all of an admin's.
        let crew = || source("WRITE", json!("Release crew"), repository());
        let organization = json!({ "__typename": "Organization", "login": "acme" });
        for (sources, wants) in [
            (json!([crew()]), false),
            (
                json!([crew(), source("ADMIN", json!("admin"), organization)]),
                true,
            ),
        ] {
            let mut edge = edge(sources.clone());
            edge["permission"] = json!("ADMIN");
            let person = person_of(&edge, &place(true)).unwrap();
            assert_eq!(person.sources_known, wants, "{sources}");
        }

        // GitHub keeps the sources back.
        let person = person_of(&edge(json!(null)), &place(true)).unwrap();
        assert!(person.here.is_none() && !person.sources_known);
        let person = person_of(&edge(json!(null)), &place(false)).unwrap();
        assert_eq!(person.here.as_deref(), Some("maintain"));

        let new = json!([source(
            "READ",
            json!(null),
            json!({ "__typename": "Something" })
        )]);
        assert!(person_of(&edge(new), &place(true)).is_err());
        let nobody = json!({ "permission": "READ", "node": null });
        assert!(person_of(&nobody, &place(true)).is_err());
    }
}
