//! What a person calls each function, in the iii app and on the registry: the
//! `title` of its metadata. Its description is for agents.

use serde_json::{Value, json};

const TITLES: [(&str, &str); 108] = [
    ("github::pending", "See what waits for you"),
    ("github::item", "Read one pull request or issue"),
    ("github::items::sources", "See which accounts can be listed"),
    (
        "github::items::list",
        "List pull requests or issues everywhere",
    ),
    ("github::items::read", "Read one item and what can be done"),
    ("github::items::files", "Read which files an item changes"),
    (
        "github::items::file",
        "Read a file before or after a change",
    ),
    (
        "github::items::choices",
        "Find people, labels and milestones",
    ),
    (
        "github::items::reports",
        "List what is attached to a pull request",
    ),
    ("github::items::report", "Read one attached report"),
    (
        "github::linked-items::read",
        "See how a chat's linked items stand",
    ),
    (
        "github::linked-items::find",
        "Find the pull requests of a branch",
    ),
    ("github::info", "See which version runs here"),
    ("github::exec", "Run any gh command"),
    ("github::api", "Call any part of GitHub's API"),
    ("github::repo::list", "List someone's repositories"),
    ("github::repo::view", "See what a repository is"),
    ("github::repo::overview", "See what is open in a repository"),
    ("github::repo::recent", "List the repositories you work in"),
    (
        "github::repo::options",
        "List the repositories a widget can show",
    ),
    (
        "github::repo::choices",
        "List a repository's labels and people",
    ),
    (
        "github::repo::templates",
        "See how a new issue should begin",
    ),
    ("github::repo::file", "Read a file as it was at a commit"),
    ("github::commit::files", "See what a commit changes"),
    ("github::pr::list", "List pull requests"),
    ("github::pr::view", "See one pull request"),
    ("github::pr::checks", "See if the checks passed"),
    (
        "github::pr::attention",
        "See what a pull request still needs",
    ),
    ("github::pr::diff", "Read what a pull request changes"),
    ("github::pr::files", "See the files a pull request changes"),
    ("github::pr::viewed", "Mark a file as read"),
    ("github::pr::create", "Open a pull request"),
    ("github::pr::create-any", "Open a pull request, asked first"),
    ("github::pr::edit", "Change a pull request"),
    ("github::pr::comment", "Comment on a pull request"),
    ("github::pr::reply", "Answer a comment on the code"),
    ("github::pr::review", "Approve, or ask for changes"),
    ("github::pr::dismiss-review", "Take back a review"),
    ("github::pr::ready", "Take a pull request out of draft"),
    ("github::pr::merge", "Merge a pull request"),
    (
        "github::pr::disable-auto-merge",
        "Stop a pull request from merging itself",
    ),
    (
        "github::pr::revert",
        "Open a pull request that undoes another",
    ),
    ("github::pr::close", "Close a pull request"),
    ("github::pr::reopen", "Open a pull request again"),
    (
        "github::pr::update-branch",
        "Bring a pull request's branch up to date",
    ),
    ("github::pr::reviewers", "Choose who is asked for a review"),
    ("github::pr::leave-queue", "Leave the merge queue"),
    ("github::pr::resolve", "Resolve a thread on the code"),
    ("github::pr::artifacts", "List a pull request's artifacts"),
    ("github::pr::artifact", "See one artifact"),
    (
        "github::pr::artifact-media",
        "Load a picture, a video or a report",
    ),
    ("github::pr::watch", "Watch a pull request until it ends"),
    ("github::pr::unwatch", "Stop watching a pull request"),
    ("github::pr::watch-status", "See how a watch is going"),
    ("github::pr::event-detail", "Read one event in full"),
    (
        "github::pr::recover",
        "Ask again for events that were missed",
    ),
    ("github::branch::create", "Create a branch"),
    ("github::commit::create", "Commit files to a branch"),
    ("github::issue::list", "List issues"),
    ("github::issue::view", "Read one issue and its comments"),
    ("github::issue::create", "Create an issue"),
    ("github::issue::edit", "Change an issue"),
    ("github::issue::close", "Close an issue"),
    ("github::issue::reopen", "Open an issue again"),
    ("github::issue::comment", "Comment on an issue"),
    ("github::issue::watch", "Watch an issue until it is closed"),
    ("github::issue::unwatch", "Stop watching an issue"),
    (
        "github::issue::watch-status",
        "See how watching an issue is going",
    ),
    ("github::issue::on-event", "Something happened to an issue"),
    ("github::comment::read", "Read one comment whole"),
    ("github::comment::edit", "Change what you said"),
    ("github::comment::delete", "Delete a comment of yours"),
    ("github::comment::react", "React with an emoji"),
    ("github::comment::reactions", "See who reacted how"),
    ("github::run::list", "List the latest workflow runs"),
    ("github::run::view", "See one run, step by step"),
    ("github::run::rerun", "Run a workflow again"),
    ("github::run::cancel", "Stop a run"),
    ("github::run::failed-log", "See why a run failed"),
    ("github::workflow::list", "List a repository's workflows"),
    ("github::workflow::run", "Start a workflow"),
    ("github::release::list", "List releases"),
    ("github::release::view", "Read one release"),
    ("github::release::create", "Create a release"),
    ("github::search::code", "Search code on GitHub"),
    ("github::search::issues", "Search issues on GitHub"),
    ("github::search::prs", "Search pull requests on GitHub"),
    ("github::search::repos", "Search repositories on GitHub"),
    ("github::gist::list", "List your gists"),
    ("github::gist::view", "Read one gist"),
    ("github::gist::create", "Create a gist"),
    ("github::gist::edit", "Change a gist"),
    ("github::gist::delete", "Delete a gist"),
    ("github::gist::revisions", "See a gist's history"),
    ("github::gist::comments", "Read a gist's comments"),
    ("github::gist::comment", "Comment on a gist"),
    ("github::gist::comment::edit", "Change a comment on a gist"),
    (
        "github::gist::comment::delete",
        "Delete a comment on a gist",
    ),
    (
        "github::setup::webhooks-status",
        "See what webhooks still need",
    ),
    (
        "github::setup::enable-http-listener",
        "Turn on the listener for webhooks",
    ),
    ("github::setup::enable-webhooks", "Turn webhooks on or off"),
    ("github::webhooks::receive", "Take in an event from GitHub"),
    (
        "github::webhooks::tunnel-changed",
        "Follow a change of the tunnel",
    ),
    (
        "github::webhooks::maintain",
        "Clean up old watches and events",
    ),
    ("github::items::on-change", "Items in a list changed"),
    ("github::on-called", "A GitHub function ran"),
    (
        "github::on-notification",
        "Something new on GitHub concerns you",
    ),
    (
        "github::pr::on-event",
        "Something happened in a pull request",
    ),
];

