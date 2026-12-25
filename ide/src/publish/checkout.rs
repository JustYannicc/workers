//! One checkout: where it is, what is checked out and where its branch goes.
//!
//! Reads only what this clone knows. [`super::sync`] asks the remote.

use std::path::PathBuf;
use std::sync::Arc;

use super::address::Address;
use super::git::{Git, git, look};
use super::settings::{Remote, Settings, pushed_to};
use crate::config::ShellConfig;
use crate::exec::error::ExecError;
use crate::exec::policy::{ExecOverrides, build_overrides};
use crate::fs::{FsBoundary, FsScope};

pub(super) struct Checkout {
    pub git: Git,
    /// The working tree's top folder, canonical.
    pub top: PathBuf,
    pub git_dir: PathBuf,
}

impl Checkout {
    /// The checkout `path` is in. The path has to pass the same rules as the
    /// `cwd` of a `shell::exec`, and so has the top folder: a chat that may only
    /// write in a folder can't commit what lies beside it.
    pub async fn open(
        cfg: &Arc<ShellConfig>,
        path: &str,
        scope: Option<&FsScope>,
    ) -> Result<Self, ExecError> {
        let inside = Git::new(cfg.clone(), allowed(cfg, path, scope).await?);
        let top = inside
            .value(&["rev-parse", "--show-toplevel"])
            .await
            .map_err(broken)?
            .ok_or_else(|| {
                ExecError::new(
                    "not_a_repository",
                    format!("{path} is in no git checkout that can be used"),
                )
            })?;
        let overrides = allowed(cfg, &top, scope).await?;
        let top = overrides.cwd.clone().unwrap_or_else(|| PathBuf::from(&top));
        let git = Git::new(cfg.clone(), overrides);
        let git_dir = git
            .value(&["rev-parse", "--absolute-git-dir"])
            .await
            .map_err(broken)?
            .ok_or_else(|| broken("git doesn't say where its folder is".to_string()))?;
        Ok(Self {
            git,
            top,
            git_dir: PathBuf::from(git_dir),
        })
    }

    pub fn path(&self) -> String {
        self.top.to_string_lossy().into_owned()
    }

    /// What git is in the middle of, if anything.
    pub fn in_the_middle_of(&self) -> Option<&'static str> {
        [
            ("MERGE_HEAD", "merge"),
            ("rebase-merge", "rebase"),
            ("rebase-apply", "rebase"),
            ("CHERRY_PICK_HEAD", "cherry-pick"),
            ("REVERT_HEAD", "revert"),
        ]
        .into_iter()
        .find(|(file, _)| self.git_dir.join(file).exists())
        .map(|(_, what)| what)
    }

    pub async fn settings(&self) -> Result<Settings, String> {
        let list = self.git.read(git(&["config", "--list", "-z"])).await?;
        Ok(Settings::read(&list.text()))
    }

    /// The branch that is checked out.
    pub async fn branch(&self) -> Result<Option<String>, String> {
        let head = self.git.value(&["symbolic-ref", "-q", "HEAD"]).await?;
        Ok(head.and_then(|head| head.strip_prefix("refs/heads/").map(str::to_string)))
    }

    pub async fn commit(&self, name: &str) -> Result<Option<String>, String> {
        let commit = format!("{name}^{{commit}}");
        self.git
            .value(&["rev-parse", "--quiet", "--verify", &commit])
            .await
    }

    /// What a repository without a commit is compared with. Its name depends on
    /// how the repository names things.
    pub async fn empty_tree(&self) -> Result<String, String> {
        let nothing = git(&["hash-object", "-t", "tree", "--stdin"]);
        Ok(self.git.read(nothing).await?.line())
    }

    /// How many commits these arguments of `git rev-list` name.
    async fn count(&self, args: &[&str]) -> Result<u32, String> {
        let mut all = vec!["rev-list", "--count"];
        all.extend(args);
        let count = self.git.read(git(&all)).await?.line();
        count
            .parse()
            .map_err(|_| "git gave no number of commits".to_string())
    }

    async fn remote(&self, name: &str) -> Result<Remote, String> {
        let list = self
            .git
            .read(git(&["remote", "get-url", "--push", "--all", "--", name]))
            .await?;
        let addresses = list.text().lines().map(Address::read).collect();
        Ok(Remote::new(name, addresses))
    }

    /// Where a push of `branch` goes, `None` without a remote.
    pub async fn push_remote(
        &self,
        settings: &Settings,
        branch: Option<&str>,
    ) -> Result<Option<Remote>, String> {
        match settings.push_remote(branch) {
            Some(name) => self.remote(&name).await.map(Some),
            None => Ok(None),
        }
    }

    async fn default_of(&self, remote: &str) -> Result<Option<String>, String> {
        let head = format!("refs/remotes/{remote}/HEAD");
        let target = self.git.value(&["symbolic-ref", "-q", &head]).await?;
        let before = format!("refs/remotes/{remote}/");
        Ok(target.and_then(|target| target.strip_prefix(&before).map(str::to_string)))
    }
}

