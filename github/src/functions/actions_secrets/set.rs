//! Storing a secret for the workflows of a repository: what a person reads of it, and
//! what is done after their yes. The value itself is in nothing that is said about it.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use crypto_box::PublicKey;
use crypto_box::aead::OsRng;
use iii_person_approval::{Approved, Asks, Mark, NOTHING, Wrong, quoted};
use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::vault::{self, OWN_SIGN_IN, OWN_SIGN_IN_WORDS};
use super::{EnvironmentNow, Seen, Stored, Whose, look_at, path_of, stored_at};
use crate::functions::asks::{AsksHere, Here, unknown};
use crate::functions::collaborators::{Place, cannot_tell, is_as_read, wrong_place};
use crate::functions::rules::LINE;
use crate::reads::gh::{self, failure, rest};
use crate::repo::{Environment, Repo, SecretName, ValueFrom, is_name};

pub const SET_ID: &str = "github::actions-secret::set";
pub const SET_DESC: &str = "Store a secret for the workflows of a repository, or for one of its environments, in place of what is there under that name. You name where the value is (`secret://NAME`) and never see it: a person stored it in the secrets worker, for this worker alone. Your person is asked about each call and sees all of it; it runs once, and only while everything is the same as `now`. Read github::actions-secret::list first, with the same `environment`, `name` and `value_from`, and copy its `now` as it is. Whoever can change a workflow there can get at the value from then on, and what was stored under that name is lost for good.";

/// As much as GitHub takes.
const MOST: usize = 48 * 1024;

/// What is to be done.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRequest {
    /// Target repository, "owner/name", by the name it has now.
    pub repo: Repo,
    /// The name that a workflow finds it under, in capitals.
    pub name: SecretName,
    /// Where the value is: `secret://NAME`. Never the value itself.
    pub value_from: ValueFrom,
    /// One of its environments. Without it, it is for the repository itself.
    #[serde(default)]
    pub environment: Option<Environment>,
}

/// What is so, as github::actions-secret::list answers it with the same `environment`,
/// `name` and `value_from`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetNow {
    pub place: Place,
    pub whose: Whose,
    /// The environment, when one is named.
    pub environment: Option<EnvironmentNow>,
    /// When the value that is there under this name was stored. It is lost then.
    pub last_set: Option<String>,
    /// What a workflow gets under this name today, when it is not from there.
    pub instead_of: Option<InsteadOf>,
    /// What tells the value from another one, never the value.
    pub value_mark: String,
}

/// Where a secret of the same name is that a workflow doesn't get any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InsteadOf {
    Repository,
    Organization,
}

/// `github::actions-secret::set` response.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SetDone {
    /// The server, when that is not github.com.
    pub host: Option<String>,
    /// `owner/name`.
    pub repo: String,
    pub environment: Option<String>,
    pub name: String,
    /// True when it took the place of one that was there.
    pub replaced: bool,
    /// What GitHub says of when it was stored. Null when it didn't say.
    pub last_set: Option<String>,
    /// A value whose name begins with `copy.` is deleted once GitHub has it: whether that
    /// went well. Null for any other, which stays.
    pub value_deleted: Option<bool>,
}

impl SetNow {
    pub(super) fn of(seen: &Seen, name: &SecretName, value_mark: String) -> Self {
        let has = |all: &[Stored]| all.iter().any(|one| one.name == name.as_str());
        let there = seen.stored.iter().find(|one| one.name == name.as_str());
        let instead_of = if there.is_some() {
            // Then a workflow has that one already.
            None
        } else if has(&seen.of_the_repository) {
            Some(InsteadOf::Repository)
        } else if has(&seen.of_the_organization) {
            Some(InsteadOf::Organization)
        } else {
            None
        };
        Self {
            place: seen.place.clone(),
            whose: seen.whose,
            environment: seen.environment.clone(),
            last_set: there.map(|one| one.last_set.clone()),
            instead_of,
            value_mark,
        }
    }
}

pub(crate) struct Set;

impl AsksHere for Set {
    const DESC: &'static str = SET_DESC;

    fn repo(act: &SetRequest) -> &Repo {
        &act.repo
    }
}

impl Asks for Set {
    const ID: &'static str = SET_ID;
    const MARK: Mark = Mark::Administers;
    const SERVICE: &'static str = "GitHub";
    type With = Here;
    type Act = SetRequest;
    type Now = SetNow;
    type Done = SetDone;

