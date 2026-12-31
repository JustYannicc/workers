//! Taking somebody's access to a repository away, or an invitation: what a person
//! reads of it, and what is done after their yes.

use iii_person_approval::{Approved, Asks, Mark, Wrong};
use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    ALLOWS, CANNOT_TELL, Person, Place, Source, cannot_tell, is_as_read, is_owner, look_at, rank,
    role_word, wrong_place,
};
use crate::functions::asks::{AsksHere, Here, unknown};
use crate::functions::rules::LINE;
use crate::reads::gh::failure;
use crate::repo::{Login, Repo, is_name};

pub const REMOVE_ID: &str = "github::collaborator::remove";
pub const REMOVE_DESC: &str = "Take somebody's access to a repository away, or take back an invitation that is still open. Your person is asked about each call and sees all of it; it runs once, and only while GitHub says the same as `now`. Read github::collaborator::list first and copy `place` and that person's entry into `now`. What a team or the organization gives them stays. In a private repository GitHub deletes their fork of it. Refused for the signed-in account itself and for the owner.";

/// What is to be done.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveRequest {
    /// Target repository, "owner/name", by the name it has now.
    pub repo: Repo,
    /// Whose access goes.
    pub login: Login,
}

/// What is so, as github::collaborator::list answers it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveNow {
    /// `place` of the answer.
    pub place: Place,
    /// Their entry of `people`.
    pub person: Person,
}

/// `github::collaborator::remove` response.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Removed {
    /// The server, when that is not github.com.
    pub host: Option<String>,
    /// `owner/name`.
    pub repo: String,
    pub login: String,
    /// True when an invitation was taken back, false when access was taken away.
    pub was_invited: bool,
    /// What still gives them access.
    pub keeps: Vec<Source>,
}

pub(crate) struct Remove;

impl AsksHere for Remove {
    const DESC: &'static str = REMOVE_DESC;

    fn repo(act: &RemoveRequest) -> &Repo {
        &act.repo
    }
}

impl Asks for Remove {
    const ID: &'static str = REMOVE_ID;
    const MARK: Mark = Mark::Sends;
    const SERVICE: &'static str = "GitHub";
    type With = Here;
    type Act = RemoveRequest;
    type Now = RemoveNow;
    type Done = Removed;

    fn wrong(act: &RemoveRequest, now: &RemoveNow) -> Option<Wrong> {
        let (place, person) = (&now.place, &now.person);
        let wrong = |code, why: String| Some((code, why));
        if let Some(wrong) = wrong_place(&act.repo, place) {
            return Some(wrong);
        }
        if !person.login.eq_ignore_ascii_case(act.login.as_str()) {
            return wrong("other_person", "`now` is about somebody else.".into());
        }
        if !are_names(now) {
            return wrong(
                "not_as_read",
                "`now` is not what github::collaborator::list answers.".into(),
            );
        }
        if person.login.eq_ignore_ascii_case(&place.signed_in_as) {
            return wrong(
                "own_account",
                "That is the signed-in account itself, which could not undo it. Your person can leave the repository on GitHub's page.".into(),
            );
        }
        if is_owner(place, &person.login) {
            return wrong(
                "is_the_owner",
                "It is theirs, so nobody can take it from them.".into(),
            );
        }
        if !person.sources_known {
            return wrong(
                CANNOT_TELL,
                "GitHub does not say what gives them access, so nobody can tell what would stay."
                    .into(),
            );
        }
        if person.invitation.is_none() && person.here.is_none() {
            return wrong(
                "not_from_here",
                format!(
                    "The repository itself gives them nothing: they have {}. That is where it has to be taken away.",
                    stays(&person.keeps).join(", ")
                ),
            );
        }
        None
    }

    fn line(_: &RemoveRequest, now: &RemoveNow) -> Option<String> {
        let mut forms = lines(now).into_iter();
        forms.find(|line| line.chars().count() <= LINE)
    }

