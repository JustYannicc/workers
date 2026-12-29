//! Who made a call: an agent, or somebody else. The harness names the
//! conversation a call is made for, on the call or in the baggage of the
//! turn. Who is behind a call that names none: `person.rs`.

/// Where a call the harness makes for a session by itself names it, as for an
/// agent's observer (`harness/src/clients/engine.rs`).
const SESSION_STAMP: &str = "__harness_session";
/// The baggage of an agent's turn that names its conversation.
const SESSION_BAGGAGE: &str = "iii.session.id";

/// The conversation the running call is made for, as the harness says: on the
/// call itself, or in the baggage of a turn. Read it in the handler's own task:
/// a spawned one without the context sees nothing.
pub fn conversation() -> Option<String> {
    use opentelemetry::baggage::BaggageExt;
    let named = |id: &str| Some(id.trim().to_string()).filter(|id| !id.is_empty());
    let stamped = iii_sdk::current_invocation()
        .and_then(|call| named(call.metadata?.get(SESSION_STAMP)?.as_str()?));
    stamped.or_else(|| {
        let context = opentelemetry::Context::current();
        named(context.baggage().get(SESSION_BAGGAGE)?.as_str())
    })
}

/// Whether the running call is made for a conversation.
pub fn is_agent() -> bool {
    conversation().is_some()
}

/// Runs `call` as one an agent's turn makes. On the test's own thread: the
/// context is this thread's.
#[cfg(test)]
pub(crate) async fn as_agent<F: std::future::Future>(call: F) -> F::Output {
    use opentelemetry::baggage::BaggageExt;
    let context = opentelemetry::Context::current_with_baggage(vec![opentelemetry::KeyValue::new(
        SESSION_BAGGAGE,
        "s-1",
    )]);
    let _guard = context.attach();
    call.await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_call_of_a_conversation_is_an_agents() {
        assert!(!is_agent());
        assert!(as_agent(async { is_agent() }).await);
    }

    /// The harness may rename it: whoever it calls for has to be known.
    #[test]
    fn the_name_is_the_harness_own() {
        let line = format!("pub const SESSION_STAMP: &str = \"{SESSION_STAMP}\";");
        let source = format!(
            "{}/../harness/src/clients/engine.rs",
            env!("CARGO_MANIFEST_DIR")
        );
        let harness = std::fs::read_to_string(&source).expect("the harness beside this worker");
        assert!(harness.contains(&line), "no `{line}` in {source}");
    }
}