    fn wrong(act: &SetRequest, now: &SetNow) -> Option<Wrong> {
        let place = &now.place;
        if let Some(wrong) = wrong_place(&act.repo, place) {
            return Some(wrong);
        }
        let named = act.environment.as_ref().map(Environment::as_str);
        let found = now.environment.as_ref().map(|found| found.name.as_str());
        let is_it = match (named, found) {
            (None, None) => true,
            (Some(named), Some(found)) => named.eq_ignore_ascii_case(found),
            _ => false,
        };
        if !is_it {
            let why = "`now` is about another environment.";
            return Some(("other_environment", why.into()));
        }
        let is_mine = place.owner().eq_ignore_ascii_case(&place.signed_in_as);
        let can_be_so = match now.whose {
            Whose::Yours => !place.of_an_organization && is_mine,
            Whose::YourOrganization => place.of_an_organization,
            Whose::NotYours => place.of_an_organization || !is_mine,
        };
        let is_clear = now.last_set.as_deref().is_none_or(|at| day(at).is_some())
            && !(now.last_set.is_some() && now.instead_of.is_some())
            && (now.environment.is_some() || now.instead_of != Some(InsteadOf::Repository))
            && vault::is_mark(&now.value_mark);
        if !(is_as_read(place) && can_be_so && is_clear) {
            let why = "`now` is not what github::actions-secret::list answers.";
            return Some(("not_as_read", why.into()));
        }
        None
    }

    fn line(act: &SetRequest, now: &SetNow) -> Option<String> {
        let mut forms = lines(act, now).into_iter();
        forms.find(|line| line.chars().count() <= LINE)
    }

    async fn look(here: &Here, act: &SetRequest) -> Result<SetNow, Error> {
        now_of(here, act).await.map_err(before_it)
    }

    async fn act(here: &Here, approved: Approved<'_, Self>) -> Result<SetDone, Error> {
        let (act, now, yes) = approved.into_parts();
        let path = path_of(act.environment.as_ref());
        let repo = gh::Repo::from(&act.repo);
        let body = sealed_for(here, act, now, &repo, &path)
            .await
            .map_err(before_it)?;
        let what = format!("{path}/{}", act.name.as_str());
        let cfg = here.to_read().await?;
        let answered = here.change(yes, "PUT", &what, Some(body)).await?;
        let replaced = match answered.status {
            Some(201) => false,
            Some(204) => true,
            _ => return Err(unknown()),
        };
        // It is stored. What fails from here on changes nothing of it.
        let value_deleted = vault::delete_a_copy(here.client(), &act.value_from).await;
        let all = stored_at(cfg, &repo, &path).await;
        let mut all = all.unwrap_or_default().into_iter();
        let stored = all.find(|one| one.name == act.name.as_str());
        Ok(SetDone {
            host: now.place.host.clone(),
            repo: now.place.name.clone(),
            environment: now.environment.as_ref().map(|found| found.name.clone()),
            name: act.name.as_str().to_string(),
            replaced,
            last_set: stored.map(|one| one.last_set),
            value_deleted,
        })
    }
}

async fn now_of(here: &Here, act: &SetRequest) -> Result<SetNow, Error> {
    let cfg = here.to_read().await?;
    let mark = vault::mark_of(here.client(), &act.value_from, here.signs_in_with()).await?;
    let seen = look_at(cfg, &act.repo, act.environment.as_ref()).await?;
    Ok(SetNow::of(&seen, &act.name, mark))
}

/// An error of what comes before the change says that there was none.
fn before_it(mut error: Error) -> Error {
    if let Error::Remote { message, .. } = &mut error
        && !message.starts_with(NOTHING)
    {
        *message = format!("{NOTHING} {message}");
    }
    error
}