    async fn look(here: &Here, act: &RemoveRequest) -> Result<RemoveNow, Error> {
        let login = act.login.as_str();
        let cfg = here.to_read().await?;
        let seen = look_at(cfg, &act.repo, Some(login)).await?;
        let mut people = seen.people.into_iter();
        match (people.next(), people.next()) {
            (Some(person), None) => Ok(RemoveNow {
                place: seen.place,
                person,
            }),
            (None, _) => Err(failure(
                "not_there",
                "Nothing was changed. They have no access and no invitation.",
            )),
            _ => Err(cannot_tell("they have access and an invitation")),
        }
    }

    async fn act(here: &Here, approved: Approved<'_, Self>) -> Result<Removed, Error> {
        // `here` is about the repository of the call.
        let (RemoveRequest { repo: _, login }, now, yes) = approved.into_parts();
        let what = match now.person.invitation {
            Some(number) => format!("invitations/{number}"),
            None => format!("collaborators/{}", login.as_str()),
        };
        let answered = here.change(yes, "DELETE", &what, None).await?;
        // What GitHub answers when it took it away. Nothing else says that it did.
        if answered.status != Some(204) {
            return Err(unknown());
        }
        Ok(Removed {
            host: now.place.host.clone(),
            repo: now.place.name.clone(),
            login: now.person.login.clone(),
            was_invited: now.person.invitation.is_some(),
            keeps: now.person.keeps.clone(),
        })
    }
}

/// Whether each text of `now` that the line has is a name, so that nothing in it
/// passes for something else.
fn are_names(now: &RemoveNow) -> bool {
    let is_path = |text: &str| text.split('/').count() == 2 && text.split('/').all(is_name);
    let person = &now.person;
    is_as_read(&now.place)
        && person.fork.as_deref().is_none_or(is_path)
        && person.keeps.iter().all(|source| {
            let name = source.name.as_deref();
            match source.through.as_str() {
                "organization" => name.is_some_and(is_name),
                "team" => name.is_some_and(is_path),
                "enterprise_team" => name.is_none(),
                _ => false,
            }
        })
}

/// Where one of them comes from.
fn from(source: &Source) -> String {
    match (source.through.as_str(), &source.name) {
        ("organization", Some(name)) => format!("the organization {name}"),
        ("team", Some(name)) => format!("the team {name}"),
        _ => "a team of the enterprise".into(),
    }
}

/// What stays, each role with the source that gives it, the weightiest first.
fn stays(keeps: &[Source]) -> Vec<String> {
    let one = |source: &&Source| format!("{} through {}", role_word(&source.role), from(source));
    weightiest_first(keeps).iter().map(one).collect()
}

/// GitHub's own roles by how much they allow, Admin before all else. Then those that
/// an organization made, of which nobody here can tell it.
fn weightiest_first(keeps: &[Source]) -> Vec<&Source> {
    let mut keeps: Vec<&Source> = keeps.iter().collect();
    keeps.sort_by_key(|source| std::cmp::Reverse(rank(&source.role)));
    keeps
}

/// How many of the sources a form doesn't name.
fn and_more(left_out: usize) -> String {
    match left_out {
        0 => String::new(),
        more => format!(" and {more} more"),
    }
}

/// What becomes of what they can do. It says that nothing changes only where the
/// same role stays: a higher one doesn't have all of a lower one at GitHub.
fn lost(now: &RemoveNow, here: &str) -> String {
    let keeps = &now.person.keeps;
    if keeps.iter().any(|source| source.role == "admin") {
        return "They can still do everything there".into();
    }
    if keeps.iter().any(|source| source.role == here) {
        return "What they can do there stays the same".into();
    }
    let kept: Vec<Option<usize>> = keeps.iter().map(|source| rank(&source.role)).collect();
    let (Some(had), false) = (rank(here), kept.contains(&None)) else {
        return "Can no longer: what only that role allows".into();
    };
    let kept = kept.into_iter().flatten().max();
    let is_gone = |rank: usize| rank <= had && kept.is_none_or(|kept| rank > kept);
    // Whether they still read one that isn't private is said beside it.
    let gone: Vec<&str> = ALLOWS
        .iter()
        .filter(|(rank, _)| is_gone(*rank))
        .filter(|(rank, _)| *rank > 0 || now.place.visibility == "private")
        .map(|(_, what)| *what)
        .collect();
    match (gone.is_empty(), kept) {
        (false, _) => format!("Can no longer: {}", gone.join(", ")),
        (true, Some(_)) => "They can do there what the role that stays allows".into(),
        (true, None) => String::new(),
    }
}

