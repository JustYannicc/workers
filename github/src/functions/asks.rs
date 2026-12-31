//! The functions of this worker that a person decides one call at a time, by
//! `iii-person-approval`. They ask whatever `--repository-rules` says, and with it
//! they change nothing in a repository on `repository_rules.refuse`.

use std::time::Duration;

use iii_person_approval::{
    Asks, CallOf, NOTHING, Whole, Yes, answer, describe, describer_of, mark, register_describer,
};
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::OnceCell;

use super::{FunctionSpec, rules, spec};
use crate::config::Config;
use crate::configuration::ConfigCell;
use crate::events::{self, CalledEmitter};
use crate::gh::{self, GhError, GhOutcome};
use crate::reads::gh::{Repo as Address, args, classify, failure, push_host};
use crate::reads::who;
use crate::repo::Repo;
use crate::token::{self, Token};

/// The code when nobody knows whether it was done.
const OUTCOME_UNKNOWN: &str = "outcome_unknown";

/// How long a line waits for the lists: a gate has little time for it.
const WITHIN: Duration = Duration::from_millis(300);

/// How one call reaches the repository that it is about: with one sign-in for what
/// is read and for what is changed, though `gh auth switch` or a new secret comes in
/// between, and not at all where `repository_rules.refuse` has it.
pub(crate) struct Here {
    cfg: Config,
    repo: Repo,
    iii: IIIClient,
    /// Whether the lists are in force.
    has_lists: bool,
    /// Where the token is known, with that token; and what tells the account.
    one: OnceCell<(Config, String)>,
}

impl Here {
    fn new(cfg: Config, repo: Repo, iii: IIIClient, has_lists: bool) -> Self {
        let one = OnceCell::new();
        Self {
            cfg,
            repo,
            iii,
            has_lists,
            one,
        }
    }

    /// To ask another worker.
    pub(crate) fn client(&self) -> &IIIClient {
        &self.iii
    }

    /// `token` as it is configured: a reference where it is one.
    pub(crate) fn signs_in_with(&self) -> &str {
        &self.cfg.token
    }

    /// Whether the token that gh signs in with is in `text`.
    pub(crate) async fn has_own_token(&self, text: &str) -> Result<bool, Error> {
        let (cfg, _) = self.first().await?;
        let account = who::account_now(cfg, self.repo.parts().0).await?;
        let own = [Some(cfg.token.clone()), account.token];
        let mut own = own.iter().flatten().map(|own| own.trim());
        Ok(own.any(|own| !own.is_empty() && text.contains(own)))
    }

    async fn first(&self) -> Result<&(Config, String), Error> {
        let resolve = || async {
            let mut cfg = self.cfg.clone();
            if let Token::Value(value) = token::installed().token(&cfg.token).await? {
                cfg.token = value;
            }
            let account = who::account_now(&cfg, self.repo.parts().0).await?;
            if self.has_lists {
                rules::refuse_saying(&self.iii, &cfg, &self.repo, NOTHING).await?;
            }
            Ok::<_, Error>((cfg, account.key))
        };
        self.one.get_or_try_init(resolve).await
    }

    /// For the look.
    pub(crate) async fn to_read(&self) -> Result<&Config, Error> {
        Ok(&self.first().await?.0)
    }

    /// Changes something in the repository, as who the look was made by: `what` is
    /// the path after its name. It uses up the yes, so there is none without one, and
    /// one yes gives one request. An error is one that says for sure that nothing was
    /// done, or [`OUTCOME_UNKNOWN`].
    pub(crate) async fn change(
        &self,
        _yes: Yes<'_>,
        method: &str,
        what: &str,
        body: Option<Value>,
    ) -> Result<Answered, Error> {
        let at = Address::from(&self.repo);
        let mut args = args(["api", "--method", method, &at.path(what), "--include"]);
        push_host(&mut args, at.host.as_deref());
        if body.is_some() {
            args.extend(["--input".to_string(), "-".to_string()]);
        }
        let body = body.map(|body| body.to_string());
        let (cfg, first) = self.first().await?;
        if who::account_now(cfg, self.repo.parts().0).await?.key != *first {
            return Err(failure(
                "account_changed",
                "Nothing was changed. gh signed in as somebody else meanwhile; ask again.",
            ));
        }
        was_done(gh::run(cfg, &args, body, None).await)
    }
}