/// What GitHub is sent: the value that was allowed, so that only GitHub can read it.
async fn sealed_for(
    here: &Here,
    act: &SetRequest,
    now: &SetNow,
    repo: &gh::Repo,
    path: &str,
) -> Result<Value, Error> {
    let iii = here.client();
    let value = vault::value_of(iii, &act.value_from).await?;
    // Asked after it was read: a value that was swapped before that has another mark.
    let mark = vault::mark_of(iii, &act.value_from, here.signs_in_with()).await?;
    if mark != now.value_mark {
        let why = "Another value is stored there by now. Ask with what the list says.";
        return Err(failure("value_changed", why));
    }
    if value.len() > MOST {
        let why = "The value is over 48 KB, which is more than GitHub takes.";
        return Err(failure("too_big", why));
    }
    if here.has_own_token(&value).await? {
        return Err(failure(OWN_SIGN_IN, OWN_SIGN_IN_WORDS));
    }
    let cfg = here.to_read().await?;
    let key = repo.path(&format!("{path}/public-key"));
    let key = rest(cfg, repo.host.as_deref(), &key).await?;
    let (Some(id), Some(key)) = (key["key_id"].as_str(), key["key"].as_str()) else {
        return Err(cannot_tell("what to lock the value with"));
    };
    Ok(json!({ "encrypted_value": sealed(key, value.as_bytes())?, "key_id": id }))
}

/// A sealed box of libsodium, which is what GitHub opens. `key` is in base64, and so is
/// what comes out.
fn sealed(key: &str, value: &[u8]) -> Result<String, Error> {
    let odd = || cannot_tell("what to lock the value with");
    let key = STANDARD.decode(key).map_err(|_| odd())?;
    let key = PublicKey::from_slice(&key).map_err(|_| odd())?;
    let locked = key.seal(&mut OsRng, value).map_err(|_| odd())?;
    Ok(STANDARD.encode(locked))
}

/// `3 March 2026`, by GitHub's own clock.
fn day(at: &str) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(at).ok()?.with_timezone(&Utc);
    Some(at.format("%-d %B %Y").to_string())
}

/// The name of an environment as it is, and in quotes where it could pass for more.
fn shown(environment: &str) -> String {
    match environment.split('/').all(is_name) {
        true => environment.to_string(),
        false => quoted(environment),
    }
}

/// The ways to say it, the fullest first. Which value, who can get at it, where that is,
/// whose it is and who can read it, the name, the environment, and what is lost, deleted
/// or not used any more are in each of them; without room for that there is none.
fn lines(act: &SetRequest, now: &SetNow) -> Vec<String> {
    let place = &now.place;
    let open = match place.visibility.as_str() {
        "public" => "PUBLIC",
        other => other,
    };
    let whose = match now.whose {
        Whose::Yours => "yours",
        Whose::YourOrganization => "your organization's",
        Whose::NotYours => "NOT YOURS",
    };
    let who = format!(
        "GitHub: {}: everyone with Write in {} ({open}, {whose}) can get at it",
        act.value_from.as_str(),
        place.full()
    );
    let (at, review) = match &now.environment {
        None => (String::new(), ""),
        Some(found) => (
            format!(" of the environment {}", shown(&found.name)),
            match (found.reviewed, found.admins_can_skip) {
                (false, _) => "",
                (true, false) => ", once a reviewer says yes",
                (true, true) => ", once a reviewer or an admin says yes",
            },
        ),
    };
    let name = format!("as {}{at}", act.name.as_str());
    let since = now.last_set.as_deref().and_then(day);
    let (lost, lost_too) = match since {
        Some(day) => (
            format!(". The value there since {day} is lost for good"),
            "; the old one is lost",
        ),
        None => (String::new(), ""),
    };
    let (other, other_too) = match now.instead_of {
        Some(InsteadOf::Repository) => (
            ". Takes the place of the repository's",
            "; instead of the repository's",
        ),
        Some(InsteadOf::Organization) => (
            ". Takes the place of the organization's",
            "; instead of the organization's",
        ),
        None => ("", ""),
    };
    let (copy, copy_too) = match vault::is_copy(&act.value_from) {
        true => (
            ". The secrets worker's value is then deleted",
            "; the secrets worker's value is deleted",
        ),
        false => ("", ""),
    };
    let me = format!(". As @{}", place.signed_in_as);
    let long = format!("{who} through a workflow, {name}{review}{lost}{other}{copy}");
    let short = format!("{who}, {name}{lost_too}{other_too}{copy_too}");
    vec![format!("{long}{me}"), long, format!("{short}{me}"), short]
}

#[cfg(test)]
mod tests {
    use crypto_box::SecretKey;
    use iii_person_approval::testing::unshown;
    use sha2::{Digest, Sha512};

