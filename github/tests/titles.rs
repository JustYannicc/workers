//! What a person calls this worker's functions.

use github::config::Config;
use github::configuration;
use github::events::{ON_CALLED_FN, register_on_called};
use github::functions::own::TABLE;

/// What the worker registers with `--repository-rules`.
async fn all() -> iii_function_titles::Functions {
    iii_function_titles::registered(async |iii| {
        let cell = configuration::config_cell(Config::default());
        github::token::install(&iii);
        configuration::observe_config_changes(&iii, cell.clone());
        let called = register_on_called(&iii);
        github::functions::register_all(&iii, &cell, &called, true);
        github::reads::register_all(&iii, &cell);
        github::webhooks::register(&iii, &cell).await;
        github::ui::register(&iii);
        github::native_ui::register(&iii)
    })
    .await
}

#[tokio::test]
async fn every_public_function_has_a_title() {
    let registered = all().await;
    assert!(registered.contains_key(ON_CALLED_FN), "{registered:?}");
    assert_eq!(iii_function_titles::problems(&registered), [""; 0]);
}

/// What an agent may call without asking, and the describers, which change nothing:
/// no more and no less. For those that run gh, `repo_host.rs` sees that they write
/// nothing to GitHub.
#[tokio::test]
async fn what_only_reads_is_marked_and_nothing_else() {
    let mut reads: Vec<&str> = include_str!("../iii-permissions.yaml")
        .lines()
        .filter_map(|line| line.strip_prefix("  - "))
        .filter(|id| id.starts_with("github::"))
        .collect();
    reads.sort_unstable();
    let registered = all().await;
    let marked = registered
        .iter()
        .filter(|(_, metadata)| metadata["read_only"] == true)
        .map(|(id, _)| id.as_str());
    let (describers, marked): (Vec<&str>, Vec<&str>) =
        marked.partition(|id| id.ends_with("::describe"));
    assert_eq!(marked, reads);
    let all: Vec<&str> = registered
        .keys()
        .map(String::as_str)
        .filter(|id| id.ends_with("::describe"))
        .collect();
    assert_eq!(describers, all);
}

const READS: [&str; 34] = [
    "github::pending",
    "github::item",
    "github::info",
    "github::repo::list",
    "github::repo::view",
    "github::repo::overview",
    "github::repo::recent",
    "github::repo::options",
    "github::repo::choices",
    "github::pr::list",
    "github::pr::view",
    "github::pr::checks",
    "github::pr::attention",
    "github::pr::diff",
    "github::pr::files",
    "github::pr::artifacts",
    "github::pr::artifact",
    "github::pr::artifact-media",
    "github::pr::watch-status",
    "github::pr::event-detail",
    "github::issue::list",
    "github::issue::view",
    "github::run::list",
    "github::run::view",
    "github::run::failed-log",
    "github::workflow::list",
    "github::release::list",
    "github::release::view",
    "github::search::code",
    "github::search::issues",
    "github::search::prs",
    "github::search::repos",
    "github::setup::webhooks-status",
    // Events, which nobody calls.
    "github::on-called",
];

/// One function for all repositories, on purpose: the README's limits name them.
const WHOLE: [&str; 15] = [
    "github::pr::revert",
    "github::pr::dismiss-review",
    "github::pr::viewed",
    "github::pr::watch",
    "github::pr::unwatch",
    "github::pr::recover",
    "github::workflow::run",
    "github::release::create",
    "github::api",
    "github::exec",
    "github::setup::enable-http-listener",
    "github::setup::enable-webhooks",
    "github::webhooks::receive",
    "github::webhooks::tunnel-changed",
    "github::webhooks::maintain",
];

/// A new function reads, has a row, or has none on purpose: an approval policy
/// goes by the name, so somebody has to decide.
#[tokio::test]
async fn every_write_has_a_row_or_none_on_purpose() {
    let registered = all().await;
    // Events and hooks of iii, and the lines for a person.
    let describers: Vec<String> = TABLE
        .iter()
        .map(|row| format!("{}::describe", row.any))
        .collect();
    let mut known = vec![
        "github::on-config-change",
        "github::on-secret-change",
        "github::webhooks::process",
        "github::native-ui",
        "github::ui-content",
        "github::configuration-id",
        "github::pr::create-any::describe",
        "github::pr::create",
        "github::pr::create-any",
        "github::pr::merge",
        "github::pr::merge::describe",
        "github::pr::merge-any",
        "github::pr::merge-any::describe",
        "github::pr::on-event",
    ];
    known.extend(READS);
    known.extend(WHOLE);
    known.extend(TABLE.iter().flat_map(|row| [row.id, row.any]));
    known.extend(describers.iter().map(String::as_str));
    // Also what is internal: an approval policy sees its name all the same.
    let undecided: Vec<_> = registered
        .keys()
        .filter(|id| !known.contains(&id.as_str()))
        .collect();
    assert!(undecided.is_empty(), "{undecided:?}");
    for row in &TABLE {
        for id in [row.id, row.any] {
            assert!(registered.contains_key(id), "{id} is not there");
        }
    }
    let readme = include_str!("../README.md");
    let limits = readme.split("### Limits of the flag").nth(1).unwrap();
    let limits = limits.split("\n### ").next().unwrap();
    for id in WHOLE {
        let group = id.rsplit_once("::").unwrap().0;
        let is_named = limits.contains(id) || limits.contains(&format!("{group}::*"));
        assert!(is_named, "{id} is not in the limits");
    }
}
