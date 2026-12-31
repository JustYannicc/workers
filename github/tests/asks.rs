//! The functions that a person decides one call at a time: the real `github`
//! binary, a gate that signs its answers, and a gh over one repository. What a
//! person allowed is done once and as they read it, and nothing else is.

#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use crypto_box::SecretKey;
use github::config::Config;
use github::configuration;
use github::events::register_on_called;
use github::functions::asks::ids;
use iii_person_approval::testing::{CONSUME, Gate, How, parts};
use iii_person_approval::{KEY_ENV, NEEDS_APPROVAL, NOT_AS_APPROVED};
use serde_json::{Value, json};

#[path = "support/loopback.rs"]
mod loopback;
use loopback::{Engine, Worker, worker};

const LIST: &str = "github::collaborator::list";
const REMOVE: &str = "github::collaborator::remove";
const INVITE: &str = "github::collaborator::invite";
const NAMES: &str = "github::actions-secret::list";
const SET: &str = "github::actions-secret::set";

/// What is to be stored, with line breaks that belong to it.
const VALUE: &str = "line one\nA-VALUE-OF-7\n\n";
const HINT: &str = "line\u{2026}F-7";

/// When what is stored at first was stored.
const SINCE: &str = "2026-03-03T10:00:00Z";

struct Day {
    engine: Arc<Engine>,
    folder: tempfile::TempDir,
    gate: Arc<Mutex<Gate>>,
    worker: Worker,
}

fn edge(login: &str, id: u64, role: &str, sources: Value) -> Value {
    json!({
        "permission": role, "permissionSources": sources,
        "node": { "login": login, "databaseId": id }
    })
}

fn here(role: &str) -> Value {
    json!({ "permission": role, "roleName": role.to_lowercase(), "source": { "__typename": "Repository" } })
}

fn of_the_team(role: &str) -> Value {
    json!({
        "permission": role, "roleName": role.to_lowercase(),
        "source": { "__typename": "Team", "slug": "design", "organization": { "login": "acme" } }
    })
}

impl Day {
    /// `with_key`: whether the worker is given the gate's key.
    async fn new(with_key: bool) -> Self {
        Self::with(with_key, json!({})).await
    }

    async fn with(with_key: bool, more: Value) -> Self {
        Self::start(with_key, more, false).await
    }

    /// `has_lists`: with `--repository-rules`.
    async fn start(with_key: bool, more: Value, has_lists: bool) -> Self {
        let engine = Engine::start().await;
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        let state = json!({
            "viewer": "mira", "owner_is": "Organization", "host": "github.com",
            "tokens": ["gho_one"],
            "repository": {
                "databaseId": 1, "nameWithOwner": "acme/shop", "visibility": "PRIVATE",
                "viewerPermission": "ADMIN"
            },
            "people": [
                edge("mira", 1, "ADMIN", json!([here("ADMIN")])),
                edge("bo-lee", 7, "WRITE", json!([here("WRITE"), of_the_team("READ")])),
                edge("cy", 8, "READ", json!([of_the_team("READ")])),
            ],
            "invitations": [
                { "id": 5, "invitee": { "login": "dana", "id": 9 }, "permissions": "admin" },
                { "id": 6, "invitee": null, "permissions": "read" },
            ],
            "forks": ["bo-lee/shop", "eve/shop"],
            "users": { "eli": { "databaseId": 11, "login": "eli", "name": "Eli Noor" } },
            "members": [],
            "stored": {
                "actions/secrets": [{ "name": "OLD_TOKEN", "updated_at": SINCE }],
                "actions/organization-secrets": [],
                "environments/registry/secrets": [{ "name": "NPM_TOKEN", "updated_at": SINCE }],
            },
            "environments": {
                "environments/registry": {
                    "name": "registry", "can_admins_bypass": false,
                    "protection_rules": [
                        { "type": "required_reviewers", "reviewers": [{ "type": "User" }] }
                    ]
                }
            },
            "public_key": STANDARD.encode(github_key().public_key().as_bytes()),
            "vault": {
                "status": { "manager": { "token_source": "file" } },
                "one": {
                    "name": "NPM_PUBLISH", "ref": "secret://NPM_PUBLISH", "store": "vault",
                    "consumers": ["github"], "hint": HINT, "fingerprint": "00ff00ff00ff00ff"
                },
                "value": VALUE,
                "deletes": { "deleted": true },
                "deleted": []
            },
            "calls": []
        });
        std::fs::write(at("state.json"), state.to_string()).unwrap();
        Gate::write_key(&at("gate.pub")).unwrap();
        let gate = Arc::new(Mutex::new(Gate::default()));
        let (answers, state) = (gate.clone(), at("state.json"));
        *engine.others.lock().unwrap() = Some(Box::new(move |function, asked| match function {
            CONSUME => Some(answers.lock().unwrap().answer(asked)),
            _ => secrets_answer(&state, function, asked),
        }));
        let mut config = json!({
            "gh_executable": concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/asks-gh.py"),
            "token": at("state.json"),
        });
        for (name, value) in more.as_object().unwrap() {
            config[name] = value.clone();
        }
        let file = at("gate.pub").to_str().unwrap().to_string();
        let mut env = Vec::new();
        if with_key {
            env.push((KEY_ENV, file.as_str()));
        }
        if has_lists {
            env.push(("GITHUB_REPOSITORY_RULES", "true"));
            *engine.configuration.lock().unwrap() = Some(config.clone());
        }
        let worker = worker(&engine, folder.path(), config, &env);
        Self {
            engine,
            folder,
            gate,
            worker,
        }
    }

    fn state(&self) -> PathBuf {
        self.folder.path().join("state.json")
    }

