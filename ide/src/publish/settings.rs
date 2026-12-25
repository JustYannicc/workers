//! What git's configuration says about remotes: which there are, which one a
//! branch follows and which one it is pushed to.

use std::collections::{BTreeMap, BTreeSet};

use super::address::Address;
use super::unexpected::NOTES;

/// git's configuration as it holds in this checkout. It can hold secrets, so
/// it has no `Debug`.
pub(super) struct Settings {
    all: BTreeMap<String, String>,
    unexpected: Vec<String>,
}

impl Settings {
    /// Of a setting given twice the last one counts, as for git.
    pub fn read(list: &str) -> Self {
        let entries = || list.split('\0').filter_map(|entry| entry.split_once('\n'));
        Self {
            all: entries()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            unexpected: entries()
                .filter(|(key, _)| *key == NOTES)
                .map(|(_, note)| note.to_string())
                .collect(),
        }
    }

    /// Every note of [`super::unexpected`].
    pub fn unexpected(&self) -> &[String] {
        &self.unexpected
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.all
            .get(key)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    pub fn remotes(&self) -> BTreeSet<&str> {
        self.all
            .keys()
            .filter_map(|key| key.strip_prefix("remote.")?.strip_suffix(".url"))
            .collect()
    }

    /// The remote and the branch there that `branch` follows.
    pub fn upstream(&self, branch: &str) -> Option<(&str, &str)> {
        let remote = self.get(&format!("branch.{branch}.remote"))?;
        let merge = self.get(&format!("branch.{branch}.merge"))?;
        self.remotes()
            .contains(remote)
            .then_some((remote, merge.strip_prefix("refs/heads/")?))
    }

    /// What `gh repo set-default` wrote down: the remote it chose, and `base`
    /// or the repository's own name.
    pub fn resolved(&self) -> Option<(&str, &str)> {
        self.all.iter().find_map(|(key, value)| {
            let remote = key.strip_prefix("remote.")?.strip_suffix(".gh-resolved")?;
            (!value.is_empty()).then_some((remote, value.as_str()))
        })
    }

    /// Where git would push to. A branch that follows another name, such as
    /// `upstream/main`, was made from it: that is where it comes from and not
    /// where it goes.
    pub fn push_remote(&self, branch: Option<&str>) -> Option<String> {
        let remotes = self.remotes();
        // git lists the last part of a key in lower case.
        let own = branch.and_then(|branch| self.get(&format!("branch.{branch}.pushremote")));
        let upstream = branch.and_then(|branch| Some((branch, self.upstream(branch)?)));
        [
            own,
            self.get("remote.pushdefault"),
            upstream.and_then(|(branch, (remote, name))| (name == branch).then_some(remote)),
            Some("origin"),
            upstream.map(|(_, (remote, _))| remote),
        ]
        .into_iter()
        .flatten()
        .find(|name| remotes.contains(name))
        .or_else(|| remotes.first().copied().filter(|_| remotes.len() == 1))
        .map(str::to_string)
    }
}

#[derive(Clone)]
pub(super) struct Remote {
    pub name: String,
    /// Every address a push goes to: git lets a remote have several.
    addresses: Vec<Address>,
}

impl Remote {
    pub fn new(name: &str, addresses: Vec<Address>) -> Self {
        Self {
            name: name.to_string(),
            addresses,
        }
    }

    pub fn address(&self) -> String {
        let shown: Vec<&str> = self.addresses.iter().map(|a| a.shown.as_str()).collect();
        shown.join(", ")
    }

    pub fn addresses(&self) -> &[Address] {
        &self.addresses
    }

    pub fn first(&self) -> Option<&Address> {
        self.addresses.first()
    }

    pub fn clean(&self, text: &str) -> String {
        let text = self
            .addresses
            .iter()
            .fold(text.to_string(), |text, address| address.clean(&text));
        super::address::clean(&text)
    }
}

/// The setting that says where this worker pushed to last.
pub(super) fn pushed_to(remote: &str) -> String {
    format!("remote.{remote}.iiipushedto")
}

/// The setting that says where a branch's pull request goes, as an
/// [`Address::place`]: a remote can be renamed.
pub(super) fn base_place(branch: &str) -> String {
    format!("branch.{branch}.iiibase")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goes_to(list: &str, branch: Option<&str>) -> Option<String> {
        Settings::read(&list.replace('=', "\n").replace(' ', "\0")).push_remote(branch)
    }

    #[test]
    fn a_branch_goes_where_git_would_push_it() {
        let two = "remote.origin.url=o remote.up.url=u";
        for (list, remote) in [
            (two.to_string(), Some("origin")),
            (format!("{two} branch.x.pushremote=up"), Some("up")),
            (format!("{two} remote.pushdefault=up"), Some("up")),
            // It follows itself there.
            (
                format!("{two} branch.x.remote=up branch.x.merge=refs/heads/x"),
                Some("up"),
            ),
            // It only came from there.
            (
                format!("{two} branch.x.remote=up branch.x.merge=refs/heads/main"),
                Some("origin"),
            ),
            // No remote, but a local branch it follows.
            (
                format!("{two} branch.x.remote=. branch.x.merge=refs/heads/x"),
                Some("origin"),
            ),
            ("remote.up.url=u".to_string(), Some("up")),
            ("remote.a.url=a remote.b.url=b".to_string(), None),
            ("core.bare=false".to_string(), None),
        ] {
            assert_eq!(goes_to(&list, Some("x")).as_deref(), remote, "{list}");
        }
        assert_eq!(goes_to(two, None).as_deref(), Some("origin"));
    }
}
