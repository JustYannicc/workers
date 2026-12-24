//! What `--repository-rules` does: the real `github` binary
//! over a fake `gh` that refuses what GitHub refuses, called as anybody on the
//! bus calls it.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[path = "support/loopback.rs"]
mod loopback;
use loopback::{Engine, Worker, worker};

struct Day {
    engine: std::sync::Arc<Engine>,
    folder: tempfile::TempDir,
    _worker: Worker,
}

impl Day {
    async fn new(config: Value) -> Self {
        Self::with(config, &[]).await
    }

    async fn with(config: Value, env: &[(&str, &str)]) -> Self {
        let engine = Engine::start().await;
        let folder = tempfile::tempdir().unwrap();
        let worker = worker(&engine, folder.path(), config, env);
        if !env.is_empty() {
            // The lists of the repository rules are the configuration worker's.
            *engine.configuration.lock().unwrap() = Some(read(&folder.path().join("config.yaml")));
        }
        Self {
            engine,
            folder,
            _worker: worker,
        }
    }

    async fn call(&self, function: &str, data: Value) -> Value {
        self.engine.call(function, data).await
    }

    /// The code and the words of the error it ends with.
    async fn refused(&self, function: &str, data: Value) -> (String, String) {
        let error = match self.engine.ask(function, data).await {
            Ok(answer) => panic!("{function} did it: {answer}"),
            Err(error) => error,
        };
        let words = |key: &str| error[key].as_str().unwrap_or_default().to_string();
        (words("code"), words("message"))
    }

    async fn refused_as(&self, wants: &str, function: &str, data: Value) {
        let (code, words) = self.refused(function, data).await;
        assert_eq!(code, wants, "{words}");
    }

    fn state(&self) -> PathBuf {
        self.folder.path().join("day.json")
    }

    /// The state changes by itself, as when somebody pushes.
    fn change(&self, with: impl FnOnce(&mut Value)) {
        let mut state = read(&self.state());
        with(&mut state);
        std::fs::write(self.state(), state.to_string()).unwrap();
    }

