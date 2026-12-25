//! What is left to do in a checkout, and what stops it.

use super::changes::{Changed, File, sensitive, tangled};
use super::checkout::{Checkout, Of, Place};
use super::forge::{Forge, Found};
use super::wire::{Next, PullRequest, Step, Stop, StopCode};
use super::workers::Workers;

/// Everything that decides it, read once.
pub(super) struct Situation {
    pub place: Place,
    pub changed: Changed,
    in_the_middle_of: Option<&'static str>,
    pub forge: Option<Forge>,
    /// The branch's open pull request, or the one merged with this commit.
    pub pull_request: Option<PullRequest>,
    look: Look,
}

/// Who wants to know.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    /// `next`, from what this clone knows.
    Ahead,
    /// A run, after it asked the remote.
    Last,
}

impl Situation {
    pub async fn read(
        checkout: &Checkout,
        workers: &dyn Workers,
        place: Place,
        changed: Changed,
        look: Look,
    ) -> Self {
        let forge = Forge::of(workers, &place)
            .await
            .filter(|forge| forge.can_open(&place));
        let mut situation = Self {
            in_the_middle_of: checkout.in_the_middle_of(),
            place,
            changed,
            forge,
            pull_request: None,
            look,
        };
        let place = &situation.place;
        // Without a branch on the remote there is nothing to ask about. When the
        // host doesn't answer, a run asks again before it opens one.
        if let Some(forge) = &situation.forge
            && situation.is_beside_the_default()
            && place.remote_head.is_some()
            && let Found::One(one) = forge.find(workers, checkout, place).await
        {
            situation.pull_request = Some(one);
        }
        situation
    }

    /// Whether it is another branch than the default one. When this clone doesn't
    /// know which that is, a run will find out and stop if it has to, so `next`
    /// asks nobody about it.
    fn is_beside_the_default(&self) -> bool {
        match self.place.on_default {
            Some(on_default) => !on_default,
            None => self.look == Look::Ahead,
        }
    }