    use super::*;

    fn call(place: Value, more: Value) -> Value {
        let mut there = json!({
            "host": null, "id": 1, "name": "acme/shop", "visibility": "private",
            "of_an_organization": true, "signed_in_as": "mira"
        });
        let mut now = json!({
            "whose": "your_organization", "environment": null, "last_set": null,
            "instead_of": null, "value_mark": "00ff00ff00ff00ff"
        });
        for (all, more) in [(&mut there, place), (&mut now, more)] {
            let all = all.as_object_mut().unwrap();
            all.extend(more.as_object().unwrap().clone());
        }
        now["place"] = there;
        json!({
            "repo": now["place"]["name"], "name": "NPM_TOKEN",
            "value_from": "secret://NPM_PUBLISH",
            "environment": now["environment"]["name"], "now": now
        })
    }

    fn read(call: &Value) -> (SetRequest, SetNow) {
        let mut act = call.clone();
        let now = act.as_object_mut().unwrap().remove("now").unwrap();
        (
            serde_json::from_value(act).unwrap(),
            serde_json::from_value(now).unwrap(),
        )
    }

    fn line(call: &Value) -> String {
        let (act, now) = read(call);
        assert_eq!(Set::wrong(&act, &now), None, "{call}");
        Set::line(&act, &now).unwrap()
    }

    fn registry(reviewed: bool, admins_can_skip: bool) -> Value {
        json!({ "name": "registry", "reviewed": reviewed, "admins_can_skip": admins_can_skip })
    }

    const SINCE: &str = "2026-03-03T23:59:59Z";

    #[test]
    fn a_person_reads_which_value_who_gets_at_it_and_what_is_lost() {
        let nothing = || json!({});
        let own = || json!({ "of_an_organization": false, "name": "mira/shop" });
        let public = || json!({ "visibility": "public" });
        for (call, says) in [
            (
                call(nothing(), nothing()),
                "everyone with Write in acme/shop (private, your organization's) can get at it through a workflow, as NPM_TOKEN",
            ),
            (
                call(own(), json!({ "whose": "yours", "last_set": SINCE })),
                "everyone with Write in mira/shop (private, yours) can get at it through a workflow, as NPM_TOKEN. The value there since 3 March 2026 is lost for good",
            ),
            (
                call(public(), json!({ "whose": "not_yours" })),
                "everyone with Write in acme/shop (PUBLIC, NOT YOURS) can get at it through a workflow, as NPM_TOKEN",
            ),
            (
                call(public(), json!({ "instead_of": "organization" })),
                "everyone with Write in acme/shop (PUBLIC, your organization's) can get at it through a workflow, as NPM_TOKEN. Takes the place of the organization's",
            ),
            (
                call(nothing(), json!({ "environment": registry(true, false) })),
                "everyone with Write in acme/shop (private, your organization's) can get at it through a workflow, as NPM_TOKEN of the environment registry, once a reviewer says yes",
            ),
            (
                call(
                    nothing(),
                    json!({ "environment": registry(true, true), "whose": "not_yours", "instead_of": "repository" }),
                ),
                "everyone with Write in acme/shop (private, NOT YOURS) can get at it through a workflow, as NPM_TOKEN of the environment registry, once a reviewer or an admin says yes. Takes the place of the repository's",
            ),
            (
                call(nothing(), json!({ "environment": registry(false, false) })),
                "everyone with Write in acme/shop (private, your organization's) can get at it through a workflow, as NPM_TOKEN of the environment registry",
            ),
            // An environment can be called anything.
            (
                call(
                    nothing(),
                    json!({ "environment": { "name": "x, once nobody\" says yes", "reviewed": false, "admins_can_skip": false } }),
                ),
                "everyone with Write in acme/shop (private, your organization's) can get at it through a workflow, as NPM_TOKEN of the environment \"x, once nobody\\\" says yes\"",
            ),
        ] {
            let says = format!("GitHub: secret://NPM_PUBLISH: {says}. As @mira");
            assert_eq!(line(&call), says);
        }
    }

