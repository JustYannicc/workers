//! What one turn did to each path, from its trees and what the hooks kept.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use super::disk::{Mode, State};
use crate::code::functions::create_file::content_revision;
use crate::turn_snapshot::{Body, SnapshotRepo, rel_under};
use crate::turns::{FileRecord, TurnLog, TurnRecord};

/// Where a content can be read that is not in the store yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    pub root: String,
    pub tree: String,
    pub rel: String,
}

/// One path a turn changed: as it found it, and as it left it.
#[derive(Debug)]
pub struct Side {
    pub path: String,
    /// It was moved here from there.
    pub from: Option<String>,
    pub before: State,
    /// None: what it held before is in the store.
    pub origin: Option<Origin>,
    pub mode: Option<Mode>,
    pub after: State,
    /// Between the start of the turn and its first own write something else changed it.
    pub meanwhile: bool,
    /// Only the file watch tells of it: a person may have written there too.
    pub only_seen: bool,
}

/// A tree of the turn: its files, and what the changed ones hold.
#[derive(Default)]
struct Photo {
    files: BTreeMap<String, String>,
    states: HashMap<String, State>,
}

impl Photo {
    /// The files under the folder `rel`.
    fn under<'a>(&'a self, rel: &str) -> impl Iterator<Item = &'a String> + use<'a> {
        let folder = format!("{rel}/");
        let from = self.files.range(folder.clone()..);
        from.map(|(name, _)| name)
            .take_while(move |name| name.starts_with(&folder))
    }
}

/// One path of a turn's record, or one file of a folder in it.
struct Touched<'a> {
    path: String,
    rel: Option<String>,
    from: Option<String>,
    gone: bool,
    /// The record is about this very path, so what the hooks kept is of it.
    file: Option<&'a FileRecord>,
    last_seen: u64,
}

fn touched<'a>(turn: &'a TurnRecord, before: &Photo, after: &Photo) -> Vec<Touched<'a>> {
    let root = turn.snapshot.as_ref().map(|snapshot| &snapshot.root);
    let named = |path: &str| root.and_then(|root| rel_under(root, path));
    // As the trees name it, so that all turns call a file the same.
    let at = |rel: &str| match root {
        Some(root) => Path::new(root).join(rel).to_string_lossy().into_owned(),
        None => rel.to_string(),
    };
    let mut paths = Vec::new();
    for file in &turn.files {
        let to = named(&file.path);
        let from = file.from.as_deref();
        let source = from.map(|from| (from, named(from)));
        // A moved file is two: gone from one place, new in the other.
        let sides = std::iter::once((file.path.as_str(), &to, file.kind == "deleted", from))
            .chain((source.iter()).map(|(path, rel)| (*path, rel, true, None)));
        for (path, rel, gone, from) in sides {
            let inside: BTreeSet<&String> = match rel {
                Some(rel) if !before.files.contains_key(rel) && !after.files.contains_key(rel) => {
                    before.under(rel).chain(after.under(rel)).collect()
                }
                _ => BTreeSet::new(),
            };
            for inner in &inside {
                let rest = inner.strip_prefix(rel.as_deref().unwrap_or_default());
                paths.push(Touched {
                    path: at(inner),
                    rel: Some(inner.to_string()),
                    from: (from.zip(rest)).map(|(from, rest)| {
                        let from = format!("{from}{rest}");
                        named(&from).map_or(from, |rel| at(&rel))
                    }),
                    gone,
                    file: None,
                    last_seen: file.last_seen,
                });
            }
            if inside.is_empty() {
                paths.push(Touched {
                    path: rel.as_deref().map_or(path.to_string(), at),
                    rel: rel.clone(),
                    from: from.map(|from| named(from).map_or(from.to_string(), |rel| at(&rel))),
                    gone,
                    // What a hook kept of a moved file is of the place it went to.
                    file: (path == file.path).then_some(file),
                    last_seen: file.last_seen,
                });
            }
        }
    }
    paths.sort_by_key(|touched| touched.last_seen);
    paths
}