/// The same where there is no room for all of it: what weighs most of what they lose.
/// None where something stays, which says more.
fn lost_in_short(now: &RemoveNow, here: &str) -> Option<&'static str> {
    if !now.person.keeps.is_empty() {
        return None;
    }
    match here {
        "triage" => Some("Can no longer: manage its issues"),
        "moderate" => Some("Can no longer: manage issues and comments"),
        "write" => Some("Can no longer: change its code, use its secrets"),
        "maintain" => Some(
            "Can no longer: push even to protected branches, set up Pages and merging, use its secrets",
        ),
        "admin" => Some("They could do everything there"),
        "read" if now.place.visibility == "private" => Some("Can no longer: read it"),
        _ => None,
    }
}

/// What the line says of their fork, in full and in short, with a verb of its own:
/// it stands behind what stays. GitHub deletes a fork with the last access to a
/// private repository. Of the rest its pages don't say it.
fn fork(now: &RemoveNow) -> (String, &'static str) {
    let is_sure = now.place.visibility == "private" && now.person.keeps.is_empty();
    match &now.person.fork {
        Some(fork) if is_sure => (
            format!("Their fork {fork} is deleted, copies on their computer stay"),
            "; their fork goes",
        ),
        Some(fork) => (
            format!("Their fork {fork} may be deleted"),
            "; their fork may go",
        ),
        None => (String::new(), ""),
    }
}

/// The ways to say it, the fullest first. Whom, where, and whether they lose all
/// access are in each of them; without room for that there is none.
fn lines(now: &RemoveNow) -> Vec<String> {
    let (place, person) = (&now.place, &now.person);
    let who = format!("@{}", person.login);
    let repo = place.full();
    let (merges, merges_too) = if person.nobody_else_writes {
        (
            "Nobody else can write there then, so agents may merge without asking",
            "; agents may merge unasked",
        )
    } else {
        ("", "")
    };
    let (fork, fork_too) = fork(now);
    let said = |parts: &[&str]| {
        let parts: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|part| !part.is_empty())
            .collect();
        format!("GitHub: {}", parts.join(". "))
    };
    let me = format!("As @{}", place.signed_in_as);
    let Some(here) = &person.here else {
        let role = role_word(&person.role);
        let goes = format!("{who} is no longer invited to {repo} with the role {role}");
        return vec![
            said(&[&goes, "They can't say yes to it any more", merges, &me]),
            said(&[&format!(
                "{who} is no longer invited to {repo} as {role}{merges_too}"
            )]),
            said(&[&format!("{who} is no longer invited to {repo}{merges_too}")]),
        ];
    };
    let role = role_word(here);
    let lost = lost(now, here);
    let stays = stays(&person.keeps);
    let [full, middle, short] = match (stays.first(), place.visibility.as_str()) {
        (Some(first), _) => {
            let best = role_word(&weightiest_first(&person.keeps)[0].role);
            let more = and_more(stays.len() - 1);
            [
                format!(
                    "{who} loses the role {role} in {repo}, keeps {}",
                    stays.join(", ")
                ),
                format!("{who} loses the role {role} in {repo}, keeps {first}{more}"),
                format!("{who} loses {role} in {repo}, keeps {best}{more}"),
            ]
        }
        (None, "private") => [
            format!("{who} loses all access to {repo}, where they have the role {role}"),
            format!("{who} loses all access to {repo} (was {role})"),
            format!("{who} loses all access to {repo}"),
        ],
        (None, "public") => [
            format!("{who} loses the role {role} in {repo}, which everybody can still read"),
            format!("{who} loses the role {role} in {repo}, still public"),
            format!("{who} loses {role} in {repo}, still public"),
        ],
        (None, _) => [
            format!(
                "{who} loses the role {role} in {repo}, and maybe all access: GitHub doesn't say whether they still read an internal one"
            ),
            format!("{who} loses the role {role} in {repo} and maybe all access"),
            format!("{who} loses {role} in {repo} and maybe all access"),
        ],
    };
    let with = |lost: &str| {
        let end = format!("{fork_too}{merges_too}");
        match lost {
            "" => said(&[&format!("{middle}{end}")]),
            _ => said(&[&middle, &format!("{lost}{end}")]),
        }
    };
    let mut forms = vec![said(&[&full, &lost, &fork, merges, &me]), with(&lost)];
    forms.extend(lost_in_short(now, here).map(with));
    forms.push(with(""));
    forms.push(said(&[&format!("{short}{fork_too}{merges_too}")]));
    forms
}