    /// The gh runs so far.
    fn runs(&self) -> Vec<Value> {
        read(&self.state())["calls"].as_array().unwrap().clone()
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

const RULES: [(&str, &str); 1] = [("GITHUB_REPOSITORY_RULES", "true")];

fn pull(repo: &str) -> Value {
    json!({ "repo": repo, "title": "Fix it", "body": "It was broken.", "head": "fix/it" })
}

fn opened(state: &Value) -> usize {
    let items = state["items"].as_array().unwrap();
    items.iter().filter(|i| i["title"] == "Fix it").count()
}

/// What an approval policy, which sees only a function's name, rests on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_request_goes_where_the_repository_rules_let_it() {
    let rules = json!({ "ask": ["acme/billing"], "refuse": ["Acme/Mailer"] });
    let day = Day::with(json!({ "repository_rules": rules }), &RULES).await;
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    day.change(|s| {
        s["moved"] = json!({ "old-billing": "billing", "old-shop": "shop", "post": "mailer" })
    });

    // On no list: it opens. A maintainer may be named.
    let mut named = pull("acme/shop");
    named["body"] = json!("@mira, could you look?");
    named["repo"] = json!("ACME/old-shop");
    let made = day.call(create, named).await;
    assert!(made["output"].as_str().unwrap().contains("acme/shop/pull/"));
    assert_eq!(opened(&read(&day.state())), 1);
    // Under GitHub's own name, and nobody else may push to the branch.
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(r#""-R","acme/shop""#), "{ran}");
    assert!(ran.contains("--no-maintainer-edit"), "{ran}");

    // However the name is written, and whatever it was before.
    for repo in ["acme/billing", "ACME/Billing", "acme/old-billing"] {
        let (code, words) = day.refused(create, pull(repo)).await;
        assert_eq!(code, "ask_first", "{words}");
        assert!(words.contains(any), "{words}");
    }
    for (function, repo) in [
        (create, "acme/mailer"),
        (create, "acme/Post"),
        (any, "ACME/MAILER"),
        (any, "acme/post"),
    ] {
        let (code, words) = day.refused(function, pull(repo)).await;
        assert_eq!(code, "takes_none", "{words}");
    }
    // Nobody can tell which one that is.
    let (code, words) = day.refused(create, pull("acme/gone")).await;
    assert_eq!(code, "ask_first", "{words}");
    assert_eq!(opened(&read(&day.state())), 1);

    // GitHub says nothing of an entry: refused is refused, by its name.
    day.change(|s| s["withheld_parts"] = json!(["r1"]));
    day.refused_as("ask_first", create, pull("acme/shop")).await;
    for function in [create, any] {
        day.refused_as("takes_none", function, pull("acme/mailer"))
            .await;
    }
    // And of the repository itself.
    day.change(|s| s["withheld_parts"] = json!(["r0"]));
    day.refused_as("ask_first", create, pull("acme/shop")).await;
    for function in [create, any] {
        day.refused_as("takes_none", function, pull("Acme/mailer"))
            .await;
    }
    // Half an answer for a reason that is not about the part: none.
    day.change(|s| s["withheld_as"] = json!("RATE_LIMITED"));
    for function in [create, any] {
        day.refused_as("github_error", function, pull("acme/shop"))
            .await;
    }
    day.change(|s| s["withheld_parts"] = json!([]));
    assert_eq!(opened(&read(&day.state())), 1);

    // Once a person said yes, and to the name they read.
    let (code, words) = day.refused(any, pull("acme/old-billing")).await;
    assert_eq!(code, "moved", "{words}");
    assert!(words.contains("acme/billing"), "{words}");
    let mut long = pull("acme/billing");
    long["head"] = json!("h".repeat(250));
    let (code, words) = day.refused(any, long).await;
    assert_eq!(code, "too_long", "{words}");
    day.call(any, pull("Acme/Billing")).await;
    assert_eq!(opened(&read(&day.state())), 2);
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains("--no-maintainer-edit"), "{ran}");

    // GitHub answers nothing: neither opens one.
    day.change(|s| s["fails"] = json!("error connecting to api.github.com"));
    for function in [create, any] {
        let (code, words) = day.refused(function, pull("acme/shop")).await;
        assert_eq!(code, "github_error", "{words}");
    }
    day.change(|s| s["fails"] = Value::Null);
    assert_eq!(opened(&read(&day.state())), 2);
    let info = day.call("github::info", json!({})).await;
    assert_eq!(info["repository_rules"], true);
}

/// A mistake in the lists asks more often, never less.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_whole_rules_a_person_is_asked_everywhere() {
    for config in [
        json!({}),
        json!({ "repository_rules": { "ask": [] } }),
        json!({ "repository_rules": { "refuse": ["acme/mailer"] } }),
        json!({ "repository_rules": { "ask": ["acme/gone"], "refuse": [] } }),
        json!({ "repository_rules": { "ask": [], "refuse": ["nobody/*"] } }),
        json!({ "repository_rules": { "ask": ["billing"], "refuse": [] } }),
    ] {
        let day = Day::with(config.clone(), &RULES).await;
        let (code, words) = day.refused("github::pr::create", pull("acme/shop")).await;
        assert_eq!(code, "ask_first", "{config}: {words}");
        assert_eq!(opened(&read(&day.state())), 0);
        day.call("github::pr::create-any", pull("acme/shop")).await;
        assert_eq!(opened(&read(&day.state())), 1);
    }
    let empty = json!({ "repository_rules": { "ask": [], "refuse": [] } });
    let day = Day::with(empty, &RULES).await;
    day.call("github::pr::create", pull("acme/shop")).await;
}