/// What GitHub answered to a change that it made.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Answered {
    /// `204`, as its first line has it; none when gh didn't pass that on.
    pub status: Option<u16>,
    /// Null when there was nothing, or nothing that can be read.
    pub body: Value,
}

/// Nobody knows whether it was done.
pub(crate) fn unknown() -> Error {
    failure(
        OUTCOME_UNKNOWN,
        "GitHub did not say whether it was done. Read how it is now before you ask again.",
    )
}

/// The status in the headers that gh prints with `--include`, and what is after them.
fn parted(stdout: &str) -> (Option<u16>, &str) {
    if !stdout.starts_with("HTTP/") {
        return (None, stdout);
    }
    let ends = ["\r\n\r\n", "\n\n"].into_iter();
    let mut parts = ends.filter_map(|end| stdout.split_once(end));
    let (headers, body) = parts.next().unwrap_or((stdout, ""));
    let status = headers.split_whitespace().nth(1);
    (status.and_then(|status| status.parse().ok()), body)
}

/// What became of a change. Once gh runs, only an answer of GitHub's says that
/// nothing was done, or that gh never got there.
fn was_done(ran: Result<GhOutcome, GhError>) -> Result<Answered, Error> {
    let mut out = match ran {
        Ok(out) => out,
        // It is the code of every failure around the process, also of those after
        // it began.
        Err(error) if error.code == "spawn_failed" && !error.message.starts_with("spawn ") => {
            return Err(unknown());
        }
        Err(error) => return Err(error.into()),
    };
    if out.timed_out {
        return Err(unknown());
    }
    let said_no = out.stderr.contains("(HTTP 4")
        || out.exit_code == Some(4)
        || out.stderr.contains("error connecting to");
    let (status, body) = parted(&out.stdout);
    let body = body.trim().to_string();
    // The reason of a no is read from what GitHub sent, and not from its headers.
    out.stdout = body;
    match out.exit_code {
        Some(0) => Ok(Answered {
            status,
            body: serde_json::from_str(&out.stdout).unwrap_or_default(),
        }),
        _ if said_no => Err(classify(&out)),
        _ => Err(unknown()),
    }
}

/// One of them. Its call says which repository it is about.
pub(crate) trait AsksHere: Asks<With = Here> {
    const DESC: &'static str;
    fn repo(act: &Self::Act) -> &Repo;
}

/// What observers of `github::on-called` get of such a call: that it ran. Not
/// who it was about, nor GitHub's words.
#[derive(Serialize)]
struct Ran {}

fn told<T>(answer: &Result<T, Error>) -> Result<Ran, Error> {
    match answer {
        Ok(_) => Ok(Ran {}),
        Err(Error::Remote { code, .. }) => Err(Error::Handler(code.clone())),
        Err(_) => Err(Error::Handler("failed".into())),
    }
}

/// A call of `F`. Where the lists refuse it by its name it costs no yes.
async fn answered_by<F: AsksHere>(
    client: &IIIClient,
    cfg: Config,
    whole: Whole<CallOf<F>>,
    has_lists: bool,
) -> Result<F::Done, Error> {
    let repo = F::repo(&whole.call().act).clone();
    if has_lists && let Some((code, why)) = rules::refusal_by_name(client, &repo).await {
        return Err(failure(code, format!("{NOTHING} {why}")));
    }
    let here = Here::new(cfg, repo, client.clone(), has_lists);
    answer::<F>(client, &here, whole).await
}

