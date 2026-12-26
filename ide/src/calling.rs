//! Which chat a call to this worker comes from.

use iii_calling_chat::{Call, SESSION_STAMP, calling_chat};

/// The chat this call comes from by the harness's word, `None` for a console
/// page, a person or a shell. Nothing a caller claims counts here.
///
/// Call it in the handler's task: a spawned one has no invocation.
pub(crate) fn calling() -> Option<String> {
    let call = iii_sdk::current_invocation();
    let stamp = call
        .as_ref()
        .and_then(|call| call.metadata.as_ref()?.get(SESSION_STAMP)?.as_str());
    calling_chat(Call {
        stamp,
        baggage: call.as_ref().and_then(|call| call.baggage.as_deref()),
        input: None,
    })
}

/// [`calling`], for a function the harness also puts the session on: `stamped`
/// is its `session_id`, which the harness overwrites, so it goes first. A call
/// that reaches this worker through another one (a pipe's step) has no stamp.
pub(crate) fn caller(stamped: Option<&str>) -> Option<String> {
    stamped
        .map(str::trim)
        .filter(|session| !session.is_empty())
        .map(str::to_string)
        .or_else(calling)
}

/// Where the harness names the chat whose OWN turn makes the call
/// (`OWN_TURN_STAMP` in `harness/src/clients/engine.rs`).
const OWN_TURN_STAMP: &str = "__harness_own_turn";

/// The chat whose own turn makes this call. The one answer here a right may
/// rest on: the harness gives it only to calls its turn loop runs, in the
/// call's metadata, which an agent can't set. [`calling`] also names the chat
/// of a call another agent made through the harness, by that agent's word.
pub(crate) fn own_turn() -> Option<String> {
    iii_sdk::current_invocation()?
        .metadata?
        .get(OWN_TURN_STAMP)?
        .as_str()
        .filter(|session| !session.is_empty())
        .map(str::to_string)
}
