//! Giving somebody access to a repository: what a person reads of it, and what is
//! done after their yes.

use iii_person_approval::{Approved, Asks, Mark, NOTHING, Wrong, quoted};
use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    ALLOWS, CANNOT_TELL, Outsider, Place, is_as_read, is_owner, look_at, role_name, role_word,
    wrong_place,
};
use crate::functions::asks::{Answered, AsksHere, Here, unknown};
use crate::functions::line::LINE;
use crate::reads::gh::failure;
use crate::repo::{Login, Repo, is_name};

pub const INVITE_ID: &str = "github::collaborator::invite";
pub const INVITE_DESC: &str = "Invite somebody to a repository with one of GitHub's roles. Your person is asked about each call and sees all of it; it runs once, and only while GitHub says the same as `now`. Read github::collaborator::list with their `login` first and copy `place` and `outside` into `now`. A member of the organization is in at once, everybody else once they accept, within 7 days. In a private or internal repository of an organization, somebody who is no member can take up a paid seat, mostly from the invitation on. Refused for somebody who has access or an invitation already. In a person's own repository GitHub has one role alone, `write`.";

/// GitHub's own roles, each with what the one before it may and more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Read,
    Triage,
    Moderate,
    Write,
    Maintain,
    Admin,
}

impl Role {
    /// As the list has it.
    fn name(self) -> &'static str {
        super::ROLES[self as usize]
    }

    /// As GitHub's REST side takes it.
    fn permission(self) -> &'static str {
        match self {
            Self::Read => "pull",
            Self::Write => "push",
            other => other.name(),
        }
    }

    /// The least that a person has to know of it.
    fn in_short(self) -> &'static str {
        match self {
            Self::Read => "read it",
            Self::Triage => "read it, manage its issues",
            Self::Moderate => "read it, manage issues and comments",
            Self::Write => "read it, change its code, use its secrets",
            Self::Maintain => {
                "change its code, also on protected branches, set up Pages and merging, use its secrets"
            }
            Self::Admin => "everything there, deleting it too",
        }
    }
}

/// What is to be done.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteRequest {
    /// Target repository, "owner/name", by the name it has now.
    pub repo: Repo,
    /// Who gets access.
    pub login: Login,
    /// What they can do there then.
    pub role: Role,
}

/// What is so, as github::collaborator::list answers it with their `login`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InviteNow {
    /// `place` of the answer.
    pub place: Place,
    /// `outside` of the answer.
    pub person: Outsider,
}

/// `github::collaborator::invite` response.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Invited {
    /// The server, when that is not github.com.
    pub host: Option<String>,
    /// `owner/name`.
    pub repo: String,
    pub login: String,
    pub role: Role,
    /// True when they are in already, false when they have to accept first.
    pub in_at_once: bool,
    /// The number of the invitation, when GitHub named one.
    pub invitation: Option<u64>,
}

pub(crate) struct Invite;

impl AsksHere for Invite {
    const DESC: &'static str = INVITE_DESC;

    fn repo(act: &InviteRequest) -> &Repo {
        &act.repo
    }
}

impl Asks for Invite {
    const ID: &'static str = INVITE_ID;
    const MARK: Mark = Mark::Sends;
    const SERVICE: &'static str = "GitHub";
    type With = Here;
    type Act = InviteRequest;
    type Now = InviteNow;
    type Done = Invited;

    fn wrong(act: &InviteRequest, now: &InviteNow) -> Option<Wrong> {
        let (place, person) = (&now.place, &now.person);
        let wrong = |code, why: &str| Some((code, why.to_string()));
        if let Some(wrong) = wrong_place(&act.repo, place) {
            return Some(wrong);
        }
        if !person.login.eq_ignore_ascii_case(act.login.as_str()) {
            return wrong("other_person", "`now` is about somebody else.");
        }
        if !(is_as_read(place) && is_name(&person.login)) {
            return wrong(
                "not_as_read",
                "`now` is not what github::collaborator::list answers.",
            );
        }
        if person.login.eq_ignore_ascii_case(&place.signed_in_as) {
            return wrong("own_account", "That is the signed-in account itself.");
        }
        if is_owner(place, &person.login) {
            return wrong("is_the_owner", "It is theirs.");
        }
        if !place.of_an_organization && act.role != Role::Write {
            return wrong(
                "only_write",
                "In a person's own repository GitHub has one role alone, and with that they can change its code: ask with `write`.",
            );
        }
        if person.member.is_none() {
            return wrong(
                CANNOT_TELL,
                "GitHub does not say whether they are a member of the organization, so nobody can tell whether they are in at once.",
            );
        }
        None
    }