#[cfg(test)]
mod tests {
    use iii_person_approval::testing::unshown;
    use serde_json::{Value, json};

    use super::*;

    fn call(visibility: &str, more: Value) -> Value {
        let mut person = json!({
            "id": 7, "login": "bo-lee", "role": "write", "here": "write", "keeps": [],
            "sources_known": true, "fork": null, "invitation": null, "nobody_else_writes": false
        });
        let all = person.as_object_mut().unwrap();
        all.extend(more.as_object().unwrap().clone());
        let place = json!({
            "host": null, "id": 1, "name": "acme/shop", "visibility": visibility,
            "of_an_organization": true, "signed_in_as": "mira"
        });
        json!({
            "repo": "acme/shop", "login": "bo-lee",
            "now": { "place": place, "person": person }
        })
    }

    fn read(call: &Value) -> (RemoveRequest, RemoveNow) {
        let act = json!({ "repo": call["repo"], "login": call["login"] });
        let act = serde_json::from_value(act).unwrap();
        (act, serde_json::from_value(call["now"].clone()).unwrap())
    }

    fn line(call: &Value) -> String {
        let (act, now) = read(call);
        assert_eq!(Remove::wrong(&act, &now), None);
        Remove::line(&act, &now).unwrap()
    }

    fn source(role: &str, through: &str, name: &str) -> Value {
        json!({ "role": role, "through": through, "name": name })
    }

