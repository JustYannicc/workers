//! What the open one of a pair saw at GitHub when it refused, for the line of
//! the other. An agent calls that one seconds later, and GitHub is too slow to
//! be asked again before the person reads the line.
//!
//! It is only for the line. What decides about a write looks at GitHub anew.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::super::line::Heard;
use super::calls::Needs;
use crate::repo::Repo;

const KEPT_FOR: Duration = Duration::from_secs(120);
const MANY: usize = 64;

/// Which call it was. The repository by its name now: the line has no id of it,
/// and a call with an older name is refused, so nobody is asked about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Key {
    account: String,
    repo: String,
    function: &'static str,
    /// Of the pull request, the issue or the run.
    number: Option<u64>,
    /// What a workflow can start with, as a digest: the branch, its start and the
    /// message each can start another.
    acts: [u8; 32],
}

impl Key {
    pub(super) fn of(account: &str, to: &Repo, function: &'static str, needs: &Needs) -> Self {
        Self {
            account: account.to_string(),
            repo: to.as_str().to_ascii_lowercase(),
            function,
            number: needs.number.or(needs.run),
            acts: Sha256::digest(format!("{:?}", needs.acts)).into(),
        }
    }

    /// The same with what else the call says.
    pub(super) fn and(mut self, more: &str) -> Self {
        self.acts = Sha256::new_with_prefix(self.acts)
            .chain_update(more)
            .finalize()
            .into();
        self
    }
}

struct Memory {
    kept: Vec<(Key, Heard, Instant)>,
    forgot: Option<Instant>,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory::new());

impl Memory {
    const fn new() -> Self {
        Self {
            kept: Vec::new(),
            forgot: None,
        }
    }

    /// `asked`: when GitHub was. What was written since is not in it.
    fn remember(&mut self, key: Key, heard: Heard, asked: Instant, now: Instant) {
        if self.forgot.is_some_and(|forgot| forgot >= asked) {
            return;
        }
        self.kept
            .retain(|(other, _, at)| *other != key && now.duration_since(*at) < KEPT_FOR);
        if self.kept.len() >= MANY {
            self.kept.remove(0);
        }
        self.kept.push((key, heard, asked));
    }

    fn recall(&self, key: &Key, now: Instant) -> Option<Heard> {
        let mut kept = self.kept.iter();
        let (_, heard, _) =
            kept.find(|(other, _, at)| other == key && now.duration_since(*at) < KEPT_FOR)?;
        Some(heard.clone())
    }

    fn forget(&mut self, now: Instant) {
        self.kept.clear();
        self.forgot = Some(now);
    }
}

fn memory() -> std::sync::MutexGuard<'static, Memory> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn remember(key: Key, heard: Heard, asked: Instant) {
    memory().remember(key, heard, asked, Instant::now());
}

pub(super) fn recall(key: &Key) -> Option<Heard> {
    memory().recall(key, Instant::now())
}

/// Something was written: a title may be another one, and so may a workflow.
pub(super) fn forget() {
    memory().forget(Instant::now());
}

#[cfg(test)]
mod tests {
    use super::super::workflows::{Acts, Also};
    use super::*;

    fn heard(title: &str) -> Heard {
        Heard {
            title: Some(title.into()),
            ..Heard::default()
        }
    }

    fn key(account: &str, repo: &str, function: &'static str, needs: Needs) -> Key {
        Key::of(account, &repo.parse().unwrap(), function, &needs)
    }

    fn seven() -> Needs<'static> {
        Needs {
            number: Some(7),
            ..Needs::default()
        }
    }

    #[test]
    fn only_the_same_call_of_the_same_account_is_remembered() {
        crate::repo::allow_hosts(&["ghe.example.com".into()]);
        let now = Instant::now();
        let mut memory = Memory::new();
        let same = || key("ana", "acme/shop", "f", seven());
        memory.remember(same(), heard("T"), now, now);
        let title = |key: &Key| memory.recall(key, now).and_then(|heard| heard.title);
        assert_eq!(title(&same()).as_deref(), Some("T"));
        assert!(title(&key("ana", "ACME/Shop", "f", seven())).is_some());
        let eight = Needs {
            number: Some(8),
            ..Needs::default()
        };
        let run = Needs {
            run: Some(8),
            ..Needs::default()
        };
        let label = Needs {
            acts: Acts {
                labels: true,
                ..Acts::default()
            },
            ..seven()
        };
        let branch = Needs {
            acts: Acts {
                pushes: Some("release/1"),
                ..Acts::default()
            },
            ..seven()
        };
        let from = |also| Needs {
            acts: Acts {
                pushes: Some("release/1"),
                also: Some(also),
                ..Acts::default()
            },
            ..seven()
        };
        let said = Needs {
            acts: Acts {
                pushes: Some("release/1"),
                message: Some("Fix it"),
                ..Acts::default()
            },
            ..seven()
        };
        let branched = [
            from(Also::StartOf("next")),
            from(Also::StartOf("main")),
            from(Also::Start("main")),
            from(Also::Commit("main")),
            from(Also::Commit("next")),
            said,
        ];
        let branched = branched.map(|needs| key("ana", "acme/shop", "f", needs));
        for (n, one) in branched.iter().enumerate() {
            assert_eq!(title(one), None, "{one:?}");
            assert!(!branched[..n].contains(one), "{one:?}");
        }
        for other in [
            key("leo", "acme/shop", "f", seven()),
            key("ana", "acme/other", "f", seven()),
            key("ana", "ghe.example.com/acme/shop", "f", seven()),
            key("ana", "acme/shop", "g", seven()),
            key("ana", "acme/shop", "f", eight),
            key("ana", "acme/shop", "f", run),
            key("ana", "acme/shop", "f", label),
            key("ana", "acme/shop", "f", branch),
        ] {
            assert_eq!(title(&other), None, "{other:?}");
        }
    }

    #[test]
    fn it_is_forgotten_after_a_write_and_after_two_minutes() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let one = || key("ana", "acme/shop", "f", seven());
        let mut memory = Memory::new();
        memory.remember(one(), heard("T"), at(0), at(1));
        assert!(memory.recall(&one(), at(119)).is_some());
        assert!(memory.recall(&one(), at(120)).is_none());
        memory.forget(at(5));
        assert!(memory.recall(&one(), at(5)).is_none());
        // GitHub was asked before the write, and answered after it.
        memory.remember(one(), heard("Old"), at(4), at(6));
        assert!(memory.recall(&one(), at(6)).is_none());
        memory.remember(one(), heard("New"), at(6), at(7));
        assert!(memory.recall(&one(), at(7)).is_some());
        // The oldest leave first, and there are never many.
        for number in 0..200 {
            let needs = Needs {
                number: Some(number),
                ..Needs::default()
            };
            memory.remember(
                key("ana", "acme/shop", "g", needs),
                heard("T"),
                at(8),
                at(8),
            );
        }
        assert_eq!(memory.kept.len(), MANY);
        assert!(memory.recall(&one(), at(8)).is_none());
    }
}
