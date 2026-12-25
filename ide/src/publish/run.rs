//! One run of `shell::scm::publish`, from the first look to the pull request.
//!
//! It looks first and writes then: everything a person has to decide, and every
//! text, comes before the first thing that stays. What is done stays done.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::act::{self, failed};
use super::address::clean;
use super::changes::{Changed, File, some};
use super::checkout::{Checkout, Of, Place};
use super::commit::commit;
use super::forge::{Forge, Found};
use super::git::log;
use super::plan::{Look, Situation};
use super::runs::Report;
use super::settings::Remote;
use super::sync::{heads, sync};
use super::texts::{Material, Writer, branch_name, subject};
use super::unexpected;
use super::wire::{Allow, Doing, Opened, PublishRequest, PullRequest, Seen, Step, Stop, StopCode};
use super::workers::Workers;
use crate::config::ShellConfig;

type Run<T> = Result<T, Box<Stop>>;

pub(super) struct Job {
    pub checkout: Checkout,
    pub request: PublishRequest,
    /// What the person saw, or the agent asked them about.
    pub seen: Seen,
    pub cfg: Arc<ShellConfig>,
    pub workers: Arc<dyn Workers>,
    pub report: Report,
}

/// The words of a run. `None` where no step needs them.
#[derive(Default)]
struct Words {
    message: Option<String>,
    pull_request: Option<(String, String)>,
}

impl Job {
    pub async fn run(self) {
        let end = self.go().await;
        self.report.ends(end).await;
    }

    async fn go(&self) -> Run<()> {
        let of = match self.request.new_branch {
            Some(_) => Of::New,
            None => Of::Here,
        };
        let situation = self.look(of).await?;
        let files = situation.changed.chosen(self.request.files.as_deref())?;
        let wanted = self.request.steps.as_deref();
        let steps = situation.left(files.len(), wanted);
        if let Some(stop) = situation
            .stops(&steps, &files, wanted)
            .into_iter()
            .find(|stop| !self.is_allowed(stop.code))
        {
            return Err(Box::new(stop));
        }
        let taken = self.taken(&situation.place).await?;
        if let Some(name) = typed(&self.request.new_branch) {
            is_free(&taken, &name)?;
        }
        let existing = situation.pull_request.clone().filter(PullRequest::is_open);
        self.report
            .did(Doing::Check, |run| {
                run.open = existing.as_ref().map(|_| Opened::Existing);
                run.pull_request = existing;
            })
            .await;

        let commits = steps.contains(&Step::Commit);
        let opens = steps.contains(&Step::Open)
            && situation
                .forge
                .as_ref()
                .is_some_and(|forge| forge.is_served(&situation.place));
        let words = self.write(&situation.place, &files, commits, opens).await?;
        // Writing takes a while, and somebody may have gone on working.
        self.is_still(&situation.changed).await?;

        let mut place = situation.place;
        if place.of == Of::New {
            let name = self.make_branch(&place, &taken, &words).await?;
            place.branch = Some(name);
        }
        if let (true, Some(message)) = (commits, &words.message) {
            self.report.starts(Doing::Commit).await;
            let made = commit(&self.checkout, &place, &files, message).await?;
            let id = made.commit.id.clone();
            self.report
                .did(Doing::Commit, |run| run.commit = Some(made.commit))
                .await;
            // Whatever was allowed: these nobody has seen.
            if !made.unexpected.is_empty() {
                return Err(self.unexpected(&id, made.unexpected).await);
            }
            place.head = Some(id);
        }
        if let (true, Some(push)) = (steps.contains(&Step::Push), &place.push) {
            self.push(&place, push).await?;
        }
        if let (true, Some(forge)) = (steps.contains(&Step::Open), &situation.forge) {
            self.open(&place, forge, words.pull_request.unwrap_or_default())
                .await?;
        }
        Ok(())
    }