    #[test]
    fn a_person_reads_who_what_and_what_comes_of_it() {
        let design = |role: &str| source(role, "team", "acme/design");
        let everybody = |role: &str| source(role, "organization", "acme");
        for (visibility, more, says) in [
            (
                "private",
                json!({}),
                "@bo-lee loses all access to acme/shop, where they have the role Write. Can no longer: read it, manage its issues, edit others' issues and comments, change its code or use its secrets",
            ),
            (
                "private",
                json!({ "fork": "bo-lee/shop", "here": "read", "role": "read" }),
                "@bo-lee loses all access to acme/shop, where they have the role Read. Can no longer: read it. Their fork bo-lee/shop is deleted, copies on their computer stay",
            ),
            (
                "public",
                json!({}),
                "@bo-lee loses the role Write in acme/shop, which everybody can still read. Can no longer: manage its issues, edit others' issues and comments, change its code or use its secrets",
            ),
            (
                "public",
                json!({ "here": "read", "role": "read" }),
                "@bo-lee loses the role Read in acme/shop, which everybody can still read",
            ),
            (
                "internal",
                json!({ "fork": "bo-lee/shop", "here": "read", "role": "read" }),
                "@bo-lee loses the role Read in acme/shop, and maybe all access: GitHub doesn't say whether they still read an internal one. Their fork bo-lee/shop may be deleted",
            ),
            (
                "private",
                json!({ "keeps": [design("read")] }),
                "@bo-lee loses the role Write in acme/shop, keeps Read through the team acme/design. Can no longer: manage its issues, edit others' issues and comments, change its code or use its secrets",
            ),
            // The same role stays, and only then nothing changes.
            (
                "private",
                json!({ "keeps": [design("write"), everybody("read")] }),
                "@bo-lee loses the role Write in acme/shop, keeps Write through the team acme/design, Read through the organization acme. What they can do there stays the same",
            ),
            (
                "private",
                json!({ "here": "moderate", "role": "moderate", "keeps": [design("triage")] }),
                "@bo-lee loses the role Moderate in acme/shop, keeps Triage through the team acme/design. Can no longer: edit others' issues and comments",
            ),
            (
                "private",
                json!({ "here": "triage", "keeps": [everybody("write")] }),
                "@bo-lee loses the role Triage in acme/shop, keeps Write through the organization acme. They can do there what the role that stays allows",
            ),
            (
                "private",
                json!({ "keeps": [everybody("read"), design("Release crew")] }),
                "@bo-lee loses the role Write in acme/shop, keeps Read through the organization acme, \"Release crew\" through the team acme/design. Can no longer: what only that role allows",
            ),
            (
                "private",
                json!({ "role": "admin", "keeps": [design("Release crew"), everybody("admin")] }),
                "@bo-lee loses the role Write in acme/shop, keeps Admin through the organization acme, \"Release crew\" through the team acme/design. They can still do everything there",
            ),
            (
                "private",
                json!({ "nobody_else_writes": true, "here": "read", "role": "read" }),
                "@bo-lee loses all access to acme/shop, where they have the role Read. Can no longer: read it. Nobody else can write there then, so agents may merge without asking",
            ),
            (
                "private",
                json!({ "here": null, "invitation": 5, "role": "admin" }),
                "@bo-lee is no longer invited to acme/shop with the role Admin. They can't say yes to it any more",
            ),
        ] {
            let says = format!("GitHub: {says}. As @mira");
            assert_eq!(line(&call(visibility, more)), says);
        }
    }

    /// Names that are only long: the role stays in the line, and what weighs most of
    /// what goes with it.
    #[test]
    fn ordinary_names_leave_room_for_the_role() {
        for (role, says) in [
            (
                "read",
                "loses all access to northwind-labs/customer-portal-api, where they have the role Read. Can no longer: read it. As @alexandra-dev",
            ),
            (
                "moderate",
                "loses all access to northwind-labs/customer-portal-api, where they have the role Moderate. Can no longer: read it, manage its issues, edit others' issues and comments. As @alexandra-dev",
            ),
            (
                "write",
                "loses all access to northwind-labs/customer-portal-api, where they have the role Write. Can no longer: read it, manage its issues, edit others' issues and comments, change its code or use its secrets. As @alexandra-dev",
            ),
            (
                "maintain",
                "loses all access to northwind-labs/customer-portal-api (was Maintain). Can no longer: push even to protected branches, set up Pages and merging, use its secrets",
            ),
            (
                "admin",
                "loses all access to northwind-labs/customer-portal-api (was Admin). They could do everything there",
            ),
        ] {
            let mut call = call("private", json!({ "here": role, "role": role }));
            let name = json!("northwind-labs/customer-portal-api");
            (call["repo"], call["now"]["place"]["name"]) = (name.clone(), name);
            call["now"]["place"]["signed_in_as"] = json!("alexandra-dev");
            let login = json!("christopher-j");
            (call["login"], call["now"]["person"]["login"]) = (login.clone(), login);
            assert_eq!(line(&call), format!("GitHub: @christopher-j {says}"));
        }
        // In a public one everybody can still read it, whatever goes.
        for role in ["triage", "moderate", "write", "maintain", "admin"] {
            let more = json!({ "here": role, "role": role });
            let (_, now) = read(&call("public", more));
            for form in lines(&now) {
                assert!(form.contains(&role_word(role)), "{form}");
                assert!(!form.contains(": read it"), "{form}");
            }
        }
    }

