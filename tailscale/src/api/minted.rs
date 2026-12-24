//! What a call just created at Tailscale, and what becomes of it when its
//! credential cannot be stored: nobody holds the value then, and Tailscale
//! never shows it again, so it is deleted, or named when that fails.

use reqwest::Method;
use serde_json::Value;

use super::{Api, Request, secrets, segment};

/// Something an admin API answer says was created.
#[derive(Debug, PartialEq, Eq)]
pub struct Minted {
    /// How an error names it: `key k123`.
    what: String,
    after: After,
}

#[derive(Debug, PartialEq, Eq)]
enum After {
    /// The path that deletes it.
    Delete(String),
    /// It stays, for the reason given: deleting it would take more than this call made.
    Stays(&'static str),
}

impl Minted {
    /// From the path of the POST that created it and the answer, as the API's own description
    /// names the ids (<https://api.tailscale.com/api/v2>, read 24 December 2026).
    pub fn from_answer(path: &str, answer: &Value) -> Self {
        let id = |field: &str| {
            answer
                .get(field)
                .and_then(Value::as_str)
                .and_then(|id| segment(field, id).ok())
        };
        let delete = |kind: &str, id: Option<String>, base: String| match id {
            Some(id) => Self {
                what: format!("{kind} {id}"),
                after: After::Delete(format!("{base}/{id}")),
            },
            None => Self {
                what: format!("the new {kind}"),
                after: After::Stays("the answer did not say its id, so look for it there"),
            },
        };
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        match parts.as_slice() {
            ["tailnet", tailnet, "keys"] => {
                delete("key", id("id"), format!("/tailnet/{tailnet}/keys"))
            }
            ["tailnet", tailnet, "oauth-apps"] => delete(
                "OAuth app",
                id("id"),
                format!("/tailnet/{tailnet}/oauth-apps"),
            ),
            ["tailnet", _, "webhooks"] => {
                delete("webhook", id("endpointId"), "/webhooks".to_string())
            }
            // The webhook was there before.
            ["webhooks", webhook, "rotate"] => Self {
                what: format!("webhook {webhook}"),
                after: After::Stays("it has a new secret nobody holds, so rotate it again"),
            },
            // The answer may name a tailnet that already existed, with everything in it.
            ["organizations", _, "tailnets"] => Self {
                what: id("id")
                    .map_or_else(|| "the tailnet".to_string(), |id| format!("tailnet {id}")),
                after: After::Stays("a tailnet is never deleted unasked, so check it there"),
            },
            _ => Self {
                what: "what the call created".to_string(),
                after: After::Stays("look for it there"),
            },
        }
    }

    /// It is as it should be without a credential: leave it, and name it.
    pub fn leave(self) -> Self {
        Self {
            after: After::Stays("it has no credential to store"),
            ..self
        }
    }

    /// Deletes it where it can be, and says what is left at Tailscale.
    pub async fn undo(&self, api: &Api) -> String {
        self.delete(api).await.unwrap_or_else(|left| left)
    }

    /// `Ok` when it is gone from Tailscale, `Err` when it is or may still be there; both in words.
    async fn delete(&self, api: &Api) -> Result<String, String> {
        let what = &self.what;
        match &self.after {
            After::Delete(path) => {
                match api.send(Request::new(Method::DELETE, path.clone())).await {
                    Ok(_) => Ok(format!("{what} was deleted at Tailscale again")),
                    Err(error) => {
                        tracing::warn!(%what, %error, "created at Tailscale, not stored, and not deleted");
                        Err(format!(
                            "{what} could not be deleted at Tailscale ({error}) and may still be valid there: delete it by hand"
                        ))
                    }
                }
            }
            After::Stays(why) => {
                tracing::warn!(%what, "created at Tailscale and its credential not stored");
                Err(format!("{what} stays at Tailscale: {why}"))
            }
        }
    }