    /// The stop after a commit that has more in it than was chosen.
    async fn unexpected(&self, commit: &str, files: Vec<String>) -> Box<Stop> {
        let noted = unexpected::note(&self.checkout, commit, &files).await;
        let after = match noted {
            Ok(()) => "Look at them. Then push all the same, or take them out of it.",
            Err(why) => {
                tracing::warn!(why = %clean(&why), "files nobody chose couldn't be noted");
                "Look at them now: this can't be noted here, so nothing will ask again."
            }
        };
        let mut stop = Stop::new(
            StopCode::UnexpectedFiles,
            format!(
                "The commit is made, and nothing was pushed: it has files in it that nobody \
                 chose, as when a hook adds them: {}. {after}",
                some(&files)
            ),
        );
        stop.files = files;
        Box::new(stop)
    }

    fn wants(&self, step: Step) -> bool {
        let steps = self.request.steps.as_ref();
        steps.is_none_or(|steps| steps.contains(&step))
    }

    fn is_allowed(&self, code: StopCode) -> bool {
        let yes = match code {
            StopCode::DefaultBranch => Allow::DefaultBranch,
            StopCode::SensitiveFiles => Allow::SensitiveFiles,
            StopCode::NewAddress => Allow::NewAddress,
            StopCode::OthersCommits => Allow::OthersCommits,
            StopCode::UnexpectedFiles => Allow::UnexpectedFiles,
            _ => return false,
        };
        self.request.allow.contains(&yes)
    }

    /// Reads everything, here and at the remote, when it is still what was
    /// seen.
    async fn look(&self, of: Of) -> Run<Situation> {
        let mut place = Place::read(&self.checkout, of).await.map_err(no_look)?;
        let changed = Changed::read(&self.checkout).await.map_err(no_look)?;
        let branch = self.checkout.branch().await.map_err(no_look)?;
        self.is_seen(branch.as_deref(), &place, &changed)?;
        if place.push.is_some() && (self.wants(Step::Push) || self.wants(Step::Open)) {
            match sync(&self.checkout, &place).await {
                Ok(there) => place = there,
                // The commit doesn't need the remote, and the push will say
                // why it can't be reached.
                Err(why) => tracing::info!(why = %clean(&why), "the remote couldn't be asked"),
            }
        }
        let workers = self.workers.as_ref();
        Ok(Situation::read(&self.checkout, workers, place, changed, Look::Last).await)
    }

    fn is_seen(&self, branch: Option<&str>, place: &Place, changed: &Changed) -> Run<()> {
        let seen = &self.seen;
        let said = if seen.branch.as_deref() != branch {
            format!(
                "{} is checked out here now. Nothing was done.",
                branch.unwrap_or("No branch")
            )
        } else if seen.head != place.head {
            "There is a new commit here. Nothing was done.".to_string()
        } else if seen.fingerprint != changed.fingerprint(branch, place.head.as_deref()) {
            "The changed files are others now. Nothing was done.".to_string()
        } else if let (Some(seen), Some(push)) = (&seen.address, &place.push)
            && *seen != push.address()
        {
            format!(
                "A push would go to {} now. Nothing was done.",
                push.address()
            )
        } else if self.wants(Step::Open)
            && seen.opens_into.is_some()
            && seen.opens_into != place.opens_into()
        {
            format!("{} Nothing was done.", would_open(place))
        } else {
            return Ok(());
        };
        Err(Box::new(Stop::new(StopCode::ChangedMeanwhile, said)))
    }

    /// The names a new branch can't have, also those that only the remote
    /// knows: a push to one of them would move somebody's branch. Empty when no
    /// new one is made.
    async fn taken(&self, place: &Place) -> Run<BTreeSet<String>> {
        let there = match &place.push {
            _ if place.of != Of::New => return Ok(BTreeSet::new()),
            Some(push) => match heads(&self.checkout, push).await {
                Err(why) if self.wants(Step::Push) => {
                    return Err(failed(
                        StopCode::PushFailed,
                        &format!("{} can't be asked which branches it has", push.address()),
                        &why,
                    ));
                }
                there => there.unwrap_or_default(),
            },
            None => BTreeSet::new(),
        };
        act::taken(&self.checkout, place, there)
            .await
            .map_err(no_look)
    }