    /// Whichever form fits: what stays is named or counted, the highest of GitHub's own
    /// roles first, and a fork is never among it.
    #[test]
    fn no_form_leaves_out_what_stays() {
        let roles = [
            "read",
            "triage",
            "moderate",
            "write",
            "maintain",
            "admin",
            "Release crew",
        ];
        let from = [
            ("organization", "acme"),
            ("team", "acme/design"),
            ("team", "acme/ops"),
        ];
        // Each source gives nothing or one of the roles.
        let mut all: Vec<Vec<Value>> = vec![Vec::new()];
        for (through, name) in from {
            for given in all.clone() {
                all.extend(roles.iter().map(|role| {
                    let mut given = given.clone();
                    given.push(source(role, through, name));
                    given
                }));
            }
        }
        assert_eq!(all.len(), 8 * 8 * 8);
        for (here, keeps) in roles
            .iter()
            .flat_map(|here| all.iter().map(move |keeps| (here, keeps)))
            .filter(|(_, keeps)| !keeps.is_empty())
        {
            let is_admin = keeps.iter().any(|source| source["role"] == "admin");
            let own = keeps.iter().filter_map(|source| {
                let role = source["role"].as_str().unwrap();
                rank(role).map(|rank| (rank, role))
            });
            let highest = role_word(own.max().map_or("Release crew", |(_, role)| role));
            for (visibility, fork) in [
                ("private", json!("bo-lee/shop")),
                ("private", json!(null)),
                ("internal", json!("bo-lee/shop")),
                ("public", json!(null)),
            ] {
                let more = json!({ "here": here, "keeps": keeps, "fork": fork });
                let (_, now) = read(&call(visibility, more));
                let forms = lines(&now);
                assert_eq!(forms.len(), 4);
                for line in &forms {
                    let (_, stays) = line.split_once(", keeps ").expect("what stays");
                    let stays = stays.split(". ").next().unwrap();
                    let (named, more): (&str, usize) = match stays.split_once(" and ") {
                        Some((named, more)) => {
                            let more = more.split_once(" more").expect("how many");
                            (named, more.0.parse().unwrap())
                        }
                        None => (stays, 0),
                    };
                    // The shortest form has the role alone.
                    let named_ones = named.matches(" through ").count().max(1);
                    assert_eq!(named_ones + more, keeps.len(), "{keeps:?}: {line}");
                    assert!(named.starts_with(&highest), "{keeps:?}: {line}");
                    assert_eq!(line.contains("fork"), !fork.is_null(), "{line}");
                    if !fork.is_null() {
                        let full = ". Their fork bo-lee/shop may be deleted";
                        assert!(
                            line.contains(full) || line.contains("; their fork may go"),
                            "{line}"
                        );
                    }
                }
                for line in &forms[..2] {
                    let says = line.contains("can still do everything there");
                    assert_eq!(says, is_admin, "{keeps:?}: {line}");
                }
            }
        }
    }

    /// A line without all that a person has to know is none.
    #[test]
    fn what_matters_most_is_in_every_form() {
        let nothing = json!([]);
        let team = json!([source("maintain", "team", "acme/ops")]);
        for (visibility, keeps, always) in [
            ("private", &nothing, "loses all access"),
            ("internal", &nothing, "and maybe all access"),
            ("public", &nothing, "public"),
            ("private", &team, "keeps Maintain"),
        ] {
            for host in [Value::Null, json!("ghe.example.com")] {
                let more = json!({ "fork": "bo-lee/shop", "keeps": keeps, "here": "admin", "role": "admin" });
                let mut call = call(visibility, more);
                call["now"]["place"]["host"] = host.clone();
                let (_, now) = read(&call);
                let place = match host.as_str() {
                    Some(host) => format!(" {host}/acme/shop"),
                    None => " acme/shop".into(),
                };
                let full = &lines(&now)[0];
                assert!(full.contains(always) || visibility == "public", "{full}");
                for line in lines(&now) {
                    assert!(line.contains("@bo-lee") && line.contains(&place), "{line}");
                    let goes = match (visibility, keeps == &nothing) {
                        ("private", true) => [" is deleted", "; their fork goes"],
                        _ => [" may be deleted", "; their fork may go"],
                    };
                    assert!(goes.iter().any(|goes| line.contains(goes)), "{line}");
                    let still_read = line.contains("everybody can still read");
                    assert!(line.contains(always) || still_read, "{line}");
                }
            }
        }
    }