    fn line(act: &InviteRequest, now: &InviteNow) -> Option<String> {
        let mut forms = lines(act.role, now).into_iter();
        forms.find(|line| line.chars().count() <= LINE)
    }

    async fn look(here: &Here, act: &InviteRequest) -> Result<InviteNow, Error> {
        let cfg = here.to_read().await?;
        let seen = look_at(cfg, &act.repo, Some(act.login.as_str())).await?;
        let no = |code, why: &str| Err(failure(code, format!("{NOTHING} {why}")));
        if !seen.people.is_empty() {
            return no("already_in", "They have access or an invitation by now.");
        }
        match seen.outside {
            Some(person) => Ok(InviteNow {
                place: seen.place,
                person,
            }),
            None => no("not_there", "GitHub knows nobody of that name."),
        }
    }

    async fn act(here: &Here, approved: Approved<'_, Self>) -> Result<Invited, Error> {
        // `here` is about the repository of the call.
        let (
            InviteRequest {
                repo: _,
                login,
                role,
            },
            now,
            yes,
        ) = approved.into_parts();
        // GitHub takes a role only where there are several.
        let of_an_organization = now.place.of_an_organization;
        let body = of_an_organization.then(|| json!({ "permission": role.permission() }));
        let what = format!("collaborators/{}", login.as_str());
        let answered = here.change(yes, "PUT", &what, body).await?;
        let invitation = invitation_in(&answered, *role, now)?;
        Ok(Invited {
            host: now.place.host.clone(),
            repo: now.place.name.clone(),
            login: now.person.login.clone(),
            role: *role,
            in_at_once: invitation.is_none(),
            invitation,
        })
    }
}

/// The code when GitHub did something else than was allowed.
const NOT_AS_ALLOWED: &str = "not_as_allowed";

/// The number of the invitation that GitHub made; none when they are in at once. An
/// error when it doesn't say what it did, or did it for somebody else: the request
/// goes by a login, and that can be another person's from one moment to the next.
fn invitation_in(answered: &Answered, role: Role, now: &InviteNow) -> Result<Option<u64>, Error> {
    let said = &answered.body;
    match answered.status {
        Some(204) => return Ok(None),
        Some(201) => {}
        _ => return Err(unknown()),
    }
    let number = said["id"].as_u64();
    let person = said["invitee"]["id"].as_u64();
    let repository = said["repository"]["id"].as_u64();
    let given = said["permissions"].as_str().map(role_name);
    let (Some(number), Some(person), Some(repository), Some(given)) =
        (number, person, repository, given)
    else {
        return Err(unknown());
    };
    let others = [
        (person != now.person.id, "another person"),
        (given != role.name(), "another role"),
        (repository != now.place.id, "another repository"),
    ];
    let others: Vec<&str> = others
        .into_iter()
        .filter_map(|(is_other, what)| is_other.then_some(what))
        .collect();
    if others.is_empty() {
        return Ok(Some(number));
    }
    Err(failure(
        NOT_AS_ALLOWED,
        format!(
            "GitHub made invitation {number}, and it is not the one that your person allowed: it is for {}. Tell them, and take it back.",
            others.join(" and ")
        ),
    ))
}

/// What they call themselves, in quotes: anybody can call themselves anything, and the
/// login before it says who it is.
fn called(person: &Outsider) -> Option<String> {
    let name = person.name.as_deref()?.trim();
    (!name.is_empty()).then(|| format!(" ({})", quoted(name)))
}

/// Said word for word in each form where it can be so. What the organization pays for,
/// and whether they have a seat already, GitHub doesn't tell here.
const SEAT: &str = ". This can take up a paid seat";

/// Whether it can cost the organization a seat: not for a member, who has one.
fn can_cost_a_seat(now: &InviteNow) -> bool {
    now.place.of_an_organization
        && now.place.visibility != "public"
        && now.person.member != Some(true)
}