/// What a person reads of it: that it is refused, where the lists say so.
async fn described<F: AsksHere>(client: &IIIClient, arguments: Value, has_lists: bool) -> String {
    if has_lists
        && let Ok(call) = serde_json::from_value::<CallOf<F>>(arguments.clone())
        && let Ok(Some((_, why))) =
            tokio::time::timeout(WITHIN, rules::refusal_by_name(client, F::repo(&call.act))).await
    {
        return format!("{}: refused, whatever you say. {why}", F::SERVICE);
    }
    describe::<F>(arguments)
}

/// `F` and its describer.
fn register_one<F: AsksHere>(
    iii: &IIIClient,
    cell: &ConfigCell,
    emitter: &CalledEmitter,
    has_lists: bool,
) {
    let (client, cell, emitter) = (iii.clone(), cell.clone(), emitter.clone());
    let handler = move |whole: Whole<CallOf<F>>| {
        let (client, cell, emitter) = (client.clone(), cell.clone(), emitter.clone());
        async move {
            let repo = F::repo(&whole.call().act).as_str().to_string();
            let mut answered = None;
            let ran = async {
                let cfg = Config::clone(&*cell.read().await);
                let done = answered_by::<F>(&client, cfg, whole, has_lists).await;
                // Even one that failed may have changed something.
                crate::reads::forget();
                let said = told(&done);
                answered = Some(done);
                said
            };
            let about = repo.clone();
            let _ = events::run_and_emit(&emitter, F::ID, about, Some(repo), true, ran).await;
            answered.expect("the call ran to its end")
        }
    };
    let mut metadata = crate::titles::metadata(F::ID);
    mark::<F>(&mut metadata);
    iii.register_function(
        F::ID,
        RegisterFunction::new_async(handler)
            .description(F::DESC)
            .metadata(metadata),
    );
    let client = iii.clone();
    register_describer(iii, F::ID, move |arguments| {
        let client = client.clone();
        async move { described::<F>(&client, arguments, has_lists).await }
    });
}

/// Runs `$run::<Function>` for each of them. A new one is entered here.
macro_rules! each_that_asks {
    ($run:ident($($arg:expr),*)) => {
        $run::<crate::functions::collaborators::Remove>($($arg),*);
        $run::<crate::functions::collaborators::Invite>($($arg),*);
        $run::<crate::functions::actions_secrets::Set>($($arg),*);
    };
}

/// `has_lists`: whether `repository_rules` are in force.
pub(crate) fn register(
    iii: &IIIClient,
    cell: &ConfigCell,
    emitter: &CalledEmitter,
    has_lists: bool,
) {
    each_that_asks!(register_one(iii, cell, emitter, has_lists));
}

fn add_spec<F: AsksHere>(all: &mut Vec<FunctionSpec>) {
    all.push(spec::<CallOf<F>, F::Done>(F::ID, F::DESC));
}

/// What a person is asked about every single time.
pub fn catalog() -> Vec<FunctionSpec> {
    let mut all = Vec::new();
    each_that_asks!(add_spec(&mut all));
    all
}