    #[test]
    fn the_longest_names_still_have_a_line() {
        let (owner, name, who) = ("o".repeat(39), "r".repeat(100), "w".repeat(39));
        let repo = format!("{owner}/{name}");
        let team = json!([source(
            "maintain",
            "team",
            &format!("{owner}/{}", "t".repeat(60))
        )]);
        let fork = format!("{who}/{name}");
        for (visibility, more) in [
            (
                "private",
                json!({ "fork": fork, "nobody_else_writes": true, "here": "maintain", "role": "maintain" }),
            ),
            (
                "public",
                json!({ "nobody_else_writes": true, "here": "maintain", "role": "maintain" }),
            ),
            (
                "internal",
                json!({ "fork": fork, "here": "maintain", "role": "maintain" }),
            ),
            (
                "private",
                json!({ "fork": fork, "keeps": team, "here": "moderate", "role": "maintain" }),
            ),
            (
                "private",
                json!({ "here": null, "invitation": 5, "role": "maintain", "nobody_else_writes": true }),
            ),
        ] {
            let mut call = call(visibility, more.clone());
            call["repo"] = json!(repo);
            call["login"] = json!(who);
            call["now"]["place"]["name"] = json!(repo);
            call["now"]["person"]["login"] = json!(who);
            let line = line(&call);
            assert!(line.chars().count() <= LINE, "{line}");
            assert!(line.contains(&repo) && line.contains(&who), "{line}");
            assert_eq!(line.contains("fork"), !more["fork"].is_null(), "{line}");
            assert_eq!(
                line.contains("agents may merge"),
                more["nobody_else_writes"] == true,
                "{line}"
            );
            // With a server beside them there is no room, and so no line.
            call["now"]["place"]["host"] = json!("github.a-company-with-a-long-name.example");
            let (act, now) = read(&call);
            assert_eq!(Remove::line(&act, &now), None);
        }
    }

    /// A part of a call that a person doesn't read has a reason here.
    #[test]
    fn each_part_of_a_call_is_in_the_line_or_has_a_reason() {
        let design = |role: &str, through: &str, name: &str| json!({ "keeps": [source(role, through, name)], "fork": "bo-lee/shop" });
        let plain = call("private", design("read", "team", "acme/design"));
        let with = |of: &str, name: &str, value: Value| {
            let mut call = plain.clone();
            call["now"][of][name] = value;
            call
        };
        let mut other_repo = with("place", "name", json!("acme/store"));
        other_repo["repo"] = json!("acme/store");
        let mut other_person = with("person", "login", json!("cy"));
        other_person["login"] = json!("cy");
        let samples = [
            other_repo,
            other_person,
            with("place", "host", json!("ghe.example.com")),
            with("place", "signed_in_as", json!("nora")),
            with("person", "here", json!("admin")),
            with("person", "fork", json!("bo-lee/shop-2")),
            with("person", "nobody_else_writes", json!(true)),
            with("person", "keeps", json!([])),
            with(
                "person",
                "keeps",
                json!([source("triage", "team", "acme/design")]),
            ),
            with(
                "person",
                "keeps",
                json!([source("read", "team", "acme/ops")]),
            ),
        ];
        // `visibility` says something only where all access goes.
        let bare = call("private", json!({}));
        let samples_of_bare = [call("internal", json!({}))];
        let held = [
            ("now.place.name", "is `repo`, or the call is refused"),
            ("now.person.login", "is `login`, or the call is refused"),
            (
                "now.place.id",
                "a number says nothing to a person; it is compared",
            ),
            (
                "now.place.of_an_organization",
                "is compared; whose it is stands in the name",
            ),
            (
                "now.place.visibility",
                "is in the line where all access goes, below",
            ),
            (
                "now.person.id",
                "a number says nothing to a person; it is compared",
            ),
            (
                "now.person.role",
                "is what the sources give together, and those are in the line; for an invitation it is in the line, below",
            ),
            ("now.person.sources_known", "a call without them is refused"),
            (
                "now.person.invitation",
                "whether there is one is in the line; its number is compared",
            ),
            (
                "now.person.keeps[].through",
                "goes with `name`: a team has two parts, an organization one",
            ),
        ];
        assert_eq!(unshown::<Remove>(&plain, &samples, &held), [""; 0]);
        for sample in &samples_of_bare {
            assert_ne!(line(sample), line(&bare));
        }
        let invited = |role: &str| {
            call(
                "private",
                json!({ "here": null, "invitation": 5, "role": role }),
            )
        };
        assert_ne!(line(&invited("read")), line(&invited("admin")));
        assert_ne!(line(&invited("write")), line(&bare));
    }