    async fn is_still(&self, before: &Changed) -> Run<()> {
        let branch = self.checkout.branch().await.map_err(no_look)?;
        let head = self.checkout.commit("HEAD").await.map_err(no_look)?;
        let now = Changed::read(&self.checkout).await.map_err(no_look)?;
        if branch == self.seen.branch && head == self.seen.head && now.state == before.state {
            return Ok(());
        }
        Err(Box::new(Stop::new(
            StopCode::ChangedMeanwhile,
            "Something changed here while the texts were written. Nothing was done.",
        )))
    }

    /// Writes what nobody typed, before anything is committed.
    async fn write(
        &self,
        place: &Place,
        files: &[&File],
        commits: bool,
        opens: bool,
    ) -> Run<Words> {
        let request = &self.request;
        let mut words = Words {
            message: typed(&request.message).filter(|_| commits),
            pull_request: None,
        };
        let (title, body) = (typed(&request.title), request.body.clone());
        let needs_message = commits && words.message.is_none();
        let needs_text = opens && (title.is_none() || body.is_none());
        if !needs_message && !needs_text {
            words.pull_request = title.zip(body).filter(|_| opens);
            return Ok(words);
        }
        self.report.starts(Doing::Write).await;
        let files = if commits { files } else { &[] };
        let material = Material::read(&self.checkout, place, files, needs_text)
            .await
            .map_err(|why| failed(StopCode::CommitFailed, "The change can't be read", &why))?;
        let writer = Writer {
            workers: self.workers.as_ref(),
            settings: &self.cfg.commit_messages,
            fallback_model: request.fallback_model.clone(),
            repository: place
                .base
                .as_ref()
                .and_then(|base| base.first()?.scope.clone()),
        };
        if needs_message {
            let written = writer.commit_message(&material).await.map_err(|why| {
                failed(
                    StopCode::CommitFailed,
                    "The commit message couldn't be written",
                    &why,
                )
            })?;
            words.message = Some(written);
        }
        if needs_text {
            let written = writer
                .pull_request(&material, words.message.as_deref())
                .await
                .map_err(|why| {
                    failed(
                        StopCode::OpenFailed,
                        "The pull request's text couldn't be written",
                        &why,
                    )
                })?;
            words.pull_request = Some((title.unwrap_or(written.0), body.unwrap_or(written.1)));
        } else {
            words.pull_request = title.zip(body).filter(|_| opens);
        }
        self.report.did(Doing::Write, |_| {}).await;
        Ok(words)
    }

    async fn make_branch(
        &self,
        place: &Place,
        taken: &BTreeSet<String>,
        words: &Words,
    ) -> Run<String> {
        self.report.starts(Doing::Branch).await;
        let name = match typed(&self.request.new_branch) {
            Some(name) => name,
            None => {
                let after = match &words.message {
                    Some(message) => subject(message),
                    None => self.last_subject().await,
                };
                let name = branch_name(&after);
                act::free_name(taken, &name).ok_or_else(|| exists(&name))?
            }
        };
        act::branch(&self.checkout, place, &name).await?;
        self.report
            .did(Doing::Branch, |run| run.branch = Some(name.clone()))
            .await;
        Ok(name)
    }

    async fn last_subject(&self) -> String {
        let last = log(&["--max-count=1", "--format=%s"]);
        let last = self.checkout.git.read(last).await;
        last.map(|last| last.line()).unwrap_or_default()
    }