/// What the lists say now counts, whoever tells the worker or not: a change, a
/// list written wrong, and a configuration worker that is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_lists_are_read_for_every_call() {
    let rules = json!({ "ask": [], "refuse": [] });
    let day = Day::with(json!({ "repository_rules": rules }), &RULES).await;
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    let whole = read(&day.folder.path().join("config.yaml"));
    let with = |ask: Value| {
        let mut config = whole.clone();
        config["repository_rules"]["ask"] = ask;
        *day.engine.configuration.lock().unwrap() = Some(config);
    };
    day.call(create, pull("acme/shop")).await;
    with(json!(["acme/shop"]));
    day.refused_as("ask_first", create, pull("acme/shop")).await;
    day.call(create, pull("acme/docs")).await;
    // Written wrong: also what was open before asks.
    for ask in [json!("acme/shop"), json!([7]), json!({ "acme/shop": true })] {
        with(ask);
        day.refused_as("ask_first", create, pull("acme/docs")).await;
        day.refused_as("rules_unreadable", any, pull("acme/docs"))
            .await;
        // What else the worker was told still holds.
        let view = json!({ "repo": "acme/shop", "number": 482, "body": "Seen" });
        day.call("github::pr::comment", view).await;
    }
    with(json!([]));
    day.call(create, pull("acme/docs")).await;
    // Nothing stored: no list, as before the first one.
    *day.engine.configuration.lock().unwrap() = Some(Value::Null);
    day.refused_as("ask_first", create, pull("acme/docs")).await;
    day.call(any, pull("acme/docs")).await;
    *day.engine.configuration.lock().unwrap() = None;
    day.refused_as("ask_first", create, pull("acme/docs")).await;
    day.refused_as("rules_unreadable", any, pull("acme/docs"))
        .await;
}

/// The lists are of the host gh itself uses; `refuse` holds everywhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_host_of_its_own_a_person_is_asked() {
    let config = json!({
        "allowed_hosts": ["ghe.example.com"],
        "repository_rules": { "ask": [], "refuse": ["acme/mailer"] },
    });
    let day = Day::with(config, &RULES).await;
    let there = |name: &str| pull(&format!("ghe.example.com/acme/{name}"));
    let (create, any) = ("github::pr::create", "github::pr::create-any");
    let (code, words) = day.refused(create, there("shop")).await;
    assert_eq!(code, "ask_first", "{words}");
    for function in [create, any] {
        let (code, words) = day.refused(function, there("mailer")).await;
        assert_eq!(code, "takes_none", "{words}");
    }
    day.call(any, there("shop")).await;
    let ran = day.runs().pop().unwrap().to_string();
    assert!(ran.contains(r#""-R","ghe.example.com/acme/shop""#), "{ran}");
}

/// The lists alone do nothing, and there is no second function.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_the_flag_nothing_changes() {
    let rules = json!({ "ask": ["acme/shop"], "refuse": ["acme/*"] });
    let day = Day::new(json!({ "repository_rules": rules })).await;
    day.call("github::pr::create", pull("acme/shop")).await;
    let runs = day.runs();
    assert!(!runs.iter().any(|run| run[1] == "graphql"), "{runs:?}");
    assert!(!json!(runs).to_string().contains("maintainer"), "{runs:?}");
    let info = day.call("github::info", json!({})).await;
    assert_eq!(info["repository_rules"], false);
    assert!(!day.engine.has("github::pr::create-any"));
}

/// approval-gate takes a describer only when it is marked read_only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_function_to_ask_about_has_a_line_for_the_person() {
    let day = Day::with(json!({}), &RULES).await;
    let call = json!({ "arguments": pull("acme/billing") });
    let said = day.call("github::pr::create-any::describe", call).await;
    assert_eq!(
        said["summary"],
        r#"GitHub: open a pull request in "acme/billing" into its default branch from "fix/it": "Fix it", "It was broken.""#
    );
    let describer = "github::pr::create-any::describe";
    let asks = day.engine.metadata_of("github::pr::create-any");
    assert_eq!(asks["approval_describe"], describer);
    assert_eq!(day.engine.metadata_of(describer)["read_only"], true);
    let open = day.engine.metadata_of("github::pr::create");
    assert_eq!(open["approval_describe"], Value::Null);
}