    /// A value that goes once GitHub has it is said to go, in whichever form fits, and no
    /// other is.
    #[test]
    fn a_copy_that_is_deleted_is_said_to_be() {
        let said = ["value is then deleted", "value is deleted"];
        let is_said = |line: &str| said.iter().any(|said| line.contains(said));
        for (from, is_deleted) in [
            ("copy.npm", true),
            ("copy.", true),
            ("NPM_PUBLISH", false),
            ("Copy.npm", false),
            ("npm.copy.x", false),
        ] {
            for more in [
                json!({}),
                json!({ "last_set": SINCE, "environment": registry(true, true) }),
                json!({ "instead_of": "organization" }),
            ] {
                let mut call = call(json!({}), more);
                call["value_from"] = json!(format!("secret://{from}"));
                let (act, now) = read(&call);
                assert_eq!(is_said(&line(&call)), is_deleted, "{from}");
                let forms = lines(&act, &now);
                assert_eq!(forms.len(), 4);
                for form in forms {
                    assert_eq!(is_said(&form), is_deleted, "{form}");
                }
            }
        }
        // However much room there is: in full, in short, or no line at all.
        let of = |repo: usize| {
            let name = format!("{}/{}", "o".repeat(20), "r".repeat(repo));
            let mut call = call(json!({ "name": name }), json!({ "last_set": SINCE }));
            call["value_from"] = json!("secret://copy.npm");
            let (act, now) = read(&call);
            Set::line(&act, &now)
        };
        let found: Vec<String> = (1..=100).filter_map(of).collect();
        assert!(found.len() < 100 && found.iter().all(|line| is_said(line)));
        for said in said {
            assert!(found.iter().any(|line| line.contains(said)), "{said}");
        }
    }

    /// What a workflow gets under the name today: from there, then from the repository,
    /// then from the organization.
    #[test]
    fn whose_place_it_takes_is_what_a_workflow_gets_today() {
        let (_, now) = read(&call(
            json!({}),
            json!({ "environment": registry(false, false) }),
        ));
        let name: SecretName = "NPM_TOKEN".parse().unwrap();
        let one = |name: &str| Stored {
            name: name.into(),
            last_set: SINCE.into(),
        };
        let all = |is_there: bool| match is_there {
            true => vec![one("OTHER"), one("NPM_TOKEN")],
            false => vec![one("OTHER")],
        };
        let since = Some(SINCE);
        for (there, repository, organization, wants) in [
            (false, false, false, (None, None)),
            (false, false, true, (None, Some(InsteadOf::Organization))),
            (false, true, false, (None, Some(InsteadOf::Repository))),
            (false, true, true, (None, Some(InsteadOf::Repository))),
            (true, false, false, (since, None)),
            (true, true, true, (since, None)),
        ] {
            let seen = Seen {
                place: now.place.clone(),
                whose: now.whose,
                environment: now.environment.clone(),
                stored: all(there),
                of_the_repository: all(repository),
                of_the_organization: all(organization),
            };
            let found = SetNow::of(&seen, &name, now.value_mark.clone());
            assert_eq!((found.last_set.as_deref(), found.instead_of), wants);
        }
    }