    fn read(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.state()).unwrap()).unwrap()
    }

    /// GitHub's side changes by itself.
    fn change(&self, with: impl FnOnce(&mut Value)) {
        let mut state = self.read();
        with(&mut state);
        std::fs::write(self.state(), state.to_string()).unwrap();
    }

    /// The gh runs since the last time.
    fn runs(&self) -> Vec<Value> {
        let runs = self.read()["calls"].as_array().unwrap().clone();
        self.change(|state| state["calls"] = json!([]));
        runs
    }

    /// What was changed: the method, the path and what was sent with it.
    fn changes(&self) -> Vec<(String, String, String)> {
        let runs = self.runs();
        let changes = runs.iter().filter(|run| run["args"][1] == "--method");
        let text = |value: &Value| value.as_str().unwrap().to_string();
        changes
            .map(|run| {
                (
                    text(&run["args"][2]),
                    text(&run["args"][3]),
                    text(&run["stdin"]),
                )
            })
            .collect()
    }

    /// The paths that something was deleted at, when nothing else was done.
    fn deleted(&self) -> Vec<String> {
        let changes = self.changes().into_iter();
        changes
            .map(|(method, path, _)| {
                assert_eq!(method, "DELETE");
                path
            })
            .collect()
    }

    async fn list(&self) -> Value {
        let request = json!({ "repo": "acme/shop" });
        self.engine.call(LIST, request).await
    }

    /// The call an agent makes after it read the list.
    async fn call_for(&self, login: &str) -> Value {
        let list = self.list().await;
        let mut people = list["people"].as_array().unwrap().iter();
        let person = people.find(|person| person["login"] == login).unwrap();
        self.runs();
        json!({
            "repo": "acme/shop", "login": login,
            "now": { "place": list["place"], "person": person }
        })
    }

    /// The same to let somebody in who has no access.
    async fn invite_for(&self, login: &str, role: &str) -> Value {
        let request = json!({ "repo": "acme/shop", "login": login });
        let list = self.engine.call(LIST, request).await;
        assert_eq!(list["people"], json!([]));
        self.runs();
        json!({
            "repo": "acme/shop", "login": login, "role": role,
            "now": { "place": list["place"], "person": list["outside"] }
        })
    }

    /// The same to store a secret. The `now` is the list's own.
    async fn secret_for(&self, environment: Option<&str>) -> Value {
        let name = self.read()["vault"]["one"]["name"].clone();
        let from = format!("secret://{}", name.as_str().unwrap());
        let mut call = json!({
            "repo": "acme/shop", "environment": environment, "name": "NPM_TOKEN",
            "value_from": from
        });
        let list = self.engine.call(NAMES, call.clone()).await;
        self.runs();
        call["now"] = list["now"].clone();
        call
    }

    fn allows(&self, how: How, call: &Value) {
        self.gate.lock().unwrap().decides(how, "s_1", call);
    }

    /// As the harness runs a call that was held.
    async fn run(&self, function: &str, call: &Value) -> Result<Value, Value> {
        let beside = json!({
            "caller": { "worker_id": "w_1", "worker_name": "harness" },
            "metadata": { "__harness_session": "s_1" }
        });
        self.engine.ask_with(function, call.clone(), beside).await
    }

    async fn refused(&self, call: &Value) -> (String, String) {
        let error = self.run(REMOVE, call).await.expect_err("it was done");
        let words = |key: &str| error[key].as_str().unwrap_or_default().to_string();
        (words("code"), words("message"))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_has_access_and_what_gives_it_to_them() {
    let day = Day::new(true).await;
    let list = day.list().await;
    assert_eq!(
        list["place"],
        json!({
            "host": null, "id": 1, "name": "acme/shop", "visibility": "private",
            "of_an_organization": true, "signed_in_as": "mira"
        })
    );
    assert_eq!(
        (&list["invited_by_address"], &list["more"]),
        (&json!(1), &json!(false))
    );
    let people = list["people"].as_array().unwrap();
    let logins: Vec<_> = people.iter().map(|person| &person["login"]).collect();
    assert_eq!(logins, ["mira", "bo-lee", "cy", "dana"]);
    let team = json!([{ "role": "read", "through": "team", "name": "acme/design" }]);
    assert_eq!(
        people[1],
        json!({
            "id": 7, "login": "bo-lee", "role": "write", "here": "write", "keeps": team,
            "sources_known": true, "fork": "bo-lee/shop", "invitation": null,
            "nobody_else_writes": false
        })
    );
    assert_eq!(
        (&people[2]["here"], &people[2]["keeps"]),
        (&json!(null), &team)
    );
    assert_eq!(
        (&people[3]["invitation"], &people[3]["role"]),
        (&json!(5), &json!("admin"))
    );

    let one = json!({ "repo": "acme/shop", "login": "BO-lee" });
    // This gh finds a login only as it is written; GitHub finds it in any case.
    let one = day.engine.call(LIST, one).await;
    assert_eq!(one["people"], json!([]));
    let one = json!({ "repo": "acme/shop", "login": "bo-lee" });
    let one = day.engine.call(LIST, one).await;
    assert_eq!(one["people"], json!([people[1]]));

    for permission in ["WRITE", "READ"] {
        day.change(|state| state["repository"]["viewerPermission"] = json!(permission));
        let request = json!({ "repo": "acme/shop" });
        let error = day.engine.ask(LIST, request).await.unwrap_err();
        assert_eq!(error["code"], "not_an_admin", "{error}");
    }
    assert!(day.deleted().is_empty());
}

/// In a repository of one's own, whether anybody else could still write there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_says_when_nobody_else_can_write_there() {
    let day = Day::new(true).await;
    let alone = async |login: &str| {
        day.call_for(login).await["now"]["person"]["nobody_else_writes"].clone()
    };
    day.change(|state| {
        state["owner_is"] = json!("User");
        state["repository"]["nameWithOwner"] = json!("acme/shop");
        state["viewer"] = json!("acme");
        state["people"] = json!([
            edge("acme", 1, "ADMIN", json!(null)),
            edge("bo-lee", 7, "WRITE", json!(null)),
            edge("cy", 8, "READ", json!(null)),
        ]);
        state["invitations"] = json!([]);
    });
    assert_eq!(alone("bo-lee").await, true);
    assert_eq!(alone("cy").await, false);
    assert_eq!(alone("acme").await, false);
    // The look at one person says the same as the list of all.
    let one = json!({ "repo": "acme/shop", "login": "bo-lee" });
    let one = day.engine.call(LIST, one).await;
    assert_eq!(one["people"][0]["nobody_else_writes"], true);
    // Somebody is invited, or an address is.
    let dana = json!({ "id": 5, "invitee": { "login": "dana", "id": 9 }, "permissions": "read" });
    for invited in [
        dana,
        json!({ "id": 6, "invitee": null, "permissions": "read" }),
    ] {
        day.change(|state| state["invitations"] = json!([invited]));
        assert_eq!(alone("bo-lee").await, false);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_person_allowed_is_done_once() {
    let mut day = Day::new(true).await;
    let call = day.call_for("bo-lee").await;
    day.allows(How::Signs, &call);
    // What the engine puts beside it is nothing that was allowed.
    let mut delivered = call.clone();
    delivered["_caller_worker_id"] = json!("w_1");
    let done = day.run(REMOVE, &delivered).await.unwrap();
    assert_eq!(
        done,
        json!({
            "host": null, "repo": "acme/shop", "login": "bo-lee", "was_invited": false,
            "keeps": [{ "role": "read", "through": "team", "name": "acme/design" }]
        })
    );
    assert_eq!(day.deleted(), ["repos/acme/shop/collaborators/bo-lee"]);
    let asked = day.gate.lock().unwrap().asked.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["function_id"], REMOVE);
    assert_eq!(asked[0]["arguments"], call);
    assert_eq!(
        (&asked[0]["signed_only"], &asked[0]["shown_whole"]),
        (&json!(true), &json!(true))
    );
    let nonce = asked[0]["nonce"].as_str().unwrap();
    assert_eq!(nonce.len(), 32);

    // The same once more, and another one with that yes.
    let (code, words) = day.refused(&call).await;
    assert_eq!(code, NEEDS_APPROVAL, "{words}");
    let again = day.gate.lock().unwrap().asked[1]["nonce"].clone();
    assert_ne!(again, nonce);
    assert!(day.runs().is_empty(), "GitHub was asked without a yes");

    // An invitation goes by its number.
    let call = day.call_for("dana").await;
    day.allows(How::Signs, &call);
    let done = day.run(REMOVE, &call).await.unwrap();
    assert_eq!(done["was_invited"], true);
    assert_eq!(day.deleted(), ["repos/acme/shop/invitations/5"]);

    // Nobody but who asked learns whom it was about.
    day.worker.stop().await;
    let wire = std::mem::take(&mut *day.engine.wire.lock().unwrap());
    let span = format!("execute {REMOVE}");
    let holds = |bytes: &[u8], words: &str| {
        bytes
            .windows(words.len())
            .any(|part| part == words.as_bytes())
    };
    assert!(
        wire.iter()
            .any(|(path, bytes)| path == "/otel" && holds(bytes, &span))
    );
    for (path, bytes) in &wire {
        let to_the_gate = holds(bytes, CONSUME);
        let has_a_name = holds(bytes, "bo-lee") || holds(bytes, "dana");
        // The trace of gh's own run has no names either.
        assert!(
            to_the_gate || !has_a_name,
            "{path}: {}",
            String::from_utf8_lossy(bytes)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_yes_that_counts_nothing_is_asked_of_github() {
    let day = Day::new(true).await;
    let call = day.call_for("bo-lee").await;
    for (how, why) in [
        (How::SaysNo, "(not_allowed)"),
        (How::ShowsPart, "(not_shown_in_full)"),
        (How::SignsNothing, "(receipt_unsigned)"),
        (How::Forges, "(receipt_unsigned)"),
    ] {
        day.allows(how, &call);
        let (code, words) = day.refused(&call).await;
        assert_eq!(code, NEEDS_APPROVAL);
        assert!(words.contains(why), "{how:?}: {words}");
    }
    // Another call than the one that was allowed: each of its parts.
    let mut others = vec![call.clone(), call.clone(), call.clone()];
    others[0]["now"]["person"]["role"] = json!("read");
    others[1]["now"]["place"]["id"] = json!(2);
    others[2]["repo"] = json!("ACME/shop");
    for other in others {
        day.allows(How::Signs, &call);
        let (code, words) = day.refused(&other).await;
        assert_eq!(code, NEEDS_APPROVAL);
        assert!(words.contains("(arguments_changed)"), "{words}");
    }
    // Whoever calls it another way, whatever the gate has.
    let harness = json!({ "worker_id": "w_1", "worker_name": "harness" });
    let session = json!({ "__harness_session": "s_1" });
    for beside in [
        json!({}),
        json!({ "caller": harness }),
        json!({ "metadata": session }),
        json!({ "caller": { "worker_id": "w_2", "worker_name": "somebody" }, "metadata": session }),
        json!({ "caller": harness, "metadata": { "__approval_session": "s_1" } }),
    ] {
        day.allows(How::Signs, &call);
        let asked = day.engine.ask_with(REMOVE, call.clone(), beside.clone());
        let error = asked.await.unwrap_err();
        assert_eq!(error["code"], NEEDS_APPROVAL, "{beside}: {error}");
        assert!(
            day.gate.lock().unwrap().has_a_yes(),
            "{beside} took the yes"
        );
    }
    // The gate is gone.
    *day.engine.others.lock().unwrap() = None;
    let (_, words) = day.refused(&call).await;
    assert!(words.contains("(no_receipts)"), "{words}");
    assert!(day.runs().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_worker_without_the_key_does_nothing_and_says_so() {
    let day = Day::new(false).await;
    let call = day.call_for("bo-lee").await;
    day.allows(How::Signs, &call);
    let (code, words) = day.refused(&call).await;
    assert_eq!(code, NEEDS_APPROVAL);
    assert!(words.contains("APPROVAL_RECEIPT_KEY_FILE"), "{words}");
    assert!(
        day.gate.lock().unwrap().asked.is_empty(),
        "the yes was taken"
    );
    assert!(day.runs().is_empty());
    assert_eq!(day.engine.metadata_of(REMOVE)["receipt_key"], "none");
    let day = Day::new(true).await;
    day.list().await;
    let metadata = day.engine.metadata_of(REMOVE);
    assert_eq!(metadata["receipt_key"], "signed");
    assert_eq!(metadata["receipt_key_id"].as_str().unwrap().len(), 16);
}

fn person<'a>(state: &'a mut Value, login: &str) -> &'a mut Value {
    let mut people = state["people"].as_array_mut().unwrap().iter_mut();
    people.find(|edge| edge["node"]["login"] == login).unwrap()
}

type Change = fn(&mut Value);

/// One part of `now`, and how GitHub changes it after a person said yes.
struct Case {
    part: &'static str,
    /// What is so before that, where it isn't as at first.
    before: Change,
    change: Change,
}

fn case(part: &'static str, change: Change) -> Case {
    Case {
        part,
        before: |_| (),
        change,
    }
}

/// Where it is, which every one of them has.
fn cases_of_the_place() -> Vec<Case> {
    vec![
        case("now.place.host", |s| s["host"] = json!("ghe.example.com")),
        case("now.place.id", |s| s["repository"]["databaseId"] = json!(2)),
        case("now.place.name", |s| {
            s["repository"]["nameWithOwner"] = json!("acme/store");
        }),
        case("now.place.visibility", |s| {
            s["repository"]["visibility"] = json!("PUBLIC");
        }),
        case("now.place.of_an_organization", |s| {
            s["owner_is"] = json!("User")
        }),
        case("now.place.signed_in_as", |s| s["viewer"] = json!("nora")),
    ]
}

/// The call that a function is tried with, and what GitHub changes behind it.
type Tried = (&'static str, Vec<Case>);

/// The key that this GitHub opens what it is sent with.
fn github_key() -> SecretKey {
    SecretKey::from([7; 32])
}

/// The secrets worker: what it keeps is in the state, as `vault`.
fn secrets_answer(state: &Path, function: &str, asked: &Value) -> Option<Value> {
    if !function.starts_with("secrets::") {
        return None;
    }
    let mut all: Value = serde_json::from_str(&std::fs::read_to_string(state).unwrap()).unwrap();
    let vault = &mut all["vault"];
    match function {
        "secrets::status" => Some(vault["status"].clone()),
        "secrets::get" => {
            let mut one = vault["one"].clone();
            if !one.is_null() {
                assert_eq!(asked["name"], one["name"]);
                one["ref"] = json!(format!("secret://{}", asked["name"].as_str().unwrap()));
            }
            Some(one)
        }
        // Without `deletes` there is no such function.
        "secrets::delete" => {
            let answer = vault["deletes"].clone();
            let deleted = vault["deleted"].as_array_mut().unwrap();
            deleted.push(asked["name"].clone());
            std::fs::write(state, all.to_string()).unwrap();
            (!answer.is_null()).then_some(answer)
        }
        "secrets::resolve" => {
            let name = vault["one"]["name"].clone();
            let answer = json!({ "name": name, "value": vault["value"] });
            // Somebody stores another one right then.
            if vault["swapped"] == true {
                vault["one"]["fingerprint"] = json!("11ff11ff11ff11ff");
                std::fs::write(state, all.to_string()).unwrap();
            }
            Some(answer)
        }
        _ => None,
    }
}

/// The names that are stored at a path.
fn stored<'a>(state: &'a mut Value, path: &str) -> &'a mut Vec<Value> {
    state["stored"][path].as_array_mut().unwrap()
}

/// The cases of a function. Whoever adds one adds them here: without them the
/// test fails.
fn tried(function: &str) -> Option<Tried> {
    let mut all = cases_of_the_place();
    match function {
        REMOVE => {
            all.extend([
                case("now.person.id", |s| {
                    person(s, "bo-lee")["node"]["databaseId"] = json!(70);
                }),
                case("now.person.login", |s| {
                    person(s, "bo-lee")["node"]["login"] = json!("Bo-Lee");
                }),
                case("now.person.role", |s| {
                    person(s, "bo-lee")["permission"] = json!("ADMIN")
                }),
                case("now.person.here", |s| {
                    person(s, "bo-lee")["permissionSources"][0] = here("ADMIN");
                }),
                case("now.person.keeps", |s| {
                    person(s, "bo-lee")["permissionSources"] = json!([here("WRITE")]);
                }),
                case("now.person.keeps[].role", |s| {
                    person(s, "bo-lee")["permissionSources"][1] = of_the_team("WRITE");
                }),
                case("now.person.keeps[].through", |s| {
                    person(s, "bo-lee")["permissionSources"][1]["source"] =
                        json!({ "__typename": "Organization", "login": "acme" });
                }),
                case("now.person.keeps[].name", |s| {
                    person(s, "bo-lee")["permissionSources"][1]["source"]["slug"] = json!("ops");
                }),
                case("now.person.sources_known", |s| {
                    person(s, "bo-lee")["permissionSources"] = json!(null);
                }),
                case("now.person.fork", |s| s["forks"] = json!([])),
                case("now.person.invitation", |s| {
                    s["people"].as_array_mut().unwrap().remove(1);
                    s["invitations"] = json!([
                        { "id": 4, "invitee": { "login": "bo-lee", "id": 7 }, "permissions": "write" }
                    ]);
                }),
                Case {
                    part: "now.person.nobody_else_writes",
                    // Only so in a repository of one's own.
                    before: |s| {
                        s["owner_is"] = json!("User");
                        s["viewer"] = json!("acme");
                        s["people"] = json!([edge("bo-lee", 7, "WRITE", json!(null))]);
                        s["invitations"] = json!([]);
                    },
                    change: |s| {
                        let cy = edge("cy", 8, "WRITE", json!(null));
                        s["people"].as_array_mut().unwrap().push(cy);
                    },
                },
            ]);
            Some(("bo-lee", all))
        }
        INVITE => {
            all.extend([
                case("now.person.id", |s| {
                    s["users"]["eli"]["databaseId"] = json!(12);
                }),
                case("now.person.login", |s| {
                    s["users"]["eli"]["login"] = json!("Eli");
                }),
                case("now.person.name", |s| {
                    s["users"]["eli"]["name"] = json!(null);
                }),
                case("now.person.member", |s| s["members"] = json!(["eli"])),
            ]);
            Some(("eli", all))
        }
        SET => {
            const REGISTRY: &str = "environments/registry";
            const IN_IT: &str = "environments/registry/secrets";
            all.extend([
                case("now.whose", |s| s["sees_members"] = json!(false)),
                case("now.environment.name", |s| {
                    s["environments"][REGISTRY]["name"] = json!("Registry");
                }),
                case("now.environment.reviewed", |s| {
                    s["environments"][REGISTRY]["protection_rules"] = json!([]);
                }),
                case("now.environment.admins_can_skip", |s| {
                    s["environments"][REGISTRY]["can_admins_bypass"] = json!(true);
                }),
                case("now.last_set", |s| {
                    stored(s, IN_IT)[0]["updated_at"] = json!("2026-04-04T00:00:00Z");
                }),
                Case {
                    part: "now.instead_of",
                    before: |s| stored(s, IN_IT).clear(),
                    change: |s| {
                        let one = json!({ "name": "NPM_TOKEN", "updated_at": SINCE });
                        stored(s, "actions/organization-secrets").push(one);
                    },
                },
                case("now.value_mark", |s| {
                    s["vault"]["one"]["fingerprint"] = json!("22ff22ff22ff22ff");
                }),
            ]);
            Some(("", all))
        }
        _ => None,
    }
}

/// Each thing that a person read is read again: GitHub changes it after they said
/// yes, one at a time, and nothing is done. A function without cases fails, and so
/// does a new part of one, also one inside a list or of what can be left out.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_otherwise_by_then_stops_it() {
    let day = Day::new(true).await;
    let at_first = day.read();
    for spec in github::functions::asks::catalog() {
        let function = spec.function_id;
        let (login, cases) =
            tried(function).unwrap_or_else(|| panic!("{function} has no cases here"));
        let schema = serde_json::to_value(&spec.request_schema).unwrap();
        let mut all = parts(&schema);
        all.retain(|part| part.starts_with("now."));
        let has: BTreeSet<String> = cases.iter().map(|case| case.part.to_string()).collect();
        assert_eq!(all, has, "{function}");

        for Case {
            part,
            before,
            change,
        } in cases
        {
            std::fs::write(day.state(), at_first.to_string()).unwrap();
            day.change(before);
            let call = match function {
                INVITE => day.invite_for(login, "write").await,
                SET => day.secret_for(Some("registry")).await,
                _ => day.call_for(login).await,
            };
            day.change(change);
            day.allows(How::Signs, &call);
            let error = day.run(function, &call).await.expect_err("it was done");
            // A login that is written another way is not found by this gh.
            if part != "now.person.login" {
                assert_eq!(
                    error["code"], NOT_AS_APPROVED,
                    "{function}, {part}: {error}"
                );
                let words = error["message"].as_str().unwrap();
                let list = part.split("[]").next().unwrap();
                assert!(words.contains(list), "{list} is not named: {words}");
            }
            assert!(day.changes().is_empty(), "{function}, {part}: it was done");
        }
    }
}

/// What GitHub is sent for a role, and what comes of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn somebody_is_let_in_once_and_with_the_role_that_was_allowed() {
    let day = Day::new(true).await;
    let path = "repos/acme/shop/collaborators/eli".to_string();
    let put = |body: &str| vec![("PUT".to_string(), path.clone(), body.to_string())];
    let call = day.invite_for("eli", "read").await;
    assert_eq!(
        call["now"]["person"],
        json!({ "id": 11, "login": "eli", "name": "Eli Noor", "member": false })
    );
    day.allows(How::Signs, &call);
    let done = day.run(INVITE, &call).await.unwrap();
    assert_eq!(
        done,
        json!({
            "host": null, "repo": "acme/shop", "login": "eli", "role": "read",
            "in_at_once": false, "invitation": 77
        })
    );
    assert_eq!(day.changes(), put(r#"{"permission":"pull"}"#));
    // The same once more, and another role with that yes.
    let error = day.run(INVITE, &call).await.unwrap_err();
    assert_eq!(error["code"], NEEDS_APPROVAL);
    day.allows(How::Signs, &call);
    let mut more = call.clone();
    more["role"] = json!("admin");
    let error = day.run(INVITE, &more).await.unwrap_err();
    assert_eq!(error["code"], NEEDS_APPROVAL);
    assert!(day.changes().is_empty());

    // A member is in at once.
    day.change(|state| state["members"] = json!(["eli"]));
    let call = day.invite_for("eli", "maintain").await;
    day.allows(How::Signs, &call);
    let done = day.run(INVITE, &call).await.unwrap();
    assert_eq!(
        (&done["in_at_once"], &done["invitation"]),
        (&json!(true), &json!(null))
    );
    assert_eq!(day.changes(), put(r#"{"permission":"maintain"}"#));

    // GitHub did it for somebody else by then: that is said, and not called done.
    day.change(|state| {
        state["members"] = json!([]);
        state["made"] = json!({ "invitee": { "login": "eli", "id": 12 } });
    });
    let call = day.invite_for("eli", "write").await;
    day.allows(How::Signs, &call);
    let error = day.run(INVITE, &call).await.unwrap_err();
    assert_eq!(error["code"], "not_as_allowed", "{error}");
    assert_eq!(day.changes().len(), 1);
    day.change(|state| state["made"] = json!({}));

    // Whether they are one, GitHub doesn't tell everybody.
    day.change(|state| state["sees_members"] = json!(false));
    let call = day.invite_for("eli", "write").await;
    assert_eq!(call["now"]["person"]["member"], json!(null));
    day.allows(How::Signs, &call);
    let error = day.run(INVITE, &call).await.unwrap_err();
    assert_eq!(error["code"], "cannot_tell");
    assert!(day.gate.lock().unwrap().has_a_yes());

    // In a person's own repository there is one role, which GitHub isn't sent.
    day.change(|state| state["owner_is"] = json!("User"));
    let call = day.invite_for("eli", "write").await;
    day.allows(How::Signs, &call);
    day.run(INVITE, &call).await.unwrap();
    assert_eq!(day.changes(), put(""));

    // Somebody who got access meanwhile, or is nobody by now.
    let nobody = json!({ "repo": "acme/shop", "login": "nobody" });
    let list = day.engine.call(LIST, nobody).await;
    assert_eq!(
        (&list["people"], &list["outside"]),
        (&json!([]), &json!(null))
    );
    day.allows(How::Signs, &call);
    day.change(|state| {
        let eli = edge("eli", 11, "READ", json!(null));
        state["people"].as_array_mut().unwrap().push(eli);
    });
    let error = day.run(INVITE, &call).await.unwrap_err();
    assert_eq!(error["code"], "already_in");
    day.change(|state| {
        state["people"].as_array_mut().unwrap().pop();
        state["users"] = json!({});
    });
    day.allows(How::Signs, &call);
    let error = day.run(INVITE, &call).await.unwrap_err();
    assert_eq!(error["code"], "not_there");
    assert!(day.changes().is_empty());
}

/// The value goes to GitHub as it is stored, locked with GitHub's key, and nobody else
/// sees any of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_secret_is_stored_once_and_nobody_sees_its_value() {
    let mut day = Day::new(true).await;
    let opened = |sent: &str| {
        let sent: Value = serde_json::from_str(sent).unwrap();
        assert_eq!(sent["key_id"], "k_1");
        assert_eq!(sent.as_object().unwrap().len(), 2, "{sent}");
        let locked = STANDARD.decode(sent["encrypted_value"].as_str().unwrap());
        String::from_utf8(github_key().unseal(&locked.unwrap()).unwrap()).unwrap()
    };
    for (environment, path, replaced) in [
        (None, "repos/acme/shop/actions/secrets/NPM_TOKEN", false),
        (
            Some("registry"),
            "repos/acme/shop/environments/registry/secrets/NPM_TOKEN",
            true,
        ),
    ] {
        let call = day.secret_for(environment).await;
        assert_eq!(call["now"]["whose"], "your_organization");
        assert_eq!(call["now"]["last_set"].is_string(), replaced);
        day.allows(How::Signs, &call);
        let done = day.run(SET, &call).await.unwrap();
        assert_eq!(
            done,
            json!({
                "host": null, "repo": "acme/shop", "environment": environment,
                "name": "NPM_TOKEN", "replaced": replaced, "last_set": "2026-05-06T07:08:09Z",
                "value_deleted": null
            })
        );
        let changes = day.changes();
        assert_eq!(changes.len(), 1);
        assert_eq!((&*changes[0].0, &*changes[0].1), ("PUT", path));
        assert_eq!(opened(&changes[0].2), VALUE);
        // The yes was for one.
        let error = day.run(SET, &call).await.unwrap_err();
        assert_eq!(error["code"], NEEDS_APPROVAL);
        assert!(day.changes().is_empty());
    }

    // What a person reads says which one it is and never what it is.
    let call = day.secret_for(Some("registry")).await;
    let held = json!({ "arguments": call });
    let line = day.engine.call(&format!("{SET}::describe"), held).await;
    assert_eq!(
        line["summary"],
        "GitHub: secret://NPM_PUBLISH: everyone with Write in acme/shop (private, your organization's) can get at it through a workflow, as NPM_TOKEN of the environment registry, once a reviewer says yes. The value there since 6 May 2026 is lost for good. As @mira"
    );

    day.worker.stop().await;
    let wire = std::mem::take(&mut *day.engine.wire.lock().unwrap());
    let holds = |bytes: &[u8], words: &str| {
        bytes
            .windows(words.len())
            .any(|part| part == words.as_bytes())
    };
    assert!(wire.iter().any(|(path, _)| path == "/otel"));
    for (path, bytes) in &wire {
        for words in ["A-VALUE-OF-7", "F-7", "encrypted_value"] {
            assert!(
                !holds(bytes, words),
                "{path}: {}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

/// What the secrets worker says of a value decides whether a repository can have it,
/// and what GitHub says of a change whether it was made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_value_that_is_not_for_a_repository_goes_to_none() {
    let day = Day::new(true).await;
    let at_first = day.read();
    let own_token = day.state().to_str().unwrap().to_string();
    let call = day.secret_for(None).await;
    let of = |code: &'static str, change: Box<dyn FnOnce(&mut Value)>| (code, change);
    for (wants, change) in [
        of(
            "not_meant_for_it",
            Box::new(|s| s["vault"]["one"]["consumers"] = json!(["connect"])),
        ),
        of(
            "not_meant_for_it",
            Box::new(|s| s["vault"]["one"]["created_by"] = json!("github")),
        ),
        of(
            "no_such_value",
            Box::new(|s| s["vault"]["one"] = json!(null)),
        ),
        of(
            "no_such_value",
            Box::new(|s| s["vault"]["value"] = json!("")),
        ),
        of(
            "secrets_too_old",
            Box::new(|s| s["vault"]["status"] = json!({})),
        ),
        of(
            "value_changed",
            Box::new(|s| s["vault"]["swapped"] = json!(true)),
        ),
        of(
            "too_big",
            Box::new(|s| s["vault"]["value"] = json!("7".repeat(48 * 1024 + 1))),
        ),
        of(
            "own_sign_in",
            Box::new(move |s| s["vault"]["value"] = json!(format!("{own_token}\n"))),
        ),
        of("cannot_tell", Box::new(|s| s["public_key"] = json!("AAAA"))),
        of("cannot_tell", Box::new(|s| s["hidden_names"] = json!(1))),
    ] {
        std::fs::write(day.state(), at_first.to_string()).unwrap();
        day.change(change);
        day.allows(How::Signs, &call);
        let error = day.run(SET, &call).await.expect_err("it was done");
        assert_eq!(error["code"], wants, "{error}");
        assert!(!error.to_string().contains("A-VALUE"), "{error}");
        let words = error["message"].as_str().unwrap();
        assert_eq!(words.matches("Nothing was changed.").count(), 1, "{words}");
        assert!(day.changes().is_empty(), "{wants}: it was done");
    }
    for (flag, value, wants) in [
        ("forbids", json!(true), "forbidden"),
        ("goes_away", json!(true), "outcome_unknown"),
        ("says", json!("202 Accepted"), "outcome_unknown"),
    ] {
        std::fs::write(day.state(), at_first.to_string()).unwrap();
        day.change(|state| state[flag] = value);
        day.allows(How::Signs, &call);
        let error = day.run(SET, &call).await.expect_err("it was done");
        assert_eq!(error["code"], wants, "{error}");
        assert_eq!(day.changes().len(), 1);
    }

    // The list says it before anybody is asked, and names alone need no secrets worker.
    std::fs::write(day.state(), at_first.to_string()).unwrap();
    let mut request = json!({
        "repo": "acme/shop", "name": "NPM_TOKEN", "value_from": "secret://NPM_PUBLISH"
    });
    day.change(|state| state["vault"]["one"]["consumers"] = json!(["github", "connect"]));
    let error = day.engine.ask(NAMES, request.clone()).await.unwrap_err();
    assert_eq!(error["code"], "not_meant_for_it");
    *day.engine.others.lock().unwrap() = None;
    let error = day.engine.ask(NAMES, request.clone()).await.unwrap_err();
    assert_eq!(error["code"], "secrets_unavailable");
    request.as_object_mut().unwrap().remove("value_from");
    let list = day.engine.call(NAMES, request.clone()).await;
    assert_eq!(list["now"], Value::Null);
    let old = json!([{ "name": "OLD_TOKEN", "last_set": SINCE }]);
    assert_eq!(
        (&list["stored"], &list["of_the_repository"]),
        (&old, &json!([]))
    );
    request["environment"] = json!("registry");
    let list = day.engine.call(NAMES, request.clone()).await;
    assert_eq!(list["of_the_repository"], old);
    request["environment"] = json!("nowhere");
    let error = day.engine.ask(NAMES, request).await.unwrap_err();
    assert_eq!(error["code"], "no_such_environment");
}

/// One whose name begins with `copy.` goes when GitHub has it for sure, and only then. That it
/// can't be deleted doesn't make a change look undone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_is_deleted_once_github_has_it() {
    let day = Day::new(true).await;
    let at_first = day.read();
    let name = "copy.npm";
    let nothing = json!(null);
    for (says, name, deletes, wants) in [
        (
            "201 Created",
            name,
            json!({ "deleted": true }),
            Some(json!(true)),
        ),
        (
            "204 No Content",
            name,
            json!({ "deleted": true }),
            Some(json!(true)),
        ),
        (
            "201 Created",
            name,
            json!({ "deleted": false }),
            Some(json!(false)),
        ),
        // The secrets worker says no, or is gone by then.
        ("201 Created", name, nothing.clone(), Some(json!(false))),
        // Another one stays.
        (
            "201 Created",
            "NPM_PUBLISH",
            json!({ "deleted": true }),
            Some(json!(null)),
        ),
        (
            "201 Created",
            "Copy.npm",
            json!({ "deleted": true }),
            Some(json!(null)),
        ),
        (
            "201 Created",
            "npm.copy.x",
            json!({ "deleted": true }),
            Some(json!(null)),
        ),
        // Nobody knows whether GitHub has it.
        ("202 Accepted", name, json!({ "deleted": true }), None),
        ("goes_away", name, json!({ "deleted": true }), None),
        // GitHub says no.
        ("forbids", name, json!({ "deleted": true }), None),
    ] {
        std::fs::write(day.state(), at_first.to_string()).unwrap();
        day.change(|state| {
            state["vault"]["one"]["name"] = json!(name);
            state["vault"]["deletes"] = deletes;
            match says.contains(' ') {
                true => state["says"] = json!(says),
                false => state[says] = json!(true),
            }
        });
        let call = day.secret_for(None).await;
        day.allows(How::Signs, &call);
        let done = day.run(SET, &call).await;
        let deleted = day.read()["vault"]["deleted"].clone();
        assert_eq!(day.changes().len(), 1, "{says}, {name}");
        let Some(wants) = wants else {
            assert!(done.is_err(), "{says}, {name}");
            assert_eq!(deleted, json!([]), "{says}: it was deleted");
            continue;
        };
        let done = done.unwrap();
        assert_eq!(done["last_set"], "2026-05-06T07:08:09Z");
        assert_eq!(done["value_deleted"], wants, "{says}, {name}");
        let was_asked = !wants.is_null();
        let all = if was_asked { json!([name]) } else { json!([]) };
        assert_eq!(deleted, all, "{says}, {name}");
    }
}

/// What this worker signs in with is refused by its name already.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_it_signs_in_with_goes_to_no_repository() {
    let config = json!({ "token": "secret://NPM_PUBLISH" });
    let day = Day::with(true, config).await;
    let request = json!({
        "repo": "acme/shop", "name": "NPM_TOKEN", "value_from": "secret://NPM_PUBLISH"
    });
    let error = day.engine.ask(NAMES, request).await.unwrap_err();
    assert_eq!(error["code"], "own_sign_in", "{error}");
    assert!(!error.to_string().contains("A-VALUE"), "{error}");
    assert!(day.runs().is_empty());
}

/// Another account that gh is signed in to by then changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_is_done_as_who_it_was_read() {
    let day = Day::with(true, json!({ "token": "" })).await;
    let call = day.call_for("bo-lee").await;
    for (tokens, wants) in [
        (json!(["gho_one", "gho_two"]), Some("account_changed")),
        (json!(["gho_one"]), None),
    ] {
        day.change(|state| state["tokens"] = tokens);
        day.allows(How::Signs, &call);
        let done = day.run(REMOVE, &call).await;
        match wants {
            Some(code) => {
                assert_eq!(done.unwrap_err()["code"], code);
                assert!(day.deleted().is_empty());
            }
            None => {
                done.unwrap();
                assert_eq!(day.deleted().len(), 1);
            }
        }
    }
}

/// `refuse` holds whatever a person says, by any name of the repository, and `ask`
/// is for functions that wouldn't ask by themselves.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_changes_nothing_where_the_lists_refuse_it() {
    let line = async |day: &Day, call: &Value| {
        let held = json!({ "arguments": call });
        let said = day.engine.call(&format!("{REMOVE}::describe"), held).await;
        said["summary"].as_str().unwrap().to_string()
    };
    // The list, the code, and whether the person reads it and keeps their yes.
    for (refuse, wants, by_name) in [
        ("Acme/Shop", "takes_none", true),
        ("acme/*", "takes_none", true),
        ("shop", "rules_unreadable", true),
        ("acme/old-shop", "takes_none", false),
    ] {
        let rules = json!({ "repository_rules": { "ask": [], "refuse": [refuse] } });
        let day = Day::start(true, rules, true).await;
        day.change(|state| state["known"] = json!({ "acme/old-shop": "acme/shop" }));
        let call = day.call_for("bo-lee").await;
        day.allows(How::Signs, &call);
        let (code, words) = day.refused(&call).await;
        assert_eq!(code, wants, "{refuse}: {words}");
        assert!(words.starts_with("Nothing was changed."), "{words}");
        assert_eq!(day.gate.lock().unwrap().has_a_yes(), by_name, "{refuse}");
        assert!(day.deleted().is_empty(), "{refuse}: it was done");
        let is_refused = line(&day, &call).await.starts_with("GitHub: refused");
        assert_eq!(is_refused, by_name, "{refuse}");
    }
    let elsewhere = json!({ "ask": ["acme/shop"], "refuse": ["acme/mailer"] });
    let not_in_force = json!({ "ask": [], "refuse": ["acme/shop"] });
    for (rules, has_lists) in [(elsewhere, true), (not_in_force, false)] {
        let rules = json!({ "repository_rules": rules });
        let day = Day::start(true, rules, has_lists).await;
        let call = day.call_for("bo-lee").await;
        assert!(line(&day, &call).await.starts_with("GitHub: @bo-lee loses"));
        day.allows(How::Signs, &call);
        day.run(REMOVE, &call).await.unwrap();
        assert_eq!(day.deleted().len(), 1);
    }
}

/// What GitHub counts and doesn't show is never taken for nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fork_that_is_not_shown_is_an_answer_that_is_not_whole() {
    let day = Day::new(true).await;
    let call = day.call_for("bo-lee").await;
    day.change(|state| state["hidden_forks"] = json!(1));
    let list = day.engine.ask(LIST, json!({ "repo": "acme/shop" })).await;
    assert_eq!(list.unwrap_err()["code"], "cannot_tell");
    day.allows(How::Signs, &call);
    let (code, _) = day.refused(&call).await;
    assert_eq!(code, "cannot_tell");
    assert!(day.deleted().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_that_is_wrong_costs_no_yes() {
    let day = Day::new(true).await;
    let call = day.call_for("bo-lee").await;
    let mine = day.call_for("mira").await;
    let team = day.call_for("cy").await;
    let mut misspelt = vec![call.clone(), call.clone(), call.clone(), call.clone()];
    misspelt[0]["logn"] = json!("cy");
    misspelt[1]["now"]["persn"] = json!(1);
    misspelt[2]["now"]["person"]["forks"] = json!(1);
    misspelt[3]["now"]["person"]["keeps"][0]["rol"] = json!("admin");
    let mut unread = call.clone();
    unread.as_object_mut().unwrap().remove("now");
    misspelt.push(unread);
    let mut other = call.clone();
    other["login"] = json!("cy");
    let known = [
        (mine, "own_account"),
        (team, "not_from_here"),
        (other, "other_person"),
    ];
    let known = known.into_iter().map(|(call, code)| (call, Some(code)));
    for (call, wants) in known.chain(misspelt.into_iter().map(|call| (call, None))) {
        day.allows(How::Signs, &call);
        let (code, words) = day.refused(&call).await;
        if let Some(wants) = wants {
            assert_eq!(code, wants, "{words}");
        }
        assert_ne!(code, NEEDS_APPROVAL, "{call}");
        assert!(
            day.gate.lock().unwrap().asked.is_empty(),
            "the gate was asked: {call}"
        );
        // A person who is asked about it reads that it will not be done.
        let held = json!({ "arguments": call });
        let line = day.engine.call(&format!("{REMOVE}::describe"), held).await;
        let line = line["summary"].as_str().unwrap();
        assert!(line.starts_with("GitHub: refused"), "{line}");
    }
    assert!(day.runs().is_empty());

    let held = json!({ "arguments": call });
    let line = day.engine.call(&format!("{REMOVE}::describe"), held).await;
    assert_eq!(
        line["summary"],
        "GitHub: @bo-lee loses the role Write in acme/shop, keeps Read through the team acme/design. Can no longer: manage its issues, edit others' issues and comments, change its code or use its secrets. Their fork bo-lee/shop may be deleted. As @mira"
    );
    assert!(day.runs().is_empty(), "the line asked GitHub");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn githubs_no_and_its_silence_are_told_apart() {
    let day = Day::new(true).await;
    let call = day.call_for("bo-lee").await;
    for (flag, wants) in [("forbids", "forbidden"), ("goes_away", "outcome_unknown")] {
        day.change(|state| state[flag] = json!(true));
        day.allows(How::Signs, &call);
        let (code, words) = day.refused(&call).await;
        assert_eq!(code, wants, "{words}");
        assert_eq!(day.deleted().len(), 1);
        day.change(|state| state[flag] = json!(false));
    }
    // Only what it answers when it did it counts as done.
    for says in ["202 Accepted", "200 OK"] {
        day.change(|state| state["says"] = json!(says));
        let call = day.call_for("dana").await;
        day.allows(How::Signs, &call);
        let (code, _) = day.refused(&call).await;
        assert_eq!(code, "outcome_unknown", "{says}");
        assert_eq!(day.deleted().len(), 1);
        let dana =
            json!({ "id": 5, "invitee": { "login": "dana", "id": 9 }, "permissions": "admin" });
        day.change(|state| state["invitations"] = json!([dana]));
    }
}

/// Every function that a person decides one call at a time says so to a gate and
/// a guard, and has its describer. No other one says it.
#[tokio::test]
async fn each_registers_with_what_a_gate_goes_by() {
    let registered = iii_function_titles::registered(async |iii| {
        let cell = configuration::config_cell(Config::default());
        let called = register_on_called(&iii);
        github::functions::register_all(&iii, &cell, &called, true);
        github::reads::register_all(&iii, &cell);
        github::webhooks::register(&iii, &cell).await;
    })
    .await;
    let asks: BTreeMap<&str, String> = ids().into_iter().collect();
    assert!(!asks.is_empty());
    for (id, metadata) in &registered {
        let marks = ["on_behalf", "asks_each_time", "receipt_key"];
        let marked = marks.iter().any(|name| !metadata[*name].is_null());
        assert_eq!(marked, asks.contains_key(id.as_str()), "{id}: {metadata}");
    }
    for (id, describe) in asks {
        let metadata = registered
            .get(id)
            .unwrap_or_else(|| panic!("{id} is not there"));
        let mark = metadata["on_behalf"].as_str().unwrap_or_default();
        assert!(
            [
                "spends",
                "sends",
                "acts_physically",
                "administers",
                "deletes_for_good"
            ]
            .contains(&mark),
            "{id}: {mark}"
        );
        assert_eq!(metadata["asks_each_time"], true, "{id}");
        assert_eq!(metadata["read_only"], Value::Null, "{id}");
        assert_eq!(metadata["approval_describe"], describe, "{id}");
        let key = metadata["receipt_key"].as_str().unwrap_or_default();
        assert!(["signed", "none", "unusable"].contains(&key), "{id}: {key}");
        // A gate takes a describer only under the function's own name, and one that reads.
        assert!(describe.starts_with(&format!("{id}::")), "{describe}");
        let describer = registered.get(&describe);
        let describer = describer.unwrap_or_else(|| panic!("{describe} is not there"));
        assert_eq!(*describer, json!({ "internal": true, "read_only": true }));
    }
}