fn broken(why: String) -> ExecError {
    ExecError::new("S216", why)
}

/// Looking at folders can wait for the person (macOS asks them), so it does
/// that on a thread of its own.
async fn allowed(
    cfg: &Arc<ShellConfig>,
    path: &str,
    scope: Option<&FsScope>,
) -> Result<ExecOverrides, ExecError> {
    let (cfg, path, scope) = (cfg.clone(), path.to_string(), scope.cloned());
    tokio::task::spawn_blocking(move || {
        build_overrides(
            Some(&path),
            None,
            scope.as_ref().map(FsScope::root),
            scope.as_ref().and_then(FsScope::grants),
            scope
                .as_ref()
                .map_or(FsBoundary::ConfiguredRoots, |scope| scope.boundary),
            &cfg,
        )
    })
    .await
    .map_err(|error| broken(format!("the folder can't be looked at: {error}")))?
}

/// Which branch a [`Place`] is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Of {
    /// The one that is checked out.
    Here,
    /// The one that is checked out, and the remote said that it has none.
    HereAndGone,
    /// One that is yet to be made from here.
    New,
}

/// The branch and where it goes.
pub(super) struct Place {
    pub of: Of,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub push: Option<Remote>,
    /// Where its pull request goes: the push remote, or the original of a fork.
    pub base: Option<Remote>,
    pub base_branch: Option<String>,
    base_commit: Option<String>,
    pub default_branch: Option<String>,
    /// `None`: nobody here knows the default branch.
    pub on_default: Option<bool>,
    /// The remote's commit of this branch.
    pub remote_head: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Commits that the branch it goes into doesn't have.
    pub own: u32,
    /// Nobody has pushed to this address from here.
    pub new_address: bool,
    /// Who else has commits in the remote's branch.
    pub others: Vec<String>,
}

impl Place {
    pub async fn read(checkout: &Checkout, of: Of) -> Result<Self, String> {
        let settings = checkout.settings().await?;
        let here = checkout.branch().await?;
        let branch = here.filter(|_| of != Of::New);
        let head = checkout.commit("HEAD").await?;
        let push = checkout.push_remote(&settings, branch.as_deref()).await?;
        let mut place = Self {
            of,
            branch,
            head,
            push,
            base: None,
            base_branch: None,
            base_commit: None,
            default_branch: None,
            on_default: None,
            remote_head: None,
            ahead: 0,
            behind: 0,
            own: 0,
            new_address: false,
            others: Vec::new(),
        };
        if let Some(push) = place.push.clone() {
            place.read_base(checkout, &settings, &push).await?;
            place.read_commits(checkout).await?;
            place.new_address = is_new_address(checkout, &settings, &push).await?;
        }
        Ok(place)
    }

    /// The branch it goes into: what the branch says itself, the name it
    /// follows when that is another one, else the default branch.
    async fn read_base(
        &mut self,
        checkout: &Checkout,
        settings: &Settings,
        push: &Remote,
    ) -> Result<(), String> {
        let upstream = self.branch.as_deref().and_then(|b| settings.upstream(b));
        let candidates = [upstream.map(|(remote, _)| remote), Some("upstream")];
        let mut base = push.clone();
        for name in candidates.into_iter().flatten() {
            if !settings.remotes().contains(name) {
                continue;
            }
            let other = checkout.remote(name).await?;
            if let (Some(original), Some(fork)) = (other.first(), push.first())
                && original.is_sibling_of(fork)
            {
                base = other;
                break;
            }
        }
        self.default_branch = checkout.default_of(&base.name).await?;
        let push_default = if base.name == push.name {
            self.default_branch.clone()
        } else {
            checkout.default_of(&push.name).await?
        };
        let branch = self.branch.as_deref();
        self.on_default = match (self.of, &push_default, &self.default_branch) {
            (Of::New, _, _) => Some(false),
            (_, Some(there), Some(goes_into)) => {
                Some(branch == Some(there.as_str()) || branch == Some(goes_into.as_str()))
            }
            _ => None,
        };
        let said = branch.and_then(|b| settings.get(&format!("branch.{b}.gh-merge-base")));
        let followed = upstream
            .filter(|(remote, name)| *remote == base.name && Some(*name) != branch)
            .map(|(_, name)| name);
        self.base_branch = said
            .or(followed)
            .map(str::to_string)
            .or_else(|| self.default_branch.clone());
        self.base = Some(base);
        Ok(())
    }