    /// The steps that are left, or those of them that are `wanted`.
    pub fn left(&self, files: usize, wanted: Option<&[Step]>) -> Vec<Step> {
        let wants = |step| wanted.is_none_or(|wanted| wanted.contains(&step));
        let place = &self.place;
        let commit = files > 0 && wants(Step::Commit);
        let push = place.push.is_some() && (commit || place.ahead > 0) && wants(Step::Push);
        let has_one = self
            .pull_request
            .as_ref()
            .is_some_and(|one| one.is_open() || !(commit || place.ahead > 0));
        let open = self.forge.is_some()
            && self.is_beside_the_default()
            && !has_one
            && (push || (place.remote_head.is_some() && place.own > 0))
            && wants(Step::Open);
        [
            commit.then_some(Step::Commit),
            push.then_some(Step::Push),
            open.then_some(Step::Open),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The one word for what is left.
    pub fn next(&self, steps: &[Step]) -> Next {
        let place = &self.place;
        if (place.branch.is_none() && place.of != Of::New) || self.is_busy() {
            return Next::None;
        }
        if place.behind > 0 {
            return if place.ahead == 0 {
                Next::Pull
            } else {
                Next::None
            };
        }
        let has = |step| steps.contains(&step);
        match (has(Step::Commit), has(Step::Push), has(Step::Open)) {
            (true, true, true) => Next::CommitPushOpen,
            (true, true, false) => Next::CommitPush,
            (true, false, _) => Next::Commit,
            (false, true, true) => Next::PushOpen,
            (false, true, false) => Next::Push,
            (false, false, true) => Next::Open,
            (false, false, false) => Next::None,
        }
    }

    fn is_busy(&self) -> bool {
        self.in_the_middle_of.is_some() || self.changed.conflicts
    }

    /// What stops `steps`, in the order a person settles it. `wanted` are the
    /// steps somebody named.
    pub fn stops(&self, steps: &[Step], files: &[&File], wanted: Option<&[Step]>) -> Vec<Stop> {
        let mut stops = Vec::new();
        self.stops_of_the_checkout(steps, wanted, &mut stops);
        if steps.contains(&Step::Commit) {
            stops.extend(tangled(files, &self.changed.files));
            stops.extend(sensitive(files.iter().copied()));
        }
        if steps.contains(&Step::Push) {
            self.stops_of_the_push(steps, &mut stops);
        }
        stops
    }

    fn stops_of_the_checkout(
        &self,
        steps: &[Step],
        wanted: Option<&[Step]>,
        stops: &mut Vec<Stop>,
    ) {
        let place = &self.place;
        if self.is_busy() {
            let said = match self.in_the_middle_of {
                Some(what) => {
                    format!("A {what} isn't finished here. Finish it or give it up first.")
                }
                None => "Some files here are in conflict. Settle that first.".to_string(),
            };
            stops.push(Stop::new(StopCode::MergeRunning, said));
        }
        if place.branch.is_none() && place.of != Of::New {
            stops.push(Stop::new(
                StopCode::Detached,
                "No branch is checked out here. Make one first.",
            ));
        }
        let wants = |step| wanted.is_some_and(|wanted| wanted.contains(&step));
        if place.push.is_none() && (steps.is_empty() || wants(Step::Push) || wants(Step::Open)) {
            stops.push(Stop::new(
                StopCode::NoRemote,
                "This repository has no remote to push to.",
            ));
        } else if steps.is_empty() && stops.is_empty() {
            stops.push(Stop::new(StopCode::NothingToDo, self.nothing_to_do()));
        }
    }

    fn nothing_to_do(&self) -> String {
        let place = &self.place;
        let branch = place.branch.as_deref().unwrap_or("The new branch");
        match (place.behind, &place.push) {
            (behind @ 1.., Some(push)) => format!(
                "{} of {} has {} to pull first.",
                branch,
                push.name,
                commits(behind)
            ),
            _ if place.ahead > 0 => {
                format!("{branch} has {} to push first.", commits(place.ahead))
            }
            _ => format!("{branch} is up to date. There is nothing to do."),
        }
    }

    fn stops_of_the_push(&self, steps: &[Step], stops: &mut Vec<Stop>) {
        let place = &self.place;
        let Some(push) = &place.push else {
            return;
        };
        let branch = place.branch.as_deref().unwrap_or_default();
        if place.behind > 0 {
            let there = commits(place.behind);
            let said = if place.ahead > 0 {
                format!(
                    "Both have something new: {branch} here has {}, and on {} it has {there}. \
                     Bring them together first. Nothing is pushed by force.",
                    commits(place.ahead),
                    push.name,
                )
            } else {
                format!("{branch} on {} has {there} to pull first.", push.name)
            };
            stops.push(Stop::new(StopCode::Diverged, said));
        }
        if !self.is_beside_the_default() {
            let verb = if steps.contains(&Step::Commit) {
                "commit to it and push it"
            } else {
                "push it"
            };
            let message = match place.on_default {
                Some(_) => format!("{branch} is the default branch. This would {verb}."),
                None => format!(
                    "It isn't known which branch of {} is the default one. {branch} could be it, \
                     and this would {verb}.",
                    push.name
                ),
            };
            stops.push(Stop::new(StopCode::DefaultBranch, message));
        }
        if place.new_address {
            let address = push.address();
            let mut stop = Stop::new(
                StopCode::NewAddress,
                format!("iii hasn't pushed from here to {address} yet."),
            );
            stop.address = Some(address);
            stops.push(stop);
        }
        if !place.others.is_empty() {
            let mut stop = Stop::new(
                StopCode::OthersCommits,
                format!(
                    "{branch} on {} has commits by {}. This would push on top of them.",
                    push.name,
                    super::changes::some(&place.others)
                ),
            );
            stop.people = place.others.clone();
            stops.push(stop);
        }
        let unexpected = &place.unexpected.files;
        if !unexpected.is_empty() {
            let mut stop = Stop::new(
                StopCode::UnexpectedFiles,
                format!(
                    "What would be pushed has files in it that nobody chose: {}.",
                    super::changes::some(unexpected)
                ),
            );
            stop.files = unexpected.clone();
            stops.push(stop);
        }
    }
}

fn commits(count: u32) -> String {
    match count {
        1 => "1 commit".to_string(),
        count => format!("{count} commits"),
    }
}
