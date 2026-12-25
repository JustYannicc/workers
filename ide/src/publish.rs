//! `shell::scm::next` and `shell::scm::publish`: commit, push and open a pull
//! request as one action.
//!
//! It runs here and not in a page, so it goes on when the page is closed, every
//! device sees how far it is, and an agent gets the same answers as a person.
//! It stops where a person has to decide: before a push to the default branch
//! or to an address nobody pushed to from here, before a commit that holds a
//! secret, before it sits on somebody else's commits. The person says yes by
//! starting it again with `allow`.
//!
//! What must hold in every change to it:
//! - Nothing is ever pushed by force, and no hook is skipped.
//! - It does what was `seen`, or nothing.
//! - What is done stays done. `next` says what is left.
//! - No answer, event, error or log line has a sign-in in an address.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use iii_sdk::errors::Error;
use iii_sdk::{
    AddedHook, IIIClient, Match, ObserveRejection, Observer, RegisterFunction, RemovedHook,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod act;
mod address;
mod base;
mod caller;
mod changes;
mod checkout;
mod commit;
mod forge;
mod git;
mod lines;
mod plan;
mod run;
mod runs;
mod scratch;
mod secrets;
mod settings;
mod sync;
mod texts;
mod trace;
mod unexpected;
mod wire;
mod workers;

use crate::code::state::ResolverCell;
use crate::config::ShellConfig;
use crate::configuration::AppState;
use crate::events::INVALID_PATH;
use crate::exec::error::ExecError;
use crate::telemetry::record_call;
use changes::Changed;
use checkout::{Checkout, Of, Place};
use plan::{Look, Situation};
use run::Job;
use runs::{Listener, Report, Runs};
use settings::Remote;
use wire::{
    Allow, Doing, NextRequest, NextResponse, PublishChanged, PublishRequest, PublishResponse,
    PublishStatus, RemoteInfo, State, StatusRequest, Step,
};
use workers::Workers;

pub const NEXT_FN: &str = "shell::scm::next";
pub const PUBLISH_FN: &str = "shell::scm::publish";
pub const STATUS_FN: &str = "shell::scm::publish-status";
pub const ON_CHANGED_FN: &str = "shell::scm::on-publish-changed";

#[derive(Clone)]
pub struct Publisher {
    runs: Runs,
    workers: Arc<dyn Workers>,
    listener: Arc<dyn Listener>,
}

impl Publisher {
    fn new(workers: Arc<dyn Workers>, listener: Arc<dyn Listener>) -> Self {
        Self {
            runs: Runs::default(),
            workers,
            listener,
        }
    }

    /// `shell::scm::next`. Writes nothing.
    async fn next(
        &self,
        cfg: Arc<ShellConfig>,
        req: NextRequest,
    ) -> Result<NextResponse, ExecError> {
        let checkout = Checkout::open(&cfg, &req.path, req.fs_scope.as_ref()).await?;
        let (place, of_a_new_one, changed) = tokio::try_join!(
            Place::read(&checkout, Of::Here),
            Place::aim(&checkout, Of::New),
            Changed::read(&checkout)
        )
        .map_err(unreadable)?;
        let workers = self.workers.as_ref();
        let situation = Situation::read(&checkout, workers, place, changed, Look::Ahead).await;
        let files: Vec<_> = situation.changed.files.iter().collect();
        let steps = situation.left(files.len(), None);
        let next = situation.next(&steps);
        let stops = situation.stops(&steps, &files, None);
        let place = &situation.place;
        let address = place.push.as_ref().map(Remote::address);
        let opens_into = place.opens_into();
        let elsewhere = of_a_new_one.push.as_ref().map(Remote::address);
        let into_elsewhere = of_a_new_one.opens_into();
        let changes = situation
            .changed
            .wire(place.branch.as_deref(), place.head.as_deref());
        Ok(NextResponse {
            root: checkout.path(),
            branch: place.branch.clone(),
            head: place.head.clone(),
            default_branch: place.default_branch.clone(),
            remote: place.push.as_ref().map(|push| RemoteInfo {
                name: push.name.clone(),
                address: push.address(),
                host: push.first().and_then(|address| address.host.clone()),
                scope: push.first().and_then(|address| address.scope.clone()),
            }),
            new_branch_address: elsewhere.filter(|there| Some(there) != address.as_ref()),
            new_branch_opens_into: into_elsewhere
                .filter(|there| Some(there) != opens_into.as_ref()),
            opens_into,
            ahead: place.ahead,
            behind: place.behind,
            changes,
            next,
            pull_request: situation.pull_request.clone(),
            stops,
        })
    }

    /// `shell::scm::publish`. Starts a run and answers at once.
    async fn publish(
        &self,
        cfg: Arc<ShellConfig>,
        req: PublishRequest,
        by_agent: bool,
    ) -> Result<PublishResponse, ExecError> {
        if by_agent && req.allow.iter().any(|yes| *yes != Allow::DefaultBranch) {
            return Err(ExecError::new(
                "not_for_agents",
                "only the person can allow sensitive_files, new_address, others_commits or \
                 unexpected_files, in the console: leave them out of allow and tell the person \
                 what it stops at",
            ));
        }
        let Some(seen) = req.seen.clone() else {
            return Err(ExecError::new(
                "seen_missing",
                "seen is missing: call shell::scm::next and pass its branch, head, \
                 changes.fingerprint, remote.address and opens_into as seen",
            ));
        };
        let checkout = Checkout::open(&cfg, &req.path, req.fs_scope.as_ref()).await?;
        let of = match req.new_branch {
            Some(_) => Of::New,
            None => Of::Here,
        };
        let place = Place::aim(&checkout, of).await.map_err(unreadable)?;
        let wants = |step| req.steps.as_ref().is_none_or(|steps| steps.contains(&step));
        if wants(Step::Push) && place.push.is_some() && seen.address.is_none() {
            return Err(ExecError::new(
                "address_missing",
                "seen.address is missing: pass remote.address of shell::scm::next, or \
                 new_branch_address when there is one and new_branch is passed, so that whoever \
                 says yes sees where the push goes",
            ));
        }
        let can_be_opened = place.on_default != Some(true)
            && place
                .base_address()
                .is_some_and(|base| base.host.is_some() && base.scope.is_some());
        if wants(Step::Open) && can_be_opened && seen.opens_into.is_none() {
            return Err(ExecError::new(
                "opens_into_missing",
                "seen.opens_into is missing: pass opens_into of shell::scm::next, or \
                 new_branch_opens_into when there is one and new_branch is passed, so that \
                 whoever says yes sees where the pull request goes",
            ));
        }
        if let Some(name) = req.new_branch.as_deref().map(str::trim)
            && !name.is_empty()
        {
            let good = act::is_branch_name(&checkout, name).await;
            if !good.map_err(unreadable)? {
                return Err(ExecError::new(
                    "bad_branch_name",
                    format!("{name:?} can't be the name of a branch"),
                ));
            }
            let there = checkout.commit(&format!("refs/heads/{name}")).await;
            if there.map_err(unreadable)?.is_some() {
                return Err(ExecError::new(
                    "branch_exists",
                    format!("there is a branch {name} already: name another one"),
                ));
            }
        }

        let status = PublishStatus {
            id: format!("pub_{}", uuid::Uuid::new_v4().simple()),
            path: checkout.path(),
            branch: seen.branch.clone(),
            state: State::Running,
            step: Doing::Check,
            done: Vec::new(),
            commit: None,
            pushed: None,
            open: None,
            pull_request: None,
            open_at: None,
            stop: None,
            session_id: req.session_id.clone(),
            started_at_ms: crate::jobs::now_ms(),
            ended_at_ms: None,
        };
        let id = status.id.clone();
        if let Err(running) = self.runs.start(&checkout.top, status.clone()) {
            return Ok(PublishResponse { id: running });
        }
        let report = Report {
            runs: self.runs.clone(),
            top: checkout.top.clone(),
            listener: self.listener.clone(),
        };
        let job = Job {
            checkout,
            request: req,
            seen,
            cfg,
            workers: self.workers.clone(),
            report: report.clone(),
        };
        // On its own: the caller, and the page behind it, may be gone by now.
        tokio::spawn(async move {
            report.listener.changed(&status).await;
            if let Err(error) = tokio::spawn(job.run()).await {
                tracing::error!(%error, "a publish run broke off");
                report.broke_off().await;
            }
        });
        Ok(PublishResponse { id })
    }

    /// `shell::scm::publish-status`. `None`: this checkout had no run.
    async fn status(
        &self,
        cfg: Arc<ShellConfig>,
        req: StatusRequest,
        by_agent: bool,
    ) -> Result<Option<PublishStatus>, ExecError> {
        let scope = req.fs_scope.as_ref();
        let status = match (&req.id, &req.path) {
            (Some(id), _) => {
                let status = self.runs.by_id(id).ok_or_else(|| {
                    ExecError::new(
                        "no_such_run",
                        "no such run: only the last one of a checkout is kept, for a day and \
                         until the worker restarts. shell::scm::next says what is left to do",
                    )
                })?;
                if scope.is_some() {
                    Checkout::open(&cfg, &status.path, scope).await?;
                }
                Some(status)
            }
            (None, Some(path)) => {
                let checkout = Checkout::open(&cfg, path, scope).await?;
                self.runs.of(&checkout.top)
            }
            (None, None) => return Err(ExecError::new("S210", "pass id or path")),
        };
        Ok(status.map(|status| PublishStatus {
            // An agent may ask without asking the person, so it doesn't learn
            // which chats there are.
            session_id: status.session_id.filter(|_| !by_agent),
            ..status
        }))
    }
}

fn unreadable(why: String) -> ExecError {
    ExecError::new(
        "S216",
        format!("the checkout can't be read: {}", address::clean(&why)),
    )
}

/// An observer's args: the runs of one checkout, or of all.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct PublishChangedArgs {
    /// Any folder in the checkout. Left out: every checkout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Which checkout each observer of one checkout follows, by observer id.
#[derive(Clone)]
struct Observers {
    tops: Arc<Mutex<HashMap<String, PathBuf>>>,
    resolver: ResolverCell,
}

impl Observers {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, PathBuf>> {
        self.tops.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn add(&self, id: &str, args: PublishChangedArgs) -> Result<(), ObserveRejection> {
        self.lock().remove(id);
        let Some(path) = args.path else {
            return Ok(());
        };
        let resolver = self.resolver.read().await.clone();
        let asked = path.clone();
        let top = tokio::task::spawn_blocking(move || {
            let folder = resolver
                .resolve(&asked)
                .map_err(|error| error.to_string())?;
            crate::git_events::discover(&folder)
                .map(|layout| layout.top)
                .ok_or_else(|| "it is in no git checkout".to_string())
        })
        .await
        .unwrap_or_else(|error| Err(error.to_string()))
        .map_err(|why| {
            ObserveRejection::new(
                INVALID_PATH,
                format!("{ON_CHANGED_FN} can't follow {path}: {why}"),
            )
        })?;
        self.lock().insert(id.to_string(), top);
        Ok(())
    }

    /// Whether observer `id` hears of a run in the checkout the event names.
    fn wants(&self, id: &str, event: &Value) -> bool {
        match self.lock().get(id) {
            None => true,
            Some(top) => event["path"].as_str() == Some(&*top.to_string_lossy()),
        }
    }
}

impl AddedHook for Observers {
    async fn on_added(&self, obs: Observer) -> Result<(), ObserveRejection> {
        self.add(obs.id(), obs.args()?).await
    }
}

impl RemovedHook for Observers {
    async fn on_removed(&self, obs: Observer) {
        self.lock().remove(obs.id());
    }
}

pub fn register(iii: &IIIClient, state: &AppState, resolver: ResolverCell) {
    let publisher = Publisher::new(Arc::new(iii.clone()), Arc::new(iii.clone()));
    {
        let (publisher, st) = (publisher.clone(), state.clone());
        iii.register_function(
            NEXT_FN,
            RegisterFunction::new_async(move |req: NextRequest| {
                let (publisher, st) = (publisher.clone(), st.clone());
                record_call(NEXT_FN, async move {
                    let cfg = { st.runtime.read().await.config.clone() };
                    publisher.next(cfg, req).await.map_err(Error::from)
                })
            })
            .description(
                "What is left to do with the git checkout `path` is in, to commit, push and open \
                 a pull request: { next } is commit_push_open, commit_push, commit, push_open, \
                 push, open, pull or none, with branch, head, remote (its address without any \
                 sign-in), opens_into, new_branch_address and new_branch_opens_into when a new \
                 branch would go elsewhere, ahead, behind, changes (files, added, removed, \
                 fingerprint), the branch's pull_request, and stops: what shell::scm::publish \
                 would stop at. Writes nothing and doesn't ask the git remote, so ahead and \
                 behind are of the last fetch or push. Errors return { code, message }: \
                 not_a_repository, S211 no such folder, S215/S220 outside the allowed folders, \
                 S216 git couldn't be used.",
            ),
        );
    }
    {
        let (publisher, st) = (publisher.clone(), state.clone());
        iii.register_function(
            PUBLISH_FN,
            RegisterFunction::new_async(move |req: PublishRequest| {
                let (publisher, st) = (publisher.clone(), st.clone());
                record_call(PUBLISH_FN, async move {
                    // Here, in the handler's own task.
                    let by_agent = caller::is_agent(req.fs_scope.as_ref());
                    let cfg = { st.runtime.read().await.config.clone() };
                    publisher
                        .publish(cfg, req, by_agent)
                        .await
                        .map_err(Error::from)
                })
            })
            .description(
                "Commit, push and open a pull request in one go: everything shell::scm::next says \
                 is left, or only `steps`. Pass what it said as `seen` { branch, head, \
                 fingerprint, address, opens_into }; anything else there by now stops it. Returns \
                 { id } at once and goes on by itself: observe shell::scm::on-publish-changed or \
                 ask shell::scm::publish-status. Without message, title and body they are written \
                 from the changes. new_branch makes a branch from here first (empty: named after \
                 the changes), never one that the remote has already. It never forces a push and \
                 skips no hook. It stops before the step it is about, and what is done stays done: \
                 default_branch, sensitive_files, new_address, others_commits and unexpected_files \
                 go on when `allow` names them, of which an agent can only pass default_branch. \
                 One run per checkout: a second call gets the running one's id. Errors return { \
                 code, message }: seen_missing, address_missing, opens_into_missing, \
                 not_for_agents, bad_branch_name, branch_exists, not_a_repository, S211, \
                 S215/S220, S216.",
            ),
        );
    }
    {
        let st = state.clone();
        iii.register_function(
            STATUS_FN,
            RegisterFunction::new_async(move |req: StatusRequest| {
                let (publisher, st) = (publisher.clone(), st.clone());
                record_call(STATUS_FN, async move {
                    let by_agent = caller::is_agent(req.fs_scope.as_ref());
                    let cfg = { st.runtime.read().await.config.clone() };
                    publisher
                        .status(cfg, req, by_agent)
                        .await
                        .map_err(Error::from)
                })
            })
            .description(
                "How far a shell::scm::publish is, or how it ended: by its `id`, or the last one \
                 of the checkout `path` is in (null when there was none). { state } is running, \
                 done, stopped (a person has to decide, see stop) or failed (a step went wrong, \
                 see stop), with step, done, commit, pushed, open, pull_request. Kept in memory \
                 for a day: after a restart of the worker it is gone (no_such_run), and \
                 shell::scm::next says what is left.",
            ),
        );
    }
    register_changed(iii, resolver);
}

fn register_changed(iii: &IIIClient, resolver: ResolverCell) {
    let observers = Observers {
        tops: Arc::default(),
        resolver,
    };
    let matching = observers.clone();
    iii.on_observer_added_for(ON_CHANGED_FN, observers.clone())
        .on_observer_removed_for(ON_CHANGED_FN, observers)
        .on_observation_match_for(
            ON_CHANGED_FN,
            Match::predicate(move |obs, call| matching.wants(obs.id(), &call.input)),
        );
    iii.register_function(
        ON_CHANGED_FN,
        RegisterFunction::new(|event: Value| Ok::<_, Error>(event))
            .request_format(schema::<PublishChanged>())
            .response_format(schema::<PublishChanged>())
            .description(
                "Called each time a shell::scm::publish gets further or ends, with { id, path, \
                 state, step }: ask shell::scm::publish-status for the rest. Observe with args \
                 { path } naming any folder in a checkout, or without for every checkout \
                 (INVALID_PATH when it is in none).",
            )
            .args_format::<PublishChangedArgs>()
            .private(),
    );
}

fn schema<T: JsonSchema>() -> Value {
    let root = schemars::r#gen::SchemaGenerator::default().into_root_schema_for::<T>();
    serde_json::to_value(root).expect("schema serializes")
}

#[cfg(all(test, unix))]
mod tests;
