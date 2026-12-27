//! `shell::turns::take-back`: what several turns of a session did to files, undone
//! as one change, for a person who goes back in the chat. Asked first, it says for
//! each file what would happen, and why one stays as it is.
//!
//! A file is touched only while it is as one of these turns left it, and only when
//! each of them found it as the one before had left it. What was there before has to be
//! known. What the file watch alone saw may be a person's own edit, made while the
//! agent worked: the answer says so (`maybe_yours`). What it takes away is written
//! down first, as a turn of its own in the history, which `shell::turns::revert`
//! undoes.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::*;

mod disk;
mod sides;

pub(super) use disk::{Mode, Refused, replace};
use disk::{State, is_folder, mode_of, read, remove};
use sides::{Origin, Side};

pub(super) const TAKE_BACK_FN_ID: &str = "shell::turns::take-back";

/// The turns this function adds to the history.
const TAKEN_BACK: &str = "taken_back_";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TakeBackInput {
    pub session_id: String,
    /// The turns whose changes go, in any order.
    pub turn_ids: Vec<String>,
    /// Touch only these, for a person who was shown them; the rest is left.
    #[serde(default)]
    pub paths: Option<Vec<String>>,
    /// Do it. Without it nothing changes, and the answer says what would.
    #[serde(default)]
    pub apply: bool,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TakeBackAction {
    /// The file gets the content it had before these turns.
    Restore,
    /// These turns made the file: it goes.
    Remove,
    /// It is as it was before these turns.
    Nothing,
    /// It stays as it is; `reason` says why.
    Leave,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LeaveReason {
    /// Somebody changed it after these turns, or between two of them.
    ChangedSince,
    /// Something else changed it while one of these turns ran, before the turn's own
    /// first write.
    ChangedMeanwhile,
    /// What it held before isn't known.
    NotKept,
    /// How these turns left it isn't known.
    NotSeen,
    /// It was moved here, and the place it came from stays as it is.
    MovedHere,
    /// It isn't in `paths`.
    NotAsked,
    /// The IDE may not touch it.
    NotAllowed,
    /// It didn't work; `error` says why.
    Failed,
}

#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq, Eq)]
pub struct TakeBackFile {
    pub path: String,
    pub action: TakeBackAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<LeaveReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Only the file watch saw the change: a person who edited the file while the
    /// agent worked may have made it, or a part of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub maybe_yours: bool,
}

impl TakeBackFile {
    fn leave(&mut self, reason: LeaveReason, error: Option<String>) {
        self.action = TakeBackAction::Leave;
        self.reason = Some(reason);
        self.error = error;
    }

    fn acts(&self) -> bool {
        matches!(
            self.action,
            TakeBackAction::Restore | TakeBackAction::Remove
        )
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TakeBackOutput {
    pub session_id: String,
    /// Every file these turns changed, by path. After `apply`, what was done.
    pub files: Vec<TakeBackFile>,
    /// Turns the history doesn't have any more, or not every file of. What they did
    /// to files that aren't listed stays, and a listed file may go back only to where
    /// the first turn that is known found it.
    pub incomplete_turns: Vec<String>,
    /// The turn in the history that holds what was taken away.
    /// `shell::turns::revert` with it undoes this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
}

pub(super) fn register(
    iii: &IIIClient,
    log: &Arc<TurnLog>,
    resolver: &crate::code::state::ResolverCell,
) {
    let (log, resolver) = (log.clone(), resolver.clone());
    iii.register_function(
        TAKE_BACK_FN_ID,
        RegisterFunction::new_async(move |input: TakeBackInput| {
            let (log, resolver) = (log.clone(), resolver.clone());
            async move {
                let resolver = resolver.read().await.clone();
                let allow = |path: &str| {
                    let denied = crate::code::error::err_to_string;
                    resolver.deny_only(path).map(|_| ()).map_err(denied)
                };
                log.take_back(&input, &allow).await
            }
        })
        .description(
            "Undo what several turns did to files, as one change: { session_id, turn_ids }. \
             Without `apply` nothing changes and the answer says for each file what would: \
             restore, remove, nothing, or leave with a reason. A file that changed since is \
             left; maybe_yours says that a person may have made the change. What is taken away becomes a turn of its own (`turn_id`), which \
             shell::turns::revert undoes.",
        ),
    );
}

/// What these turns did to one path, from its first to its last change.
#[derive(Debug)]
struct Chain {
    before: State,
    origin: Option<Origin>,
    mode: Option<Mode>,
    after: State,
    /// Each state one of these turns left it in.
    states: Vec<State>,
    from: Option<String>,
    /// A turn didn't find it as the one before had left it.
    broken: bool,
    meanwhile: bool,
    only_seen: bool,
}

impl Chain {
    fn new(side: Side) -> Self {
        Self {
            before: side.before,
            origin: side.origin,
            mode: side.mode,
            states: vec![side.after.clone()],
            after: side.after,
            from: side.from,
            broken: false,
            meanwhile: side.meanwhile,
            only_seen: side.only_seen,
        }
    }

    fn then(&mut self, side: Side) {
        // What isn't known can't show that nobody was there in between.
        self.broken |= side.before != self.after || side.before == State::Unknown;
        self.states.push(side.after.clone());
        self.after = side.after;
        self.from = self.from.take().or(side.from);
        self.meanwhile |= side.meanwhile;
        self.only_seen |= side.only_seen;
    }

    /// What was taken back before is nobody's own edit.
    fn then_taken_back(&mut self, side: Side) {
        // It took back a turn that isn't asked for, and ended where this one did.
        if side.before != self.after && side.after == self.after {
            return;
        }
        let only_seen = self.only_seen;
        self.then(side);
        self.only_seen = only_seen;
    }

    /// What to do with the path that is `now`.
    fn plan(&self, now: &State) -> (TakeBackAction, Option<LeaveReason>) {
        let leave = |reason| (TakeBackAction::Leave, Some(reason));
        if *now != State::Unknown && *now == self.before {
            return (TakeBackAction::Nothing, None);
        }
        if self.before == State::Unknown {
            return leave(LeaveReason::NotKept);
        }
        if self.broken {
            return leave(LeaveReason::ChangedSince);
        }
        if self.meanwhile {
            return leave(LeaveReason::ChangedMeanwhile);
        }
        // As any of these turns left it: then nobody's words are in it.
        if *now == State::Unknown || !self.states.contains(now) {
            return leave(match self.after {
                State::Unknown => LeaveReason::NotSeen,
                _ => LeaveReason::ChangedSince,
            });
        }
        match self.before {
            State::Missing => (TakeBackAction::Remove, None),
            _ => (TakeBackAction::Restore, None),
        }
    }
}

/// One file about to change: how it is now, and the record of it that brings it back.
struct Step {
    now: State,
    mode: Option<u32>,
    record: FileRecord,
}

/// The step at `path`, where a [`State::Holds`] is in the store.
async fn step(path: &str, now: State, before: &State) -> Step {
    let revision = |state: &State| match state {
        State::Holds(revision) => Some(revision.clone()),
        _ => None,
    };
    let kind = match (&now, before) {
        (State::Missing, _) => "created",
        (_, State::Holds(_)) => "modified",
        _ => "deleted",
    };
    let at = now_ms();
    Step {
        mode: mode_of(path).await,
        record: FileRecord {
            path: path.to_string(),
            root: None,
            kind: kind.to_string(),
            cause: TAKE_BACK_FN_ID.to_string(),
            first_seen: at,
            last_seen: at,
            from: None,
            before: Some(PreImage {
                revision: revision(&now),
                content: None,
                truncated: false,
                stored: revision(&now).is_some(),
                missing: now == State::Missing,
                binary: false,
            }),
            after_revision: revision(before),
            agent: None,
            after: None,
        },
        now,
    }
}

/// Undoing what was taken back compares too: what the person wrote since stays. Any
/// other turn is reverted as before.
pub(super) async fn may_undo(turn_id: &str, file: &FileRecord) -> Result<(), String> {
    if !turn_id.starts_with(TAKEN_BACK) {
        return Ok(());
    }
    let left = match &file.after_revision {
        Some(revision) => State::Holds(revision.clone()),
        None => State::Missing,
    };
    match read(&file.path).await.0 == left {
        true => Ok(()),
        false => Err("it changed since, so it stays".into()),
    }
}

impl TurnLog {
    pub async fn take_back(
        &self,
        input: &TakeBackInput,
        allow: &(dyn Fn(&str) -> Result<(), String> + Sync),
    ) -> Result<TakeBackOutput, Error> {
        let record = self.load(&input.session_id).await?;
        let asked: BTreeSet<&str> = input.turn_ids.iter().map(String::as_str).collect();
        let (mut chains, mut whole) = (BTreeMap::<String, Chain>::new(), HashSet::new());
        for turn in &record.turns {
            let ours = turn.turn_id.starts_with(TAKEN_BACK);
            if !ours && !asked.contains(turn.turn_id.as_str()) {
                continue;
            }
            if turn.files.len() < MAX_FILES_PER_TURN {
                whole.insert(turn.turn_id.as_str());
            }
            for side in self.sides(turn).await {
                match chains.get_mut(&side.path) {
                    Some(chain) if ours => chain.then_taken_back(side),
                    Some(chain) => chain.then(side),
                    None if ours => {}
                    None => {
                        chains.insert(side.path.clone(), Chain::new(side));
                    }
                }
            }
        }

        let mut files = Vec::with_capacity(chains.len());
        let mut folders = Vec::new();
        for (path, chain) in &chains {
            let mut file = TakeBackFile {
                path: path.clone(),
                action: TakeBackAction::Nothing,
                reason: None,
                error: None,
                maybe_yours: chain.only_seen,
            };
            let named = input.paths.as_ref().is_none_or(|only| only.contains(path));
            if is_folder(path).await {
                if chain.before == State::Missing {
                    // Made by these turns: gone at the end if nothing is left in it.
                    folders.push(path);
                    continue;
                }
                file.leave(LeaveReason::ChangedSince, None);
            } else {
                (file.action, file.reason) = chain.plan(&read(path).await.0);
            }
            if file.acts() && !named {
                file.leave(LeaveReason::NotAsked, None);
            } else if file.acts()
                && let Err(why) = allow(path)
            {
                file.leave(LeaveReason::NotAllowed, Some(why));
            }
            files.push(file);
        }
        stay_with_their_source(&mut files, &chains);

        let mut turn_id = None;
        if input.apply {
            turn_id = self.apply(&input.session_id, &mut files, &chains).await?;
            // By name, a folder comes before what is in it.
            for folder in folders.iter().rev().filter(|folder| allow(folder).is_ok()) {
                // Only an empty one goes.
                let _ = tokio::fs::remove_dir(folder).await;
            }
        }
        let missing = asked.iter().filter(|id| !whole.contains(*id));
        Ok(TakeBackOutput {
            session_id: input.session_id.clone(),
            files,
            incomplete_turns: missing.map(|id| id.to_string()).collect(),
            turn_id,
        })
    }

    /// Does what `files` says, and corrects it where that didn't work. Answers the turn
    /// that undoes it.
    async fn apply(
        &self,
        session_id: &str,
        files: &mut [TakeBackFile],
        chains: &BTreeMap<String, Chain>,
    ) -> Result<Option<String>, Error> {
        let mut steps = self.prepare(files, chains).await;
        stay_with_their_source(files, chains);
        steps.retain(|path, _| files.iter().any(|file| file.acts() && file.path == *path));
        if steps.is_empty() {
            return Ok(None);
        }
        // Written down first: whatever happens from here on, it can be undone.
        let id = format!("{TAKEN_BACK}{}", uuid::Uuid::new_v4().simple());
        let turn = TurnRecord {
            turn_id: id.clone(),
            started_at: now_ms(),
            ended_at: Some(now_ms()),
            title: Some("File changes taken back".into()),
            files: steps.values().map(|step| step.record.clone()).collect(),
            snapshot: None,
            modes: (steps.iter())
                .filter_map(|(path, step)| Some((path.clone(), step.mode?)))
                .collect(),
        };
        let added = self.update(session_id, |record| record.turns.push(turn));
        added.await?;

        let restored: Vec<String> = (files.iter())
            .filter(|file| file.action == TakeBackAction::Restore)
            .map(|file| format!("{}/", file.path))
            .collect();
        // A file that stands where a folder has to come back goes first. Then what comes
        // back: a moved file goes only once it is where it was.
        let in_the_way = |path: &str| {
            let folder = format!("{path}/");
            restored.iter().any(|path| path.starts_with(&folder))
        };
        let mut done = BTreeSet::new();
        for round in 0..3 {
            for file in files.iter_mut() {
                let turn = match file.action {
                    TakeBackAction::Remove if in_the_way(&file.path) => 0,
                    TakeBackAction::Restore => 1,
                    TakeBackAction::Remove => 2,
                    _ => continue,
                };
                let Some(step) = steps.get(&file.path).filter(|_| turn == round) else {
                    continue;
                };
                // Another chat's watch on this folder doesn't take it for its own.
                self.claim(&file.path, session_id);
                match self.put_back(&file.path, &chains[&file.path], step).await {
                    Ok(()) => {
                        done.insert(file.path.clone());
                    }
                    Err(Refused::Changed) => file.leave(LeaveReason::ChangedSince, None),
                    Err(Refused::Failed(why)) => file.leave(LeaveReason::Failed, Some(why)),
                }
            }
            if round == 1 {
                stay_with_their_source(files, chains);
            }
        }
        if done.len() < steps.len() {
            let kept = self.update(session_id, |record| {
                for turn in record.turns.iter_mut().filter(|turn| turn.turn_id == id) {
                    turn.files.retain(|file| done.contains(&file.path));
                }
                let empty = |turn: &TurnRecord| turn.turn_id == id && turn.files.is_empty();
                record.turns.retain(|turn| !empty(turn));
            });
            if let Err(error) = kept.await {
                // Undoing leaves out what isn't as it says.
                tracing::warn!(session_id, %error, "files that stayed are still in the turn that undoes the rest");
            }
        }
        Ok((!done.is_empty()).then_some(id))
    }

    /// Has a copy of everything: of each file as it is, and of what it gets. One that
    /// can't be kept is left.
    async fn prepare(
        &self,
        files: &mut [TakeBackFile],
        chains: &BTreeMap<String, Chain>,
    ) -> BTreeMap<String, Step> {
        let mut wanted: HashMap<(&str, &str), Vec<String>> = HashMap::new();
        for file in files.iter().filter(|f| f.action == TakeBackAction::Restore) {
            if let Some(origin) = &chains[&file.path].origin {
                let tree = wanted.entry((&origin.root, &origin.tree)).or_default();
                tree.push(origin.rel.clone());
            }
        }
        for ((root, tree), rels) in wanted {
            let dir = &self.store.dir;
            let Some(repo) = SnapshotRepo::open(&self.repos_dir(), Path::new(root), dir).await
            else {
                continue;
            };
            let cap = self.store.snapshot_max_file_bytes;
            for body in repo.bodies(tree, &rels, u64::MAX, cap).await.into_values() {
                if let Body::Bytes(bytes) = body {
                    self.store.put_blob(&content_revision(&bytes), &bytes).await;
                }
            }
        }
        let mut steps = BTreeMap::new();
        for file in files.iter_mut().filter(|file| file.acts()) {
            let chain = &chains[&file.path];
            let (now, body) = read(&file.path).await;
            if chain.plan(&now).0 != file.action {
                file.leave(LeaveReason::ChangedSince, None);
                continue;
            }
            if let State::Holds(revision) = &now {
                self.store.put_blob(revision, &body).await;
            }
            let step = step(&file.path, now, &chain.before).await;
            steps.insert(file.path.clone(), step);
        }
        // The store has a limit: what came first may have made room for the last.
        for file in files.iter_mut().filter(|file| file.acts()) {
            let states = [&steps[&file.path].now, &chains[&file.path].before];
            for state in states {
                if let State::Holds(revision) = state
                    && !self.store.has_blob(revision).await
                {
                    let why = "no copy of it could be kept";
                    file.leave(LeaveReason::Failed, Some(why.into()));
                }
            }
        }
        steps
    }

    async fn put_back(&self, path: &str, chain: &Chain, step: &Step) -> Result<(), Refused> {
        let State::Holds(revision) = &chain.before else {
            return remove(path, &step.now).await;
        };
        let body = self.store.get_blob(revision).await;
        let gone = || Refused::Failed("its earlier content is no longer in the store".into());
        let body = body.ok_or_else(gone)?;
        replace(path, &body, chain.mode, Some(&step.now)).await
    }
}

/// A moved file isn't removed while the place it came from stays without it. A move the
/// file watch saw is a file that went and one that came with the same content.
fn stay_with_their_source(files: &mut [TakeBackFile], chains: &BTreeMap<String, Chain>) {
    let left: HashSet<String> = (files.iter())
        .filter(|file| file.action == TakeBackAction::Leave)
        .map(|file| file.path.clone())
        .collect();
    let lost: Vec<&State> = (left.iter())
        .map(|path| &chains[path].before)
        .filter(|before| matches!(before, State::Holds(_)))
        .collect();
    for file in files {
        if file.action != TakeBackAction::Remove {
            continue;
        }
        let chain = &chains[&file.path];
        let mut seen = HashSet::new();
        let mut from = chain.from.as_ref();
        let mut stays = chain.states.iter().any(|state| lost.contains(&state));
        while let Some(source) = from.filter(|source| seen.insert(*source)) {
            stays |= left.contains(source);
            from = chains.get(source).and_then(|chain| chain.from.as_ref());
        }
        if stays {
            file.leave(LeaveReason::MovedHere, None);
        }
    }
}

#[cfg(test)]
#[path = "take_back_tests.rs"]
mod tests;