impl Touched<'_> {
    /// What it held before the turn, and whether that is in the store already. `tree`
    /// is what the tree from then says.
    fn found(&self, tree: Option<&State>) -> (State, bool) {
        let image = self.file.and_then(|file| file.before.as_ref());
        match (tree, image) {
            // The tree leaves files out that were there: only the hooks saw them.
            (Some(State::Missing), _) if self.file.is_some_and(crate::turns::was_there) => {
                (self.kept(), true)
            }
            (Some(state), _) => (state.clone(), false),
            (None, _) => (self.kept(), true),
        }
    }

    /// What a hook kept of it.
    fn kept(&self) -> State {
        match self.file.and_then(|file| file.before.as_ref()) {
            Some(image) if image.missing => State::Missing,
            Some(image) if image.stored => {
                image.revision.clone().map_or(State::Unknown, State::Holds)
            }
            _ => State::Unknown,
        }
    }

    /// Whether the turn's own first write found something else than the turn's start.
    fn changed_meanwhile(&self, before: &State) -> bool {
        let Some(image) = self.file.and_then(|file| file.before.as_ref()) else {
            return false;
        };
        match before {
            State::Holds(revision) => {
                image.missing || image.revision.as_ref().is_some_and(|own| own != revision)
            }
            _ => false,
        }
    }

    fn left(&self, photo: Option<&State>) -> State {
        let photo = photo.filter(|state| self.gone == (**state == State::Missing));
        match (photo, self.file.and_then(|f| f.after_revision.as_ref())) {
            (Some(state), _) => state.clone(),
            (None, _) if self.gone => State::Missing,
            (None, Some(revision)) => State::Holds(revision.clone()),
            (None, None) => State::Unknown,
        }
    }
}

impl TurnLog {
    /// Each path `turn` changed, once. Nothing is stored for it.
    pub(super) async fn sides(&self, turn: &TurnRecord) -> Vec<Side> {
        let (mut before, mut after) = (Photo::default(), Photo::default());
        let mut repo = None;
        if let Some(snapshot) = &turn.snapshot {
            let root = Path::new(&snapshot.root);
            repo = SnapshotRepo::open(&self.repos_dir(), root, &self.store.dir).await;
            for (tree, photo) in [
                (&snapshot.before, &mut before),
                (&snapshot.after, &mut after),
            ] {
                if let (Some(repo), Some(tree)) = (&repo, tree) {
                    photo.files = repo.files(tree).await.unwrap_or_default();
                }
            }
        }
        let paths = touched(turn, &before, &after);
        if let (Some(repo), Some(snapshot)) = (&repo, &turn.snapshot) {
            let rels: Vec<String> = paths.iter().filter_map(|path| path.rel.clone()).collect();
            let cap = self.store.snapshot_max_file_bytes;
            for (tree, photo) in [
                (&snapshot.before, &mut before),
                (&snapshot.after, &mut after),
            ] {
                let Some(tree) = tree else { continue };
                for (rel, body) in repo.bodies(tree, &rels, u64::MAX, cap).await {
                    let state = match body {
                        // A name git and the disk don't write the same way.
                        _ if rel.contains(char::REPLACEMENT_CHARACTER) => continue,
                        Body::Missing => State::Missing,
                        Body::Bytes(bytes) => State::Holds(content_revision(&bytes)),
                        Body::Excluded | Body::TooLarge => continue,
                    };
                    photo.states.insert(rel, state);
                }
            }
        }

        let photo_at = turn
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.after_at);
        // Taken again when a sub-agent ended later, it may show a person's edit of a
        // file the turn was through with.
        let retaken = photo_at.zip(turn.ended_at).filter(|(at, end)| at > end);
        let mut sides: Vec<Side> = Vec::with_capacity(paths.len());
        for touched in paths {
            let rel = touched.rel.as_deref();
            let photo = rel
                .and_then(|rel| after.states.get(rel))
                // A turn that went on writing is ahead of its photo.
                .filter(|_| photo_at.is_none_or(|at| touched.last_seen <= at))
                .filter(|_| retaken.is_none_or(|(_, end)| touched.last_seen > end));
            let left = touched.left(photo);
            if let Some(side) = sides.iter_mut().find(|side| side.path == touched.path) {
                side.after = left;
                side.from = side.from.take().or(touched.from);
                continue;
            }
            let (found, stored) = touched.found(rel.and_then(|rel| before.states.get(rel)));
            let origin = turn.snapshot.as_ref().and_then(|snapshot| {
                Some(Origin {
                    root: snapshot.root.clone(),
                    tree: snapshot.before.clone()?,
                    rel: rel?.to_string(),
                })
            });
            let mode = rel.and_then(|rel| before.files.get(rel));
            sides.push(Side {
                meanwhile: touched.changed_meanwhile(&found),
                only_seen: touched.file.is_none_or(|file| file.cause == "observed"),
                path: touched.path,
                from: touched.from,
                before: found,
                origin: origin.filter(|_| !stored),
                mode: mode.and_then(|mode| Mode::git(mode)),
                after: left,
            });
        }
        sides
    }
}
