//! What a person calls this worker's functions.

use github::config::Config;
use github::configuration;
use github::events::{ON_CALLED_FN, register_on_called};
use github::functions::own::{ASKED, GISTS, TABLE};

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

const READS: [&str; 37] = [
    "github::gist::revisions",
    "github::gist::comments",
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
    "github::ref::view",
    "github::search::code",
    "github::search::issues",
    "github::search::prs",
    "github::search::repos",
    "github::setup::webhooks-status",
    // Events, which nobody calls.
    "github::on-called",
];

/// These write nothing, and a person is asked all the same: the address of a secret gist
/// is all that it takes to read it.
const ASKED_TO_READ: [&str; 2] = ["github::gist::list", "github::gist::view"];

/// One function for all repositories, on purpose: the README's limits name them.
const WHOLE: [&str; 11] = [
    "github::pr::viewed",
    "github::pr::watch",
    "github::pr::unwatch",
    "github::pr::recover",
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
        .map(|row| row.any)
        .chain(GISTS.iter().map(|pair| pair.any))
        .chain(ASKED)
        .map(|id| format!("{id}::describe"))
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
    // A person is always asked, with a line of its own.
    known.extend(ASKED);
    known.extend(TABLE.iter().flat_map(|row| [row.id, row.any]));
    known.extend(GISTS.iter().flat_map(|pair| [pair.id, pair.any]));
    known.extend(ASKED_TO_READ);
    known.extend(describers.iter().map(String::as_str));
    // Also what is internal: an approval policy sees its name all the same.
    let undecided: Vec<_> = registered
        .keys()
        .filter(|id| !known.contains(&id.as_str()))
        .collect();
    assert!(undecided.is_empty(), "{undecided:?}");
    let pairs = TABLE.iter().map(|row| [row.id, row.any]);
    let pairs = pairs.chain(GISTS.iter().map(|pair| [pair.id, pair.any]));
    for id in pairs.flatten() {
        assert!(registered.contains_key(id), "{id} is not there");
    }
    for id in ASKED {
        let asks = &registered[id];
        assert!(
            registered.contains_key(&format!("{id}::describe")),
            "{asks:?}"
        );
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
