//! `claude-code::harness::fork`: a copy of a conversation (`session::fork`), before
//! its first turn.
//!
//! The worker has nothing to copy: the model, the effort and the account come with
//! each turn, and what the person allowed "in this conversation" stays with the
//! original. The first turn finds no transcript, so it starts a session that is owed
//! the earlier messages (`earlier.rs`).

use crate::cli::surface::{ForkRequest, ForkResponse};
use crate::cli::worker::Worker;

impl Worker {
    pub fn on_fork(&self, request: &ForkRequest) -> Result<ForkResponse, String> {
        if request.from_session_id.is_empty() || request.from_session_id == request.session_id {
            return Err("from_session_id names the conversation the copy was made from".into());
        }
        match self.with(&request.session_id, |_| ()) {
            Some(()) => Err("this copy is already in use".into()),
            None => Ok(ForkResponse::Forked),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::folder::tests::moving;

    // Prevents: a conversation that already runs taken for a new copy, whose agent
    // would then be told nothing of what came before.
    #[tokio::test]
    async fn only_a_conversation_that_never_ran_is_taken_on() {
        let root = tempfile::tempdir().unwrap();
        let w = moving(root.path(), "[]");
        let ask = |copy: &str, from: &str| {
            w.on_fork(&ForkRequest {
                session_id: copy.into(),
                from_session_id: from.into(),
            })
        };
        assert_eq!(ask("c2", "c1"), Ok(ForkResponse::Forked));
        ask("c1", "c2").unwrap_err();
        ask("c2", "c2").unwrap_err();
        ask("c2", "").unwrap_err();
    }
}
