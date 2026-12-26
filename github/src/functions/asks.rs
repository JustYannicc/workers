//! The functions of this worker that a person decides one call at a time, by
//! `iii-person-approval`. They ask whatever `--repository-rules` says, and with it
//! they change nothing in a repository on `repository_rules.refuse`.

use std::time::Duration;

use iii_person_approval::{Asks, CallOf, NOTHING, Whole, Yes, answer, describe, mark};
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::OnceCell;

use super::line::Held;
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
    /// Who knows the lists, when they are in force.
    lists: Option<IIIClient>,
    /// Where the token is known, with that token; and what tells the account.
    one: OnceCell<(Config, String)>,
}

impl Here {
    fn new(cfg: Config, repo: Repo, lists: Option<IIIClient>) -> Self {
        let one = OnceCell::new();
        Self {
            cfg,
            repo,
            lists,
            one,
        }
    }

    async fn first(&self) -> Result<&(Config, String), Error> {
        let resolve = || async {
            let mut cfg = self.cfg.clone();
            if let Token::Value(value) = token::installed().token(&cfg.token).await? {
                cfg.token = value;
            }
            let account = who::account_now(&cfg, self.repo.parts().0).await?;
            if let Some(iii) = &self.lists {
                rules::refuse_saying(iii, &cfg, &self.repo, NOTHING).await?;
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
    ) -> Result<(), Error> {
        let at = Address::from(&self.repo);
        let mut args = args(["api", "--method", method, &at.path(what)]);
        push_host(&mut args, at.host.as_deref());
        let (cfg, first) = self.first().await?;
        if who::account_now(cfg, self.repo.parts().0).await?.key != *first {
            return Err(failure(
                "account_changed",
                "Nothing was changed. gh signed in as somebody else meanwhile; ask again.",
            ));
        }
        was_done(gh::run(cfg, &args, None, None).await)
    }
}

/// What became of a change. Once gh runs, only an answer of GitHub's says that
/// nothing was done, or that gh never got there.
fn was_done(ran: Result<GhOutcome, GhError>) -> Result<(), Error> {
    let unknown = || {
        failure(
            OUTCOME_UNKNOWN,
            "GitHub did not say whether it was done. Read how it is now before you ask again.",
        )
    };
    let out = match ran {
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
    match out.exit_code {
        Some(0) => Ok(()),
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
    let here = Here::new(cfg, repo, has_lists.then(|| client.clone()));
    answer::<F>(client, &here, whole).await
}

/// What a person reads of it: that it is refused, where the lists say so.
async fn described<F: AsksHere>(client: &IIIClient, held: Held, has_lists: bool) -> Value {
    if has_lists
        && let Ok(call) = serde_json::from_value::<CallOf<F>>(held.arguments.clone())
        && let Ok(Some((_, why))) =
            tokio::time::timeout(WITHIN, rules::refusal_by_name(client, F::repo(&call.act))).await
    {
        return json!({ "summary": format!("{}: refused, whatever you say. {why}", F::SERVICE) });
    }
    describe::<F>(held.arguments)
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
    let describer = move |held: Held| {
        let client = client.clone();
        async move { Ok::<_, Error>(described::<F>(&client, held, has_lists).await) }
    };
    iii.register_function(
        F::DESCRIBE,
        RegisterFunction::new_async(describer)
            .description(format!(
                "Describes a call of {} in one line, for the person who approves it. Changes nothing and asks GitHub nothing.",
                F::ID
            ))
            .metadata(json!({ "internal": true, "read_only": true })),
    );
}

/// Runs `$run::<Function>` for each of them. A new one is entered here.
macro_rules! each_that_asks {
    ($run:ident($($arg:expr),*)) => {
        $run::<crate::functions::collaborators::Remove>($($arg),*);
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

fn add_ids<F: AsksHere>(all: &mut Vec<(&'static str, &'static str)>) {
    all.push((F::ID, F::DESCRIBE));
}

/// Each function that asks, and its describer.
pub fn ids() -> Vec<(&'static str, &'static str)> {
    let mut all = Vec::new();
    each_that_asks!(add_ids(&mut all));
    all
}

#[cfg(test)]
mod tests {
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
            Ok(()) => "done".to_string(),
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