    async fn read_commits(&mut self, checkout: &Checkout) -> Result<(), String> {
        let Some(head) = self.head.clone() else {
            return Ok(());
        };
        let tracking = self.tracking();
        // What the branch goes into, or else everything else the remotes have.
        let mut without = vec!["--not".to_string()];
        if let (Some(base), Some(branch)) = (&self.base, &self.base_branch) {
            let name = format!("refs/remotes/{}/{branch}", base.name);
            self.base_commit = checkout.commit(&name).await?;
        }
        match &self.base_commit {
            Some(base) => without.push(base.clone()),
            None => {
                without.extend(tracking.iter().map(|name| format!("--exclude={name}")));
                without.push("--glob=refs/remotes".to_string());
            }
        }
        let without: Vec<&str> = without.iter().map(String::as_str).collect();
        let mut own = vec![head.as_str()];
        own.extend(&without);
        self.own = checkout.count(&own).await?;
        self.remote_head = match &tracking {
            Some(name) if self.of == Of::Here => checkout.commit(name).await?,
            _ => None,
        };
        let Some(remote_head) = &self.remote_head else {
            self.ahead = self.own;
            return Ok(());
        };
        let (here, there) = (format!("^{head}"), format!("^{remote_head}"));
        self.ahead = checkout.count(&[&head, &there]).await?;
        self.behind = checkout.count(&[remote_head, &here]).await?;
        self.others = others(checkout, remote_head, &without).await?;
        Ok(())
    }

    /// The newest commit of the branch it goes into, as far as this clone knows.
    pub fn base_commit(&self) -> Option<&str> {
        self.base_commit.as_deref()
    }

    /// This clone's note of what the remote has of the branch.
    pub fn tracking(&self) -> Option<String> {
        let (push, branch) = (self.push.as_ref()?, self.branch.as_ref()?);
        Some(format!("refs/remotes/{}/{branch}", push.name))
    }

    /// Whether the pull request goes into another repository.
    pub fn is_fork(&self) -> bool {
        match (&self.push, &self.base) {
            (Some(push), Some(base)) => push.name != base.name,
            _ => false,
        }
    }
}

async fn is_new_address(
    checkout: &Checkout,
    settings: &Settings,
    push: &Remote,
) -> Result<bool, String> {
    if let Some(last) = settings.get(&pushed_to(&push.name)) {
        return Ok(last != push.address());
    }
    let of = format!("--glob=refs/remotes/{}", push.name);
    let pushes = checkout
        .git
        .read(git(&[
            "log",
            "--walk-reflogs",
            "--max-count=1",
            "--format=%gs",
            "--grep-reflog=^update by push",
            &of,
            "--",
        ]))
        .await?;
    Ok(pushes.text().trim().is_empty())
}

/// The names of those who wrote commits in `remote_head` and aren't the person
/// this checkout commits as. Never their addresses.
async fn others(
    checkout: &Checkout,
    remote_head: &str,
    without: &[&str],
) -> Result<Vec<String>, String> {
    let me = checkout
        .git
        .value(&["var", "GIT_AUTHOR_IDENT"])
        .await?
        .and_then(|me| {
            let (name, rest) = me.split_once(" <")?;
            let (address, _) = rest.split_once('>')?;
            Some((name.to_string(), address.to_lowercase()))
        });
    let mut args = vec![
        "log",
        "-z",
        "--max-count=1000",
        "--format=%aN%x00%aE",
        remote_head,
    ];
    args.extend(without);
    let written = checkout.git.read(git(&args)).await?.text();
    let mut fields = written.split('\0');
    let mut people = Vec::new();
    while let (Some(name), Some(address)) = (fields.next(), fields.next()) {
        let mine = me.as_ref().is_some_and(|(my_name, my_address)| {
            name == my_name || address.to_lowercase() == *my_address
        });
        // Some have their address for a name.
        let shown = super::address::clean(name.split('@').next().unwrap_or_default());
        let shown = match shown.trim() {
            "" => "somebody without a name".to_string(),
            name => name.to_string(),
        };
        if !mine && !people.contains(&shown) {
            people.push(shown);
        }
    }
    Ok(people)
}

/// The working tree's changes, as git lists them.
pub(super) async fn status(checkout: &Checkout) -> Result<Vec<u8>, String> {
    let list = checkout
        .git
        .read(look(&[
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignore-submodules=dirty",
        ]))
        .await?;
    Ok(list.stdout)
}