/// The ways to say it, the fullest first. Whom, where, who can read it now, the role,
/// what weighs most of what they can do and whether it can cost something are in each
/// of them. What they call themselves and who asks stay as long as there is room.
fn lines(role: Role, now: &InviteNow) -> Vec<String> {
    let (place, person) = (&now.place, &now.person);
    let who = format!("@{}", person.login);
    let called = called(person).unwrap_or_default();
    let repo = format!("the {} {}", place.visibility, place.full());
    let word = role_word(role.name());
    let me = format!(". As @{}", place.signed_in_as);
    let seat = if can_cost_a_seat(now) { SEAT } else { "" };
    // Everybody can read a public one without a role.
    let adds = |rank: usize| rank > 0 || role == Role::Read || place.visibility != "public";
    let can: Vec<&str> = ALLOWS
        .iter()
        .filter(|(rank, _)| *rank <= role as usize && adds(*rank))
        .map(|(_, what)| *what)
        .collect();
    let can = match role {
        Role::Admin => " do everything there: let others in, make it public, delete it".into(),
        _ => format!(": {}", can.join(", ")),
    };
    let short = role.in_short();
    let (long, brief) = if !place.of_an_organization {
        (
            format!(
                "{who}{called} is invited to {repo}. Once they accept they can: read it, change its code and use its secrets"
            ),
            format!("is invited to {repo}: {short}"),
        )
    } else if person.member == Some(true) {
        (
            format!(
                "{who}{called}, a member of {}, gets the role {word} in {repo} at once. Can from then on{can}",
                place.owner()
            ),
            format!("gets {word} in {repo} at once: {short}"),
        )
    } else {
        (
            format!(
                "{who}{called} is invited to {repo} with the role {word}. Once they accept they can{can}"
            ),
            format!("is invited to {repo} as {word}: {short}"),
        )
    };
    vec![
        format!("GitHub: {long}{seat}{me}"),
        format!("GitHub: {who}{called} {brief}{seat}{me}"),
        format!("GitHub: {who} {brief}{seat}{me}"),
        format!("GitHub: {who} {brief}{seat}"),
    ]
}

#[cfg(test)]
mod tests {
    use iii_person_approval::testing::unshown;
    use serde_json::Value;

    use super::*;

    const ALL_ROLES: [Role; 6] = [
        Role::Read,
        Role::Triage,
        Role::Moderate,
        Role::Write,
        Role::Maintain,
        Role::Admin,
    ];

    fn call(role: &str, place: Value, person: Value) -> Value {
        let mut there = json!({
            "host": null, "id": 1, "name": "acme/shop", "visibility": "private",
            "of_an_organization": true, "signed_in_as": "mira"
        });
        let mut who = json!({ "id": 7, "login": "bo-lee", "name": "Bo Lee", "member": false });
        for (all, more) in [(&mut there, place), (&mut who, person)] {
            let all = all.as_object_mut().unwrap();
            all.extend(more.as_object().unwrap().clone());
        }
        json!({
            "repo": there["name"], "login": who["login"], "role": role,
            "now": { "place": there, "person": who }
        })
    }

    fn read(call: &Value) -> (InviteRequest, InviteNow) {
        let mut act = call.clone();
        let now = act.as_object_mut().unwrap().remove("now").unwrap();
        (
            serde_json::from_value(act).unwrap(),
            serde_json::from_value(now).unwrap(),
        )
    }

    fn line(call: &Value) -> String {
        let (act, now) = read(call);
        assert_eq!(Invite::wrong(&act, &now), None);
        Invite::line(&act, &now).unwrap()
    }

    #[test]
    fn a_role_has_the_name_and_the_place_that_the_list_gives_it() {
        for role in ALL_ROLES {
            assert_eq!(json!(role), role.name());
            assert_eq!(super::super::role_name(role.permission()), role.name());
        }
    }