    #[test]
    fn some_calls_are_refused_whatever_a_person_says() {
        let of = |call: &Value| {
            let (act, now) = read(call);
            Remove::wrong(&act, &now).map(|(code, _)| code)
        };
        let with = |of: &str, name: &str, value: Value| {
            let mut call = call("private", json!({}));
            call["now"][of][name] = value;
            call
        };
        let good = call("private", json!({}));
        assert_eq!(of(&good), None);
        let mut big = good.clone();
        big["repo"] = json!("ACME/Shop");
        big["login"] = json!("Bo-Lee");
        assert_eq!(of(&big), None);
        // gh's own server can be any.
        assert_eq!(of(&with("place", "host", json!("ghe.example.com"))), None);
        for (call, code) in [
            (with("place", "name", json!("acme/store")), "other_name"),
            (with("person", "login", json!("bo-leee")), "other_person"),
            (with("person", "here", json!(null)), "not_from_here"),
            (with("person", "sources_known", json!(false)), CANNOT_TELL),
            (with("person", "fork", json!("x. As @mira")), "not_as_read"),
            (
                with("person", "keeps", json!([source("read", "team", "a, b")])),
                "not_as_read",
            ),
            (
                with("person", "keeps", json!([source("read", "luck", "acme")])),
                "not_as_read",
            ),
            (with("place", "host", json!("github.com")), "not_as_read"),
            (with("place", "host", json!("a b")), "not_as_read"),
            (with("place", "visibility", json!("open")), "not_as_read"),
            (
                with("place", "signed_in_as", json!("BO-LEE")),
                "own_account",
            ),
            (
                with("place", "signed_in_as", json!("mira. Nothing else")),
                "not_as_read",
            ),
        ] {
            assert_eq!(of(&call), Some(code), "{call}");
        }
        let mut theirs = with("place", "of_an_organization", json!(false));
        theirs["repo"] = json!("bo-lee/shop");
        theirs["now"]["place"]["name"] = json!("bo-lee/shop");
        assert_eq!(of(&theirs), Some("is_the_owner"));
    }

    #[test]
    fn a_server_that_is_named_is_the_one_that_was_read() {
        crate::repo::allow_hosts(&["ghe.example.com".to_string()]);
        for (named, read_at, wants) in [
            ("ghe.example.com/acme/shop", json!("ghe.example.com"), None),
            ("GHE.example.com/acme/shop", json!("ghe.example.com"), None),
            ("ghe.example.com/acme/shop", json!(null), Some("other_host")),
            (
                "ghe.example.com/acme/shop",
                json!("other.example.com"),
                Some("other_host"),
            ),
        ] {
            let mut call = call("private", json!({}));
            call["repo"] = json!(named);
            call["now"]["place"]["host"] = read_at;
            let (act, now) = read(&call);
            assert_eq!(
                Remove::wrong(&act, &now).map(|(code, _)| code),
                wants,
                "{named}"
            );
        }
    }
}