/// The functions that only read, whatever they are asked: `read_only` of their
/// metadata, for a policy or a tool list that must not go by the name, and for
/// a live binding of `a2ui`, which may query them. `tests/titles.rs` holds them
/// to `iii-permissions.yaml`.
const READS: [&str; 50] = [
    "github::comment::reactions",
    "github::comment::read",
    "github::commit::files",
    "github::gist::comments",
    "github::gist::revisions",
    "github::info",
    "github::issue::list",
    "github::issue::view",
    "github::issue::watch-status",
    "github::item",
    "github::items::choices",
    "github::items::file",
    "github::items::files",
    "github::items::list",
    "github::items::read",
    "github::items::report",
    "github::items::reports",
    "github::items::sources",
    "github::linked-items::find",
    "github::linked-items::read",
    "github::pending",
    "github::pr::artifact",
    "github::pr::artifact-media",
    "github::pr::artifacts",
    "github::pr::attention",
    "github::pr::checks",
    "github::pr::diff",
    "github::pr::event-detail",
    "github::pr::files",
    "github::pr::list",
    "github::pr::view",
    "github::pr::watch-status",
    "github::release::list",
    "github::release::view",
    "github::repo::choices",
    "github::repo::file",
    "github::repo::list",
    "github::repo::overview",
    "github::repo::recent",
    "github::repo::templates",
    "github::repo::view",
    "github::run::failed-log",
    "github::run::list",
    "github::run::view",
    "github::search::code",
    "github::search::issues",
    "github::search::prs",
    "github::search::repos",
    "github::setup::webhooks-status",
    "github::workflow::list",
];

/// The metadata `function_id` registers with. `tests/titles.rs` fails for one
/// that has no title here.
pub(crate) fn metadata(function_id: &str) -> Value {
    let mut metadata = json!({});
    if let Some((_, title)) = TITLES.iter().find(|(id, _)| *id == function_id) {
        metadata["title"] = json!(title);
    }
    if READS.contains(&function_id) {
        metadata["read_only"] = json!(true);
    }
    metadata
}
