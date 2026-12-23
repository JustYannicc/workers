//! Asks a connected server one small question, to learn whether it still
//! takes the credential it is signed in with.
use schemars::JsonSchema;
use serde::Serialize;

use super::{
    Arc, CallFailure, Conn, Duration, Manager, Peer, Renew, RoleClient, Server, State, now_ms,
    renewed, retry_after_secs,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    /// The server answered `tools/list` with this credential.
    Answered,
    /// It refused the credential, or there is none: someone has to sign in.
    SignInRefused,
    /// A 403 with a challenge: this sign-in lacks a permission.
    AccountRefused,
    /// A 403 that says nothing more. A firewall or a rate limit can answer
    /// so too: ask again before believing it.
    Forbidden,
    /// It wants to be paid first.
    Unpaid,
    /// No usable answer. Says nothing about the credential.
    Unanswered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Checked {
    pub outcome: CheckOutcome,
    /// Unix milliseconds of the answer, or of giving up on one.
    pub at: u64,
    /// How long the server asked to be left alone, when it named a time.
    pub retry_after_secs: Option<u64>,
}

impl Manager {
    pub async fn check(&self, name: &str) -> Result<Checked, String> {
        // Not held while asking: a slow server must not hold up the others.
        let server = self.servers.lock().await.get(name).cloned();
        let server = server.ok_or_else(|| format!("no MCP server named `{name}` is configured"))?;
        let (outcome, wait) = server.check().await;
        Ok(Checked {
            outcome,
            at: now_ms(),
            retry_after_secs: wait.map(|wait| wait.as_secs()),
        })
    }
}

impl Server {
    /// Only a refused credential changes the server's state, as it would for
    /// a call. An outage does not: the session stays, and the next call finds
    /// out for itself.
    async fn check(&self) -> (CheckOutcome, Option<Duration>) {
        let conn = self.peer.read().unwrap().clone();
        let Some(mut conn) = conn.filter(|conn| self.serves(conn)) else {
            return (self.without_session(), None);
        };
        let asked = self.list_signed_in(&mut conn).await;
        // Signed out, signed in again or connected again meanwhile: the
        // answer is about a session that is gone.
        if !self.serves(&conn) {
            return (self.without_session(), None);
        }
        let Err(failure) = asked else {
            return (CheckOutcome::Answered, None);
        };
        match failure {
            CallFailure::LoginRequired
            | CallFailure::CredentialRejected { .. }
            | CallFailure::NoSignIn => {
                self.request_failed(failure);
                (CheckOutcome::SignInRefused, None)
            }
            CallFailure::InsufficientScope { .. } => (CheckOutcome::AccountRefused, None),
            CallFailure::Forbidden => (CheckOutcome::Forbidden, None),
            CallFailure::PaymentRequired(_) => (CheckOutcome::Unpaid, None),
            CallFailure::RateLimited { retry_after } => (
                CheckOutcome::Unanswered,
                retry_after_secs(retry_after.as_deref()),
            ),
            _ => (CheckOutcome::Unanswered, None),
        }
    }

    /// One page of tools. rmcp sends a request without a token when it has
    /// none left, and some servers list their tools to anyone, so first: is
    /// there one to send?
    async fn list_signed_in(&self, conn: &mut Arc<Conn>) -> Result<(), CallFailure> {
        // As long as a call: rmcp may renew the token within this request, and
        // cut off there the new one could be lost.
        let limit = self.timings.call;
        if let Some(auth) = conn.auth.clone() {
            renewed(auth, Renew::IfDue, limit).await?;
        }
        let list = |peer: Peer<RoleClient>| async move { peer.list_tools(None).await };
        self.ask(conn, limit, list).await.map(drop)
    }

    /// Whether `conn` is the session the server is ready on.
    fn serves(&self, conn: &Arc<Conn>) -> bool {
        let current = self.peer.read().unwrap();
        self.status.borrow().state == State::Ready
            && current.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn))
    }

    fn without_session(&self) -> CheckOutcome {
        match self.status.borrow().state {
            State::NeedsLogin | State::AuthFailed => CheckOutcome::SignInRefused,
            _ => CheckOutcome::Unanswered,
        }
    }
}
