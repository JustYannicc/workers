//! Whether a call comes from an agent.

use crate::fs::FsScope;

/// What the harness puts on the calls of a chat (`SESSION_STAMP` in
/// `harness/src/clients/engine.rs`), and the baggage of its turns.
const SESSION_STAMP: &str = "__harness_session";
const SESSION_BAGGAGE: &str = "iii.session.id";

/// By the harness's word: the folder it scopes a chat's calls to, or the chat
/// it names on the call. Call it in the handler's own task: a spawned one has
/// no invocation.
pub(super) fn is_agent(scope: Option<&FsScope>) -> bool {
    let Some(call) = iii_sdk::current_invocation() else {
        return scope.is_some();
    };
    let stamped = call
        .metadata
        .as_ref()
        .is_some_and(|metadata| metadata.get(SESSION_STAMP).is_some());
    let in_a_turn = call.baggage.as_deref().is_some_and(|baggage| {
        baggage
            .split(',')
            .filter_map(|member| member.split_once('='))
            .any(|(key, value)| key.trim() == SESSION_BAGGAGE && !value.trim().is_empty())
    });
    scope.is_some() || stamped || in_a_turn
}