fn add_ids<F: AsksHere>(all: &mut Vec<(&'static str, String)>) {
    all.push((F::ID, describer_of(F::ID)));
}

/// Each function that asks, and its describer.
pub fn ids() -> Vec<(&'static str, String)> {
    let mut all = Vec::new();
    each_that_asks!(add_ids(&mut all));
    all
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn add_loose<F: AsksHere>(all: &mut Vec<String>) {
        let parts = iii_person_approval::loose_parts::<F>().into_iter();
        all.extend(parts.map(|part| format!("{}: {part}", F::ID)));
    }

    #[test]
    fn no_part_of_a_call_takes_a_field_it_does_not_know() {
        let mut all = Vec::new();
        each_that_asks!(add_loose(&mut all));
        assert_eq!(all, [""; 0]);
    }

    #[test]
    fn only_a_clear_no_says_that_nothing_was_done() {
        let ended = |exit_code: Option<i32>, stderr: &str, timed_out| {
            Ok(GhOutcome {
                stdout: String::new(),
                stderr: stderr.into(),
                exit_code,
                duration_ms: 1,
                timed_out,
                stdout_truncated: false,
                stderr_truncated: false,
            })
        };
        let of = |ran| match was_done(ran) {
            Ok(_) => "done".to_string(),
            Err(Error::Remote { code, .. }) => code,
            Err(other) => panic!("{other}"),
        };
        assert_eq!(of(ended(Some(0), "", false)), "done");
        for (ran, wants) in [
            (
                ended(Some(1), "gh: Forbidden (HTTP 403)", false),
                "forbidden",
            ),
            (
                ended(Some(1), "gh: Not Found (HTTP 404)", false),
                "not_found",
            ),
            (ended(Some(4), "gh auth login", false), "not_signed_in"),
            (
                ended(Some(1), "error connecting to api.github.com", false),
                "offline",
            ),
            (ended(Some(1), "gh: HTTP 502", false), OUTCOME_UNKNOWN),
            (ended(Some(1), "unexpected EOF", false), OUTCOME_UNKNOWN),
            (ended(None, "", false), OUTCOME_UNKNOWN),
            (
                ended(None, "gh: Forbidden (HTTP 403)", true),
                OUTCOME_UNKNOWN,
            ),
            (
                Err(GhError::new("spawn_failed", "spawn gh: denied")),
                "spawn_failed",
            ),
            (
                Err(GhError::new("spawn_failed", "wait: gone")),
                OUTCOME_UNKNOWN,
            ),
            (
                Err(GhError::new("spawn_failed", "stdout: gone")),
                OUTCOME_UNKNOWN,
            ),
            (
                Err(GhError::new("spawn_failed", "no stdout pipe")),
                OUTCOME_UNKNOWN,
            ),
            (Err(GhError::new("gh_not_found", "no gh")), "gh_not_found"),
        ] {
            assert_eq!(of(ran), wants);
        }
    }

    #[test]
    fn the_status_is_read_from_the_headers_and_the_rest_from_what_follows() {
        let ended = |exit_code, stdout: &str, stderr: &str| {
            was_done(Ok(GhOutcome {
                stdout: stdout.into(),
                stderr: stderr.into(),
                exit_code: Some(exit_code),
                duration_ms: 1,
                timed_out: false,
                stdout_truncated: false,
                stderr_truncated: false,
            }))
        };
        for (stdout, status, body) in [
            (
                "HTTP/2.0 204 No Content\r\nDate: x\r\n\r\n",
                Some(204),
                json!(null),
            ),
            (
                "HTTP/2.0 201 Created\nA: b\n\n{\"id\":5}",
                Some(201),
                json!({ "id": 5 }),
            ),
            (
                "HTTP/2.0 201 Created\r\nA: b\r\n\r\nno JSON",
                Some(201),
                json!(null),
            ),
            ("HTTP/2.0 204 No Content", Some(204), json!(null)),
            ("", None, json!(null)),
            ("{\"id\":5}", None, json!({ "id": 5 })),
        ] {
            let said = ended(0, stdout, "").unwrap();
            assert_eq!(said, Answered { status, body }, "{stdout:?}");
        }
        // Of a no the reason still comes from the body.
        let no = "HTTP/2.0 422 Unprocessable Entity\r\nA: b\r\n\r\n{\"errors\":[\"The reason\"]}";
        let error = ended(1, no, "gh: Validation Failed (HTTP 422)").unwrap_err();
        assert!(error.to_string().contains("The reason"), "{error}");
        assert!(!error.to_string().contains("HTTP/2.0"), "{error}");
    }

    #[test]
    fn an_observer_learns_that_it_ran_and_no_more() {
        let words = "bo-lee is not there";
        let said = told::<()>(&Err(failure("forbidden", words)));
        let Err(Error::Handler(said)) = said else {
            panic!("it went well");
        };
        assert_eq!(said, "forbidden");
        assert!(told(&Ok(words)).is_ok());
    }
}
