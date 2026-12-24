//! Who this worker is in a workspace: the user and the bot behind its tokens.
//! An agent writes through the same tokens, so their messages are its own.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iii_sdk::errors::Error;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::clients::slack::{TokenKind, auth_test_in};
use crate::config::WorkerConfig;
use crate::deps::Deps;

/// A `secret://` token may be rotated to another account.
const FRESH_FOR: Duration = Duration::from_secs(3600);
/// One of two tokens did not answer.
const PARTIAL_FOR: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Own {
    pub users: BTreeSet<String>,
    pub bots: BTreeSet<String>,
    /// The bot's user, which the bridge answers for.
    pub bot_user: Option<String>,
    pub team_id: Option<String>,
    /// `https://acme.slack.com/`, which links to messages start with.
    pub url: Option<String>,
}

impl Own {
    pub fn wrote(&self, user: Option<&str>, bot_id: Option<&str>) -> bool {
        user.is_some_and(|user| self.users.contains(user))
            || bot_id.is_some_and(|bot| self.bots.contains(bot))
    }

    /// Slack's link to a message. A reply's names its thread too.
    pub fn link(&self, channel: &str, ts: &str, thread_ts: Option<&str>) -> Option<String> {
        let root = self.url.as_deref()?.trim_end_matches('/');
        let mut link = format!("{root}/archives/{channel}/p{}", ts.replace('.', ""));
        if let Some(thread) = thread_ts.filter(|thread| *thread != ts) {
            link.push_str(&format!("?thread_ts={thread}&cid={channel}"));
        }
        Some(link)
    }
}

struct Known {
    tokens: [u8; 32],
    until: Instant,
    own: Arc<Own>,
}

#[derive(Default)]
pub struct OwnCache(Mutex<HashMap<String, Known>>);

impl OwnCache {
    /// Asks Slack once per token, and again after an hour or when the
    /// configured tokens change.
    pub async fn of(
        &self,
        deps: &Deps,
        cfg: &WorkerConfig,
        workspace: &str,
    ) -> Result<Arc<Own>, Error> {
        let ws = cfg.workspace(Some(workspace)).map_err(Error::Handler)?;
        let mut hash = Sha256::new();
        for part in [
            ws.api_base_url,
            ws.bot_token.unwrap_or(""),
            ws.user_token.unwrap_or(""),
        ] {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        let tokens: [u8; 32] = hash.finalize().into();

        let mut cache = self.0.lock().await;
        let known = cache.get(workspace).filter(|known| known.tokens == tokens);
        if let Some(known) = known.filter(|known| Instant::now() < known.until) {
            return Ok(known.own.clone());
        }
        let mut own = Own::default();
        let (mut answered, mut failure) = (false, None);
        let kinds = [
            (TokenKind::Bot, ws.has_bot()),
            (TokenKind::User, ws.has_user()),
        ];
        for (kind, _) in kinds.into_iter().filter(|(_, configured)| *configured) {
            match auth_test_in(deps, cfg, Some(workspace), kind).await {
                Ok(id) => {
                    answered = true;
                    if kind == TokenKind::Bot {
                        own.bot_user = id.user_id.clone();
                    }
                    own.users.extend(id.user_id);
                    own.bots.extend(id.bot_id);
                    own.team_id = own.team_id.or(id.team_id);
                    own.url = own.url.or(id.url);
                }
                Err(e) => failure = Some(e),
            }
        }
        if !answered {
            if let Some(known) = known {
                return Ok(known.own.clone());
            }
            return Err(
                failure.unwrap_or_else(|| Error::Handler("no Slack token configured".into()))
            );
        }
        if let Some(e) = &failure {
            tracing::warn!(error = %e, workspace, "one of two Slack tokens did not say whose it is");
        }
        let fresh = if failure.is_some() {
            PARTIAL_FOR
        } else {
            FRESH_FOR
        };
        let own = Arc::new(own);
        cache.insert(
            workspace.to_string(),
            Known {
                tokens,
                until: Instant::now() + fresh,
                own: own.clone(),
            },
        );
        Ok(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_the_ones_slack_makes() {
        let own = Own {
            url: Some("https://acme.slack.com/".into()),
            ..Own::default()
        };
        assert_eq!(
            own.link("C1", "1700000001.000200", None).unwrap(),
            "https://acme.slack.com/archives/C1/p1700000001000200"
        );
        assert_eq!(
            own.link("C1", "1700000001.000200", Some("1700000000.000100"))
                .unwrap(),
            "https://acme.slack.com/archives/C1/p1700000001000200?thread_ts=1700000000.000100&cid=C1"
        );
        assert_eq!(Own::default().link("C1", "1.2", None), None);
    }
}
