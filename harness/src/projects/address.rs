//! Which repository an address leads to, for names and to find one that is
//! here already. Whether it is an address at all, and what a login in it
//! means, is the `ide` worker's to say: nothing here is shown or stored.

use std::path::Path;

/// These have a repository at `<owner>/<name>`, and its pages below that.
const OWNER_AND_NAME: [&str; 3] = ["github.com", "bitbucket.org", "codeberg.org"];

/// A repository, whichever way it is reached. Not `Debug`: the path of an
/// address nobody checked yet can hold a login.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    host: String,
    path: Vec<String>,
}

impl Address {
    /// `None` when no repository's name can be found in `text`.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let odd = |c: char| c.is_control() || c.is_whitespace();
        if text.is_empty() || text.starts_with(['-', '/', '.', '~', '\\']) || text.contains(odd) {
            return None;
        }
        if let Some((scheme, rest)) = text.split_once("://") {
            let web = scheme.eq_ignore_ascii_case("https");
            if !web && !scheme.eq_ignore_ascii_case("ssh") {
                return None;
            }
            let (authority, path) = rest.split_once('/')?;
            let host = authority.rsplit('@').next()?;
            return Self::of(host_of(host), path, web);
        }
        if text.contains(':') {
            // `user@host:path`
            let rest = text.split_once('@').map_or(text, |(_, rest)| rest);
            let (host, path) = rest.split_once(':')?;
            return Self::of(host, path, false);
        }
        let (first, rest) = text.split_once('/')?;
        if first.contains('.') {
            return Self::of(first, rest, true);
        }
        Self::of("github.com", text, true)
    }

    fn of(host: &str, path: &str, web: bool) -> Option<Self> {
        let mut host = host.to_ascii_lowercase();
        let path = if web {
            if let Some(short) = host.strip_prefix("www.") {
                host = short.to_string();
            }
            path.split(['?', '#']).next().unwrap_or_default()
        } else {
            path
        };
        let mut parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        if web {
            // GitLab puts all pages of a repository below `/-/`.
            if let Some(pages) = parts.iter().position(|part| *part == "-") {
                parts.truncate(pages);
            }
            if OWNER_AND_NAME.contains(&host.as_str()) {
                parts.truncate(2);
            }
        }
        let mut path: Vec<String> = parts.into_iter().map(str::to_string).collect();
        let last = path.last_mut()?;
        if last.to_ascii_lowercase().ends_with(".git") {
            last.truncate(last.len() - ".git".len());
        }
        let unusable = |part: &String| part.is_empty() || part == "." || part == "..";
        (!host.is_empty() && !path.iter().any(unusable)).then_some(Self { host, path })
    }

    pub fn same_as(&self, other: &Self) -> bool {
        let same = |(a, b): (&String, &String)| a.eq_ignore_ascii_case(b);
        self.host == other.host
            && self.path.len() == other.path.len()
            && self.path.iter().zip(&other.path).all(same)
    }

    /// The repository's own name.
    pub fn name(&self) -> &str {
        self.path.last().map(String::as_str).unwrap_or_default()
    }

    /// What a project of it can be called, the best first: `web`, then
    /// `acme/web`.
    pub fn names(&self) -> Vec<String> {
        let mut names = vec![self.name().to_string()];
        if let [.., owner, name] = &self.path[..] {
            names.push(format!("{owner}/{name}"));
        }
        names
    }
}

/// `host` without its port.
fn host_of(host: &str) -> &str {
    if host.starts_with('[') {
        return host.split_inclusive(']').next().unwrap_or(host);
    }
    host.split(':').next().unwrap_or(host)
}

/// Where the repository in `folder` came from, by its own settings. Only the
/// file is read; git is not started.
pub fn origin_of(folder: &Path) -> Option<Address> {
    let config = std::fs::read_to_string(folder.join(".git/config")).ok()?;
    Address::read(&origin_in(&config)?)
}

fn origin_in(config: &str) -> Option<String> {
    let mut in_origin = false;
    let mut origin = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            let section = line.trim_start_matches('[').split(']').next()?;
            let (kind, name) = section.split_once(char::is_whitespace).unwrap_or_default();
            in_origin = kind.eq_ignore_ascii_case("remote") && name.trim() == "\"origin\"";
        } else if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            origin = Some(value.trim().trim_matches('"').to_string());
        }
    }
    origin
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn every_way_to_write_it_is_the_same_repository() {
        let web = Address::read("acme/web").unwrap();
        for text in [
            "https://github.com/acme/web",
            " https://github.com/Acme/Web.git ",
            "https://www.github.com/acme/web/tree/main/src",
            "https://github.com/acme/web/pull/7#note",
            "https://github.com/acme/web?tab=readme",
            "https://octocat:hunter2@github.com/acme/web",
            "github.com/acme/web/blob/main/a.rs",
            "git@github.com:acme/web.git",
            "ssh://git@github.com:22/acme/web/",
        ] {
            assert!(Address::read(text).unwrap().same_as(&web), "{text}");
        }
        for text in ["acme/web2", "other/web", "https://gitlab.com/acme/web"] {
            assert!(!Address::read(text).unwrap().same_as(&web), "{text}");
        }
        let deep = Address::read("https://git.example.com:8443/group/sub/web/-/issues/3").unwrap();
        assert!(deep.same_as(&Address::read("git@git.example.com:group/sub/web").unwrap()));
        assert_eq!(deep.names(), ["web", "sub/web"]);
        assert_eq!(Address::read("host:web.git").unwrap().names(), ["web"]);
    }

    #[test]
    fn what_has_no_name_of_a_repository_is_none() {
        for text in [
            "",
            "web",
            "-u",
            "/srv/web",
            "~/web",
            "./web",
            "file:///srv/web",
            "http://github.com/acme/web",
            "https://example.com/",
            "https://example.com/acme/..",
            "https://example.com/a b",
            "git@host:.git",
        ] {
            assert!(Address::read(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_folder_says_where_its_repository_came_from() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let run = Command::new("git")
                .current_dir(dir.path())
                .args(args)
                .output();
            assert!(run.unwrap().status.success(), "{args:?}");
        };
        assert!(origin_of(dir.path()).is_none());
        git(&["init", "-q"]);
        assert!(origin_of(dir.path()).is_none());
        git(&["remote", "add", "fork", "git@github.com:me/web.git"]);
        assert!(origin_of(dir.path()).is_none(), "only `origin` counts");
        git(&["remote", "add", "origin", "git@github.com:acme/web.git"]);
        git(&["config", "branch.main.remote", "fork"]);
        let origin = origin_of(dir.path()).unwrap();
        assert!(origin.same_as(&Address::read("acme/web").unwrap()));
    }
}