    #[test]
    fn a_person_reads_who_where_and_what_they_can_do_then() {
        let nothing = || json!({});
        let own = || json!({ "of_an_organization": false, "name": "mira/shop" });
        for (call, says) in [
            (
                call("write", nothing(), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the private acme/shop with the role Write. Once they accept they can: read it, manage its issues, edit others' issues and comments, change its code or use its secrets. This can take up a paid seat. As @mira",
            ),
            (
                call("read", nothing(), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the private acme/shop with the role Read. Once they accept they can: read it. This can take up a paid seat. As @mira",
            ),
            (
                call("admin", nothing(), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the private acme/shop with the role Admin. Once they accept they can do everything there: let others in, make it public, delete it. This can take up a paid seat. As @mira",
            ),
            (
                call("triage", json!({ "visibility": "public" }), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the public acme/shop with the role Triage. Once they accept they can: manage its issues. As @mira",
            ),
            (
                call("read", json!({ "visibility": "public" }), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the public acme/shop with the role Read. Once they accept they can: read it. As @mira",
            ),
            (
                call("write", nothing(), json!({ "member": true })),
                "@bo-lee (\"Bo Lee\"), a member of acme, gets the role Write in the private acme/shop at once. Can from then on: read it, manage its issues, edit others' issues and comments, change its code or use its secrets. As @mira",
            ),
            (
                call("admin", nothing(), json!({ "member": true })),
                "@bo-lee (\"Bo Lee\"), a member of acme, gets the role Admin in the private acme/shop at once. Can from then on do everything there: let others in, make it public, delete it. As @mira",
            ),
            (
                call("write", own(), nothing()),
                "@bo-lee (\"Bo Lee\") is invited to the private mira/shop. Once they accept they can: read it, change its code and use its secrets. As @mira",
            ),
            (
                call("maintain", nothing(), json!({ "member": true })),
                "@bo-lee (\"Bo Lee\") gets Maintain in the private acme/shop at once: change its code, also on protected branches, set up Pages and merging, use its secrets. As @mira",
            ),
            // Ordinary names that are longer: nothing of it falls away.
            (
                call(
                    "write",
                    json!({ "name": "northwind-labs/customer-portal-api", "signed_in_as": "alexandra-dev" }),
                    json!({ "login": "christopher-j", "name": "Christopher Johnson" }),
                ),
                "@christopher-j (\"Christopher Johnson\") is invited to the private northwind-labs/customer-portal-api as Write: read it, change its code, use its secrets. This can take up a paid seat. As @alexandra-dev",
            ),
        ] {
            assert_eq!(line(&call), format!("GitHub: {says}"));
        }
    }

    /// What somebody calls themselves is theirs to choose.
    #[test]
    fn a_name_passes_for_nothing_else_and_refuses_nobody() {
        let of = |name: Value| line(&call("read", json!({}), json!({ "name": name })));
        let without = of(json!(null));
        assert!(
            without.starts_with("GitHub: @bo-lee is invited"),
            "{without}"
        );
        assert_eq!(of(json!("  ")), without);
        for (name, shown) in [
            ("Zoë O'Neill", "Zoë O'Neill"),
            ("Bo\") is nobody. (\"", "Bo\\\") is nobody. (\\\""),
            ("eeL\u{202e} oB", "eeL\\u202e oB"),
            (
                "\u{639}\u{644}\u{6cc}\u{200c}\u{631}",
                "\u{639}\u{644}\u{6cc}\\u200c\u{631}",
            ),
            (
                "Bo \u{1f469}\u{200d}\u{1f4bb}",
                "Bo \u{1f469}\u{200d}\u{1f4bb}",
            ),
        ] {
            let said = of(json!(name));
            let wants = format!("GitHub: @bo-lee (\"{shown}\") is invited");
            assert!(said.starts_with(&wants), "{said}");
        }
    }

    /// Whichever form fits, for every role and everywhere: who, where, the role, when
    /// they are in, who can read it now, whether it can cost a seat, and what weighs most
    /// of what they can do. All of that is in the longest.
    #[test]
    fn no_form_leaves_out_what_weighs_most() {
        let heaviest = |role: Role| match role {
            Role::Read => ["read it", ""],
            Role::Triage => ["manage its issues", ""],
            Role::Moderate => ["issues", "comments"],
            Role::Write => ["change its code", "its secrets"],
            Role::Maintain => ["protected branches", "Pages and merging"],
            Role::Admin => ["everything there", "delet"],
        };
        let mut seen = 0;
        for role in ALL_ROLES {
            for visibility in ["private", "internal", "public"] {
                for host in [json!(null), json!("ghe.example.com")] {
                    for (own, member) in [(false, false), (false, true), (true, false)] {
                        if own && role != Role::Write {
                            continue;
                        }
                        for name in [json!(null), json!("Bo Lee"), json!("B\u{43e}")] {
                            let place = json!({
                                "host": host, "visibility": visibility, "of_an_organization": !own
                            });
                            let person = json!({ "name": name, "member": member });
                            let call = call(role.name(), place, person);
                            let (act, now) = read(&call);
                            assert_eq!(Invite::wrong(&act, &now), None, "{call}");
                            let forms = lines(role, &now);
                            assert_eq!(forms.len(), 4);
                            let costs = !own && !member && visibility != "public";
                            for (n, line) in forms.iter().enumerate() {
                                let has =
                                    |part: &str| assert!(line.contains(part), "{part}: {line}");
                                has("@bo-lee");
                                has(&format!(" the {visibility} {}", now.place.full()));
                                let says = line.contains(". This can take up a paid seat");
                                assert_eq!(says, costs, "{line}");
                                if n < 3 {
                                    has(". As @mira");
                                }
                                if n < 2 && name == "Bo Lee" {
                                    has("(\"Bo Lee\")");
                                }
                                heaviest(role).iter().for_each(|part| has(part));
                                if !own {
                                    has(&role_word(role.name()));
                                }
                                assert_eq!(line.contains("at once"), member, "{line}");
                                assert_eq!(line.contains("is invited to"), !member, "{line}");
                                if n == 0 && !member {
                                    has("Once they accept they can");
                                }
                                // Each thing that the role allows, and nothing above it.
                                if n == 0 && !own && role != Role::Admin {
                                    for (rank, what) in ALLOWS {
                                        let is_said = rank <= role as usize
                                            && (rank > 0
                                                || role == Role::Read
                                                || visibility != "public");
                                        assert_eq!(line.contains(what), is_said, "{what}: {line}");
                                    }
                                }
                                seen += 1;
                            }
                        }
                    }
                }
            }
        }
        // Six roles two ways in an organization, one in a repository of one's own.
        assert_eq!(seen, (6 * 2 + 1) * 3 * 2 * 3 * 4);
    }

    /// A line that has no room for all of that is none, and the call is refused.
    #[test]
    fn the_longest_names_have_a_whole_line_or_none() {
        let (owner, name, who) = ("o".repeat(39), "r".repeat(100), "w".repeat(39));
        let long = format!("{owner}/{name}");
        let person =
            |member: bool| json!({ "login": who, "name": "n".repeat(200), "member": member });
        let of = |role: &str, place: Value, person: Value| {
            let (act, now) = read(&call(role, place, person));
            assert_eq!(Invite::wrong(&act, &now), None);
            Invite::line(&act, &now)
        };
        for role in ALL_ROLES {
            let place = |visibility: &str| json!({ "name": long, "visibility": visibility });
            for line in [
                of(role.name(), place("private"), person(false)),
                of(role.name(), place("private"), person(true)),
                of(role.name(), place("public"), person(false)),
            ]
            .into_iter()
            .flatten()
            {
                assert!(line.contains(&who) && line.contains(&name), "{line}");
                assert!(line.contains(" the p"), "{line}");
            }
        }
        // Where it can cost something there is no room for them.
        assert_eq!(of("write", json!({ "name": long }), person(false)), None);
        assert!(of("read", json!({ "name": long }), person(true)).is_some());
        // Names that are only long have one for each role, also where it can.
        let name = format!("{}/{}", "o".repeat(20), "r".repeat(40));
        let person = json!({ "login": "w".repeat(20) });
        for role in ALL_ROLES {
            let line = of(role.name(), json!({ "name": name }), person.clone());
            assert!(line.is_some_and(|line| line.contains("a paid seat")));
        }
    }

    /// How an answer is changed for a try.
    type Change = fn(&mut Value);

    /// GitHub's own answer says what it did.
    #[test]
    fn what_github_did_is_compared_with_what_was_allowed() {
        let (_, now) = read(&call("write", json!({}), json!({})));
        let made = |status: Option<u16>, change: Change| {
            let mut body = json!({
                "id": 77, "invitee": { "id": 7 }, "permissions": "write", "repository": { "id": 1 }
            });
            change(&mut body);
            let said = invitation_in(&Answered { status, body }, Role::Write, &now);
            said.map_err(|error| match error {
                Error::Remote { code, message, .. } => (code, message),
                other => panic!("{other}"),
            })
        };
        assert_eq!(made(Some(201), |_| ()), Ok(Some(77)));
        assert_eq!(made(Some(204), |body| *body = json!(null)), Ok(None));
        let odd: [(Option<u16>, Change); 7] = [
            (None, |body| *body = json!(null)),
            (Some(200), |_| ()),
            (Some(202), |body| *body = json!(null)),
            (Some(201), |body| *body = json!(null)),
            (Some(201), |body| body["invitee"] = json!(null)),
            (Some(201), |body| body["permissions"] = json!(null)),
            (Some(201), |body| body["repository"] = json!(null)),
        ];
        for (status, change) in odd {
            let (code, _) = made(status, change).unwrap_err();
            assert_eq!(code, "outcome_unknown", "{status:?}");
        }
        let others: [(Change, &str); 4] = [
            (
                |body| body["invitee"]["id"] = json!(8),
                "for another person.",
            ),
            (
                |body| body["permissions"] = json!("admin"),
                "for another role.",
            ),
            (
                |body| body["repository"]["id"] = json!(2),
                "for another repository.",
            ),
            (
                |body| {
                    body["invitee"]["id"] = json!(8);
                    body["permissions"] = json!("read");
                },
                "for another person and another role.",
            ),
        ];
        for (change, words) in others {
            let (code, said) = made(Some(201), change).unwrap_err();
            assert_eq!(code, NOT_AS_ALLOWED);
            assert!(said.contains(words) && said.contains("77"), "{said}");
            assert!(!said.contains("Nothing was changed"), "{said}");
        }
    }

    /// A part of a call that a person doesn't read has a reason here.
    #[test]
    fn each_part_of_a_call_is_in_the_line_or_has_a_reason() {
        let nothing = || json!({});
        let plain = call("write", nothing(), nothing());
        let samples = [
            call("write", json!({ "name": "acme/store" }), nothing()),
            call("write", nothing(), json!({ "login": "cy" })),
            call("admin", nothing(), nothing()),
            call("write", json!({ "host": "ghe.example.com" }), nothing()),
            call("write", json!({ "visibility": "public" }), nothing()),
            call("write", json!({ "of_an_organization": false }), nothing()),
            call("write", json!({ "signed_in_as": "nora" }), nothing()),
            call("write", nothing(), json!({ "name": "Bo Li" })),
            call("write", nothing(), json!({ "member": true })),
        ];
        let held = [
            ("now.place.name", "is `repo`, or the call is refused"),
            ("now.person.login", "is `login`, or the call is refused"),
            (
                "now.place.id",
                "a number says nothing to a person; it is compared",
            ),
            (
                "now.person.id",
                "a number says nothing to a person; it is compared",
            ),
        ];
        assert_eq!(unshown::<Invite>(&plain, &samples, &held), [""; 0]);
        // Who can read it now is said for each role, and whoever it is for.
        for role in ALL_ROLES {
            for person in [json!({ "member": false }), json!({ "member": true })] {
                let of = |visibility: &str| {
                    let place = json!({ "visibility": visibility });
                    let (_, now) = read(&call(role.name(), place, person.clone()));
                    lines(role, &now)
                };
                let all = [of("private"), of("internal"), of("public")];
                for n in 0..4 {
                    let words: Vec<&str> = all.iter().map(|forms| forms[n].as_str()).collect();
                    assert!(words[0].contains(" the private acme/shop"), "{}", words[0]);
                    assert!(words[1].contains(" the internal acme/shop"), "{}", words[1]);
                    assert!(words[2].contains(" the public acme/shop"), "{}", words[2]);
                }
            }
        }
    }

    #[test]
    fn some_calls_are_refused_whatever_a_person_says() {
        let of = |call: &Value| {
            let (act, now) = read(call);
            Invite::wrong(&act, &now).map(|(code, _)| code)
        };
        let nothing = || json!({});
        let own =
            |login: &str| json!({ "of_an_organization": false, "name": format!("{login}/shop") });
        let mut other_name = call("write", nothing(), nothing());
        other_name["repo"] = json!("acme/store");
        let mut other_person = call("write", nothing(), nothing());
        other_person["login"] = json!("bo-leee");
        for (call, wants) in [
            (call("write", nothing(), nothing()), None),
            (call("write", own("mira"), nothing()), None),
            (other_name, Some("other_name")),
            (other_person, Some("other_person")),
            (
                call("write", json!({ "visibility": "open" }), nothing()),
                Some("not_as_read"),
            ),
            (
                call("write", json!({ "signed_in_as": "Bo-Lee" }), nothing()),
                Some("own_account"),
            ),
            (
                call("write", own("bo-lee"), nothing()),
                Some("is_the_owner"),
            ),
            (call("read", own("mira"), nothing()), Some("only_write")),
            (call("admin", own("mira"), nothing()), Some("only_write")),
            (
                call("write", nothing(), json!({ "member": null })),
                Some(CANNOT_TELL),
            ),
        ] {
            assert_eq!(of(&call), wants, "{call}");
        }
        let mut made = call("write", nothing(), nothing());
        made["role"] = json!("Release crew");
        assert!(serde_json::from_value::<InviteRequest>(made).is_err());
    }
}
