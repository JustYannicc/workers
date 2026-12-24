//! Registers what a page needs to work on one pull request or issue: the
//! writes of [`super::pulls`], [`super::people`] and [`super::comments`].

use iii_sdk::IIIClient;

use super::comments::{self, DeleteRequest, DeleteResponse, ReactRequest};
use super::people::{self, ReviewersRequest, ReviewersResponse};
use super::pr::{EDIT_DESC, EDIT_ID, EditRequest, edit_args};
use super::pulls::{self, PullRequest, ResolveRequest, TurnRequest, UpdateRequest};
use super::{FunctionSpec, TextResponse, register_text, register_write, spec};
use crate::configuration::ConfigCell;
use crate::events::{CalledEmitter, summarize_args};
use crate::repo::Repo;

/// What `github::on-called` hears of a call: the number, what was done, and
/// the repository.
fn heard(number: u64, what: &str, repo: &Repo) -> (String, String) {
    (format!("#{number} {what}"), repo.as_str().to_string())
}

/// Keep in lockstep with [`catalog`].
pub(super) fn register(iii: &IIIClient, cell: &ConfigCell, emitter: &CalledEmitter) {
    register_write(
        iii,
        cell,
        emitter,
        (EDIT_ID, EDIT_DESC),
        |r: &EditRequest| (summarize_args(&edit_args(r)), r.repo.as_str().into()),
        |cfg, r| async move { people::edit_pull(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (pulls::CLOSE_ID, pulls::CLOSE_DESC),
        |r: &TurnRequest| heard(r.number, "close", &r.repo),
        |cfg, r| async move { pulls::turn(&cfg, &r, false).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (pulls::REOPEN_ID, pulls::REOPEN_DESC),
        |r: &TurnRequest| heard(r.number, "reopen", &r.repo),
        |cfg, r| async move { pulls::turn(&cfg, &r, true).await },
    );
    register_text(
        iii,
        cell,
        emitter,
        pulls::READY_ID,
        pulls::READY_DESC,
        pulls::ready_args,
    );
    register_text(
        iii,
        cell,
        emitter,
        pulls::DRAFT_ID,
        pulls::DRAFT_DESC,
        pulls::draft_args,
    );
    register_write(
        iii,
        cell,
        emitter,
        (pulls::UPDATE_ID, pulls::UPDATE_DESC),
        |r: &UpdateRequest| heard(r.number, "update branch", &r.repo),
        |cfg, r| async move { pulls::update(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (people::REVIEWERS_ID, people::REVIEWERS_DESC),
        |r: &ReviewersRequest| heard(r.number, "reviewers", &r.repo),
        |cfg, r| async move { people::reviewers(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (pulls::LEAVE_ID, pulls::LEAVE_DESC),
        |r: &PullRequest| heard(r.number, "leave the queue", &r.repo),
        |cfg, r| async move { pulls::leave(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (pulls::RESOLVE_ID, pulls::RESOLVE_DESC),
        |r: &ResolveRequest| {
            let what = if r.resolved { "resolve" } else { "unresolve" };
            heard(r.number, what, &r.repo)
        },
        |cfg, r| async move { pulls::resolve(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (comments::EDIT_ID, comments::EDIT_DESC),
        |r: &comments::EditRequest| heard(r.number, "edit a comment", &r.repo),
        |cfg, r| async move { comments::edit(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (comments::DELETE_ID, comments::DELETE_DESC),
        |r: &DeleteRequest| heard(r.number, "delete a comment", &r.repo),
        |cfg, r| async move { comments::delete(&cfg, &r).await },
    );
    register_write(
        iii,
        cell,
        emitter,
        (comments::REACT_ID, comments::REACT_DESC),
        |r: &ReactRequest| heard(r.number, "react", &r.repo),
        |cfg, r| async move { comments::react(&cfg, &r).await },
    );
}

/// `github::pr::edit` stands where it always did.
pub(super) fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<TurnRequest, TextResponse>(pulls::CLOSE_ID, pulls::CLOSE_DESC),
        spec::<TurnRequest, TextResponse>(pulls::REOPEN_ID, pulls::REOPEN_DESC),
        spec::<PullRequest, TextResponse>(pulls::READY_ID, pulls::READY_DESC),
        spec::<PullRequest, TextResponse>(pulls::DRAFT_ID, pulls::DRAFT_DESC),
        spec::<UpdateRequest, TextResponse>(pulls::UPDATE_ID, pulls::UPDATE_DESC),
        spec::<ReviewersRequest, ReviewersResponse>(people::REVIEWERS_ID, people::REVIEWERS_DESC),
        spec::<PullRequest, TextResponse>(pulls::LEAVE_ID, pulls::LEAVE_DESC),
        spec::<ResolveRequest, TextResponse>(pulls::RESOLVE_ID, pulls::RESOLVE_DESC),
        spec::<comments::EditRequest, TextResponse>(comments::EDIT_ID, comments::EDIT_DESC),
        spec::<DeleteRequest, DeleteResponse>(comments::DELETE_ID, comments::DELETE_DESC),
        spec::<ReactRequest, TextResponse>(comments::REACT_ID, comments::REACT_DESC),
    ]
}

/// The GraphQL documents, for `reads::documents`.
pub(crate) fn documents() -> Vec<(&'static str, String)> {
    vec![
        ("pull state", pulls::STATE_QUERY.into()),
        ("pull queue", pulls::QUEUE_QUERY.into()),
        ("leave queue", pulls::LEAVE_MUTATION.into()),
        ("thread", pulls::THREAD_QUERY.into()),
        ("resolve", pulls::resolve_mutation(true)),
        ("unresolve", pulls::resolve_mutation(false)),
        ("comment", comments::COMMENT_QUERY.into()),
        ("reacted", comments::REACTED_QUERY.into()),
        ("edit comment", comments::EDITS[0].1.into()),
        ("edit review", comments::EDITS[1].1.into()),
        ("edit line comment", comments::EDITS[2].1.into()),
        ("delete comment", comments::DELETES[0].1.into()),
        ("delete line comment", comments::DELETES[1].1.into()),
        ("react", comments::react_mutation(true)),
        ("react back", comments::react_mutation(false)),
    ]
}