    async fn push(&self, place: &Place, push: &Remote) -> Run<()> {
        self.report.starts(Doing::Push).await;
        let settings = self.checkout.settings().await.map_err(no_look)?;
        let now = self
            .checkout
            .push_remote(&settings, place.branch.as_deref())
            .await
            .map_err(no_look)?;
        let Some(now) = now.map(|now| now.address()) else {
            let said = "There is no remote to push to any more. Nothing was pushed.";
            return Err(Box::new(Stop::new(StopCode::ChangedMeanwhile, said)));
        };
        if now != push.address() {
            let mut stop = Stop::new(
                StopCode::ChangedMeanwhile,
                format!("A push would go to {now} now. Nothing was pushed."),
            );
            stop.address = Some(now);
            return Err(Box::new(stop));
        }
        // Texts and hooks took their time, and the remote may not have answered
        // before: a branch there that this clone doesn't know isn't ours.
        if let (None, Some(name)) = (&place.remote_head, &place.branch) {
            let there = heads(&self.checkout, push).await;
            let there = there.map_err(|why| act::not_pushed(&now, &why))?;
            if let Some(other) = act::in_the_way(&there, name) {
                let mut stop = Stop::new(
                    StopCode::BranchExists,
                    format!(
                        "{now} has a branch {other} that this clone doesn't know. Nothing was \
                         pushed. Fetch it first, or give this one another name."
                    ),
                );
                stop.address = Some(now);
                return Err(Box::new(stop));
            }
        }
        let pushed = act::push(&self.checkout, place, push).await?;
        self.report
            .did(Doing::Push, |run| run.pushed = Some(pushed))
            .await;
        Ok(())
    }

    async fn open(&self, place: &Place, forge: &Forge, words: (String, String)) -> Run<()> {
        self.report.starts(Doing::Open).await;
        let workers = self.workers.as_ref();
        let now = Place::aim(&self.checkout, Of::Here)
            .await
            .map_err(no_look)?;
        if now.opens_into() != place.opens_into() {
            let said = format!("{} Nothing was opened.", would_open(&now));
            return Err(Box::new(Stop::new(StopCode::ChangedMeanwhile, said)));
        }
        // Somebody may have opened one meanwhile.
        let (open, pull_request) = match forge.find(workers, &self.checkout, place).await {
            Found::One(one) if one.is_open() => (Opened::Existing, Some(one)),
            Found::NoWorker => (Opened::Unsupported, None),
            Found::Unknown(why) => {
                return Err(failed(
                    StopCode::OpenFailed,
                    "The host doesn't say whether there is a pull request",
                    &why,
                ));
            }
            _ => match forge.create(workers, place, &words.0, &words.1).await {
                Ok(Some(one)) => (Opened::Created, Some(one)),
                Ok(None) => (Opened::Unsupported, None),
                // It may be there although the call failed.
                Err(why) => match forge.find(workers, &self.checkout, place).await {
                    Found::One(one) if one.is_open() => (Opened::Existing, Some(one)),
                    _ => {
                        return Err(failed(
                            StopCode::OpenFailed,
                            "The pull request couldn't be opened",
                            &why,
                        ));
                    }
                },
            },
        };
        let open_at = match open {
            Opened::Unsupported => forge.page(place),
            _ => None,
        };
        self.report
            .did(Doing::Open, |run| {
                run.open = Some(open);
                run.pull_request = pull_request;
                run.open_at = open_at;
            })
            .await;
        Ok(())
    }
}

/// Where a pull request would go now, as a sentence.
fn would_open(place: &Place) -> String {
    let into = place.opens_into();
    let scope = into.as_ref().and_then(|into| into.scope.as_deref());
    let branch = into.as_ref().and_then(|into| into.branch.as_deref());
    match (scope, branch) {
        (Some(scope), Some(branch)) => {
            format!("A pull request would go into {branch} of {scope} now.")
        }
        (Some(scope), None) => format!("A pull request would go into {scope} now."),
        _ => "A pull request would go elsewhere now.".to_string(),
    }
}

fn is_free(taken: &BTreeSet<String>, name: &str) -> Run<()> {
    match act::in_the_way(taken, name) {
        Some(other) => Err(exists(other)),
        None => Ok(()),
    }
}

fn exists(name: &str) -> Box<Stop> {
    Box::new(Stop::new(
        StopCode::BranchExists,
        format!("There is a branch {name} already. Name another one."),
    ))
}

/// What somebody typed, unless it is blank.
fn typed(text: &Option<String>) -> Option<String> {
    let text = text.as_deref()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn no_look(why: String) -> Box<Stop> {
    failed(
        StopCode::CommitFailed,
        "The checkout can't be read",
        &clean(&why),
    )
}