    /// Whichever form fits: all that a person must know is in each.
    #[test]
    fn no_form_leaves_out_what_weighs_most() {
        for host in [json!(null), json!("ghe.example.com")] {
            for (visibility, open) in [
                ("private", "(private, "),
                ("internal", "(internal, "),
                ("public", "(PUBLIC, "),
            ] {
                for (whose, said) in [
                    ("your_organization", ", your organization's)"),
                    ("not_yours", ", NOT YOURS)"),
                ] {
                    for environment in [json!(null), registry(true, true)] {
                        for (last_set, instead_of) in [
                            (json!(null), json!(null)),
                            (json!(SINCE), json!(null)),
                            (json!(null), json!("organization")),
                        ] {
                            let place = json!({ "host": host, "visibility": visibility });
                            let more = json!({
                                "whose": whose, "environment": environment,
                                "last_set": last_set, "instead_of": instead_of
                            });
                            let (act, now) = read(&call(place, more));
                            assert_eq!(Set::wrong(&act, &now), None);
                            for line in lines(&act, &now) {
                                let has = |part: &str| line.contains(part);
                                assert!(line.starts_with("GitHub: secret://NPM_PUBLISH: "));
                                assert!(has("everyone with Write in "), "{line}");
                                assert!(has(&format!("{} (", now.place.full())), "{line}");
                                assert!(has(open) && has(said), "{line}");
                                assert!(has(", as NPM_TOKEN"), "{line}");
                                let names_it = has(" of the environment registry");
                                assert_eq!(names_it, !environment.is_null(), "{line}");
                                assert_eq!(has(" lost"), !last_set.is_null(), "{line}");
                                let others = has("the organization's");
                                assert_eq!(others, !instead_of.is_null(), "{line}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_longest_names_have_a_whole_line_or_none() {
        let of = |secret: usize, repo: usize| {
            let name = format!("{}/{}", "o".repeat(20), "r".repeat(repo));
            let mut call = call(
                json!({ "name": name }),
                json!({ "last_set": SINCE, "environment": registry(true, true) }),
            );
            let from = format!("secret://{}", "s".repeat(secret));
            call["value_from"] = json!(from);
            let (act, now) = read(&call);
            assert_eq!(Set::wrong(&act, &now), None);
            let line = Set::line(&act, &now);
            if let Some(line) = &line {
                assert!(line.contains(&from) && line.contains(&name), "{line}");
                assert!(line.contains("registry") && line.contains("lost"), "{line}");
            }
            line
        };
        assert!(of(30, 30).is_some());
        assert_eq!(of(128, 100), None);
    }

    /// A part of a call that a person doesn't read has a reason here.
    #[test]
    fn each_part_of_a_call_is_in_the_line_or_has_a_reason() {
        let more = || json!({ "environment": registry(true, true) });
        let with = |name: &str, value: Value| {
            let mut more = more();
            more[name] = value;
            call(json!({}), more)
        };
        let plain = call(json!({}), more());
        let mut other_name = plain.clone();
        other_name["name"] = json!("PYPI_TOKEN");
        let mut other_value = plain.clone();
        other_value["value_from"] = json!("secret://OTHER");
        let mut other_place = registry(true, true);
        other_place["name"] = json!("staging");
        let samples = [
            other_name,
            other_value,
            call(json!({ "name": "acme/store" }), more()),
            call(json!({ "host": "ghe.example.com" }), more()),
            call(json!({ "visibility": "public" }), more()),
            call(json!({ "signed_in_as": "nora" }), more()),
            with("whose", json!("not_yours")),
            with("last_set", json!(SINCE)),
            with("instead_of", json!("repository")),
            with("environment", other_place),
            with("environment", registry(false, true)),
            with("environment", registry(true, false)),
        ];
        let held = [
            ("now.place.name", "is `repo`, or the call is refused"),
            (
                "now.place.id",
                "a number says nothing to a person; it is compared",
            ),
            (
                "now.place.of_an_organization",
                "is compared; whose it is stands in the line",
            ),
            (
                "now.environment.name",
                "is `environment`, or the call is refused",
            ),
            (
                "now.value_mark",
                "says nothing to a person; it holds the value to the one that was allowed",
            ),
        ];
        assert_eq!(unshown::<Set>(&plain, &samples, &held), [""; 0]);
    }

    #[test]
    fn some_calls_are_refused_whatever_a_person_says() {
        let of = |call: &Value| {
            let (act, now) = read(call);
            Set::wrong(&act, &now).map(|(code, _)| code)
        };
        let nothing = || json!({});
        let good = call(nothing(), json!({ "environment": registry(false, false) }));
        assert_eq!(of(&good), None);
        let mut other = good.clone();
        other["environment"] = json!("Registry");
        assert_eq!(of(&other), None);
        for named in [json!("staging"), json!(null)] {
            other["environment"] = named;
            assert_eq!(of(&other), Some("other_environment"));
        }
        let mut other = call(nothing(), nothing());
        other["environment"] = json!("registry");
        assert_eq!(of(&other), Some("other_environment"));
        let mut other = call(nothing(), nothing());
        other["now"]["place"]["name"] = json!("acme/store");
        assert_eq!(of(&other), Some("other_name"));
        let theirs = || json!({ "of_an_organization": false, "name": "bo-lee/shop" });
        let own = || json!({ "of_an_organization": false, "name": "mira/shop" });
        for call in [
            call(json!({ "visibility": "open" }), nothing()),
            call(json!({ "signed_in_as": "mira. Nothing" }), nothing()),
            call(theirs(), json!({ "whose": "yours" })),
            call(own(), json!({ "whose": "not_yours" })),
            call(own(), nothing()),
            call(nothing(), json!({ "whose": "yours" })),
            call(nothing(), json!({ "last_set": "last week" })),
            call(nothing(), json!({ "last_set": "" })),
            call(
                nothing(),
                json!({ "last_set": SINCE, "instead_of": "organization" }),
            ),
            call(nothing(), json!({ "instead_of": "repository" })),
            call(nothing(), json!({ "value_mark": "" })),
            call(nothing(), json!({ "value_mark": "00FF00FF00FF00FF" })),
        ] {
            assert_eq!(of(&call), Some("not_as_read"), "{call}");
        }
        assert_eq!(of(&call(theirs(), json!({ "whose": "not_yours" }))), None);
    }

    /// No name that GitHub refuses, no other place in the path, and never the value.
    #[test]
    fn what_a_call_names_is_checked_as_it_is_read() {
        let takes = |part: &str, value: &str| {
            let mut act = json!({
                "repo": "acme/shop", "name": "NPM_TOKEN", "value_from": "secret://NPM_PUBLISH"
            });
            act[part] = json!(value);
            serde_json::from_value::<SetRequest>(act).map_err(|error| error.to_string())
        };
        for (part, value) in [
            ("name", "_A1"),
            ("name", "GITHUB"),
            ("name", "MY_GITHUB_TOKEN"),
            ("value_from", "secret://a.b-C_1"),
            ("environment", "Production (EU)"),
            ("environment", "a/b"),
            ("environment", "..."),
        ] {
            assert!(takes(part, value).is_ok(), "{part}: {value}");
        }
        let long = format!("secret://{}", "a".repeat(129));
        for (part, value) in [
            ("name", ""),
            ("name", "npm_token"),
            ("name", "1A"),
            ("name", "A-B"),
            ("name", "A/../B"),
            ("name", "GITHUB_TOKEN"),
            ("name", "\u{c4}A"),
            ("value_from", "hunter2-and-more"),
            ("value_from", "env://NPM_PUBLISH"),
            ("value_from", "SECRET://NPM_PUBLISH"),
            ("value_from", "secret://"),
            ("value_from", "secret://1a"),
            ("value_from", "secret://a b"),
            ("value_from", "secret://a%2Fb"),
            ("value_from", " secret://a"),
            ("value_from", long.as_str()),
            ("environment", ""),
            ("environment", "."),
            ("environment", ".."),
            ("environment", " a"),
            ("environment", "a\nb"),
        ] {
            let error = takes(part, value).expect_err(value);
            assert!(!error.contains("hunter2"), "{part}: {error}");
        }
        let odd: Environment = "a/../b?c=d#\u{e4} (1)".parse().unwrap();
        assert_eq!(odd.in_a_path(), "a%2F..%2Fb%3Fc%3Dd%23%C3%A4%20%281%29");
    }

    /// What libsodium made of the same key is opened here, and what is made here is
    /// opened in the same way.
    #[test]
    fn it_is_locked_as_libsodium_does_it() {
        let seed: Vec<u8> = (1..=32).collect();
        let private: [u8; 32] = Sha512::digest(&seed)[..32].try_into().unwrap();
        let private = SecretKey::from(private);
        let public = STANDARD.encode(private.public_key().as_bytes());
        assert_eq!(public, "SjgH0GTQdxgcwHCYnnaJHSDcpVWVSNwsd8GlAnOIKzg=");
        let opened = |locked: &str| private.unseal(&STANDARD.decode(locked).unwrap()).unwrap();
        // crypto_box_seal of libsodium-wrappers 0.9.0.
        let theirs = "0eXnxXPxwGDSeoyR8JTvG7ST5FOTBD1duIixm767NGOTaiFw03VUqeZxdoAbYSBnukvf1PMSV+dOgu7lIZlgkwq5DQ==";
        let text = b"line one\nline two\n\n";
        assert_eq!(opened(theirs), text);
        let ours = sealed(&public, text).unwrap();
        assert_eq!(opened(&ours), text);
        assert_ne!(sealed(&public, text).unwrap(), ours);
        for odd in ["", "no base64", "AAAA"] {
            assert!(sealed(odd, text).is_err(), "{odd}");
        }
    }
}