    /// Stores its credential as [`secrets::store`] does. When that fails and the value is not
    /// there after all (an answer can be lost after the write landed), it is undone.
    pub async fn keep(
        &self,
        api: &Api,
        name: &str,
        value: &str,
        consumers: &[String],
    ) -> Result<String, String> {
        let error = match secrets::store(api.engine(), name, value, consumers).await {
            Ok(stored) => return Ok(stored),
            Err(error) => error.replace(value, secrets::WITHHELD),
        };
        let reference = format!("secret://{name}");
        let unsure = match secrets::resolve(api.engine(), &reference).await {
            // Also when the name was taken: a call sent again after a broken connection finds what
            // it stored the first time.
            Ok(now) if now == value => {
                tracing::warn!(what = %self.what, "storing its credential answered an error, but it was kept");
                return Ok(reference);
            }
            Ok(_) => false,
            // Taken, most likely by someone else: nothing to say about the name.
            Err(_) if error.starts_with("secret_exists:") => false,
            Err(why) => !says_not_ours(&why),
        };
        // Undone all the same: a credential that may be nobody's is worse than one to make again.
        let undone = self.delete(api).await;
        if !unsure {
            return Err(format!("{error}; {}", undone.unwrap_or_else(|left| left)));
        }
        tracing::warn!(what = %self.what, %reference, gone = undone.is_ok(), "whether its credential was stored could not be asked");
        Err(match undone {
            Ok(gone) => format!(
                "{error}; {gone}. Whether it was stored could not be asked: {reference} may hold this dead credential, so check it before you use the name"
            ),
            Err(left) => format!(
                "{error}; {left}. Whether it was stored could not be asked: look at {reference} first, it may hold the working credential"
            ),
        })
    }
}

/// Whether the refusal to resolve a name proves that this worker's own value is not there: nothing
/// is, or it lists other readers only, which a record of this worker's never does. Its code in
/// brackets, as the engine words it: the text also holds the name, and a backend's inner code.
fn says_not_ours(why: &str) -> bool {
    why.contains("(SECRET_NOT_FOUND)")
        || (why.contains("(SECRET_FORBIDDEN)") && why.contains("not a consumer"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_what_the_call_made_is_deleted() {
        let after = |path: &str, answer: Value| Minted::from_answer(path, &answer).after;
        let delete = |path: &str| After::Delete(path.to_string());
        assert_eq!(
            after("/tailnet/-/keys", json!({"id": "k1"})),
            delete("/tailnet/-/keys/k1")
        );
        assert_eq!(
            after("/tailnet/example.com/oauth-apps/", json!({"id": "a1"})),
            delete("/tailnet/example.com/oauth-apps/a1")
        );
        assert_eq!(
            after(
                "/tailnet/-/webhooks",
                json!({"endpointId": "e1", "id": "x"})
            ),
            delete("/webhooks/e1")
        );
        for (path, answer) in [
            ("/webhooks/e1/rotate", json!({"endpointId": "e1"})),
            (
                "/organizations/o1/tailnets",
                json!({"id": "T1", "alreadyExists": true}),
            ),
            // No id, or one that would lead elsewhere.
            ("/tailnet/-/keys", json!({})),
            ("/tailnet/-/keys", json!({"id": "../devices"})),
        ] {
            assert!(
                matches!(after(path, answer.clone()), After::Stays(_)),
                "{path} {answer}"
            );
        }
    }

    #[test]
    fn only_a_clear_answer_says_the_value_is_not_there() {
        for (why, clear) in [
            (
                "remote error (SECRET_NOT_FOUND): no secret is stored under that reference",
                true,
            ),
            (
                "remote error (SECRET_FORBIDDEN): worker `tailscale` is not a consumer of X",
                true,
            ),
            (
                "remote error (SECRET_FORBIDDEN): the caller could not be identified",
                false,
            ),
            (
                "remote error (BACKEND_ERROR): secret://X_NOT_FOUND (inner_code: SECRET_NOT_FOUND)",
                false,
            ),
            ("remote error (TIMEOUT): secret://X_FORBIDDEN", false),
        ] {
            assert_eq!(says_not_ours(why), clear, "{why}");
        }
    }
}
