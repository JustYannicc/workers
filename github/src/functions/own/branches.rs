//! The filters of a workflow: whether one of branches picks a branch out, such as
//! `release/**`, where one that takes every branch is ordinary CI and picks none.
//! And whether what happens to a branch, or to some files, starts the workflow.

use serde_yaml_ng::Value as Yaml;

const UNREAD: Option<&str> = Some("has a filter of branches that can't be read");

/// `event`: what the workflow says of `push`, or of `workflow_run`.
pub(super) fn picks(event: &Yaml, branch: &str) -> Option<&'static str> {
    if let Some(ignored) = event.get("branches-ignore") {
        let is_plain = texts(ignored).is_some_and(|all| !all.iter().any(|p| p.starts_with('!')));
        if !is_plain {
            return UNREAD;
        }
    }
    let Some(patterns) = texts(event.get("branches")?) else {
        return UNREAD;
    };
    // GitHub goes by the order: each pattern that fits takes the branch in, or
    // with a `!` out again.
    let (mut every, mut picked, mut unsure) = (false, false, false);
    for pattern in patterns {
        let (is_not, pattern) = match pattern.strip_prefix('!') {
            Some(pattern) => (true, pattern),
            None => (false, pattern),
        };
        match fits(pattern, branch, is_not) {
            Some(false) => {}
            Some(true) if is_not => (every, picked, unsure) = (false, false, false),
            // Whatever came before it, the branch is in now, as every other.
            Some(true) if pattern.trim_matches('*').is_empty() => (every, unsure) = (true, false),
            Some(true) => picked = true,
            None if every && !is_not => {}
            None => unsure = true,
        }
    }
    match (unsure, every, picked) {
        (true, _, _) => UNREAD,
        (_, false, true) => Some("is for that branch"),
        _ => None,
    }
}

/// Whether an event on `branch` is one that the workflow takes: none when nobody
/// can tell. `event`: what the workflow says of it.
pub(super) fn takes(event: &Yaml, branch: &str) -> Option<bool> {
    if let Some(ignored) = event.get("branches-ignore") {
        return last_fit(&texts(ignored)?, branch).map(|is| !is);
    }
    match event.get("branches") {
        Some(listed) => last_fit(&texts(listed)?, branch),
        // With tags alone no branch counts.
        None => Some(event.get("tags").is_none() && event.get("tags-ignore").is_none()),
    }
}

/// The same for a new tag.
pub(super) fn takes_tag(push: &Yaml, tag: &str) -> Option<bool> {
    if let Some(ignored) = push.get("tags-ignore") {
        return last_fit(&texts(ignored)?, tag).map(|is| !is);
    }
    match push.get("tags") {
        Some(listed) => last_fit(&texts(listed)?, tag),
        // With branches alone no tag counts.
        None => Some(push.get("branches").is_none() && push.get("branches-ignore").is_none()),
    }
}

/// Whether one of these files is one that the workflow takes. `are_all`: without
/// that a file which is not here could be one.
pub(super) fn touches(event: &Yaml, files: &[String], are_all: bool) -> Option<bool> {
    let (listed, ignored) = (event.get("paths"), event.get("paths-ignore"));
    let Some(patterns) = listed.or(ignored) else {
        return Some(true);
    };
    let patterns = texts(patterns)?;
    let mut is_sure = are_all && !files.is_empty();
    for file in files {
        match last_fit(&patterns, file) {
            Some(is) if is == listed.is_some() => return Some(true),
            Some(_) => {}
            None => is_sure = false,
        }
    }
    is_sure.then_some(false)
}

/// GitHub goes by the order: the last pattern that fits decides, and one with a
/// `!` takes it out again.
fn last_fit(patterns: &[&str], name: &str) -> Option<bool> {
    let mut is_in = Some(false);
    for pattern in patterns {
        let (is_not, pattern) = match pattern.strip_prefix('!') {
            Some(pattern) => (true, pattern),
            None => (false, *pattern),
        };
        match fits(pattern, name, is_not) {
            Some(true) => is_in = Some(!is_not),
            Some(false) => {}
            // It changes nothing where it would say the same.
            None if is_in == Some(!is_not) => {}
            None => is_in = None,
        }
    }
    is_in
}

fn texts(list: &Yaml) -> Option<Vec<&str>> {
    match list {
        Yaml::String(one) => Some(vec![one]),
        Yaml::Sequence(all) => all.iter().map(Yaml::as_str).collect(),
        _ => None,
    }
}

/// None when it can't be told. `**/` may stand for nothing, or not: that asks
/// more often where it takes the branch in, and is not sure where it takes it
/// out.
fn fits(pattern: &str, branch: &str, is_not: bool) -> Option<bool> {
    if let Some(at) = pattern.find(['?', '+', '[', ']', '\\']) {
        // What stands before that can be read: `v[0-9]+` is never `fix/cart`.
        let mut read = pattern[..at].split('*').next()?.chars();
        // These two are about the letter before them.
        if pattern[at..].starts_with(['?', '+']) {
            read.next_back();
        }
        return (!branch.starts_with(read.as_str())).then_some(false);
    }
    let loose = matches(pattern, branch, true);
    let is_sure = !is_not || loose == matches(pattern, branch, false);
    is_sure.then_some(loose)
}

/// `**` is anything, and `*` anything but a `/`.
fn matches(pattern: &str, name: &str, loose: bool) -> bool {
    if loose
        && let Some(rest) = pattern.strip_prefix("**/")
        && matches(rest, name, loose)
    {
        return true;
    }
    let after = |rest: &str, end: usize| {
        let mut ends = (0..=end).filter(|at| name.is_char_boundary(*at));
        ends.any(|at| matches(rest, &name[at..], loose))
    };
    if let Some(rest) = pattern.strip_prefix("**") {
        return after(rest, name.len());
    }
    if let Some(rest) = pattern.strip_prefix('*') {
        return after(rest, name.find('/').unwrap_or(name.len()));
    }
    match pattern.chars().next() {
        None => name.is_empty(),
        Some(c) => name
            .strip_prefix(c)
            .is_some_and(|name| matches(&pattern[c.len_utf8()..], name, loose)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(event: &str, branch: &str) -> bool {
        let event: Yaml = serde_yaml_ng::from_str(event).unwrap();
        picks(&event, branch).is_some()
    }

    fn yaml(text: &str) -> Yaml {
        serde_yaml_ng::from_str(text).unwrap()
    }

    #[test]
    fn a_filter_takes_a_branch_or_not() {
        for (event, branch, wants) in [
            ("", "main", Some(true)),
            ("{ types: [opened] }", "main", Some(true)),
            ("{ branches: [main] }", "main", Some(true)),
            ("{ branches: main }", "main", Some(true)),
            ("{ branches: [main] }", "next", Some(false)),
            ("{ branches: ['release/**'] }", "release/1/x", Some(true)),
            ("{ branches: ['**', '!main'] }", "main", Some(false)),
            ("{ branches: ['!main', '**'] }", "main", Some(true)),
            ("{ branches: ['v[0-9]'] }", "v1", None),
            ("{ branches: ['v[0-9]'] }", "main", Some(false)),
            ("{ branches: ['v[0-9]', main, 'v*'] }", "v1", Some(true)),
            ("{ branches: [main, 'm?in'] }", "main", Some(true)),
            ("{ branches: }", "main", None),
            ("{ branches: [7] }", "main", None),
            ("{ branches-ignore: [main] }", "main", Some(false)),
            ("{ branches-ignore: [main] }", "next", Some(true)),
            ("{ branches-ignore: ['ma[a-i]n'] }", "main", None),
            ("{ tags: ['v*'] }", "main", Some(false)),
            ("{ tags-ignore: ['v*'] }", "main", Some(false)),
            ("{ tags: ['v*'], branches: [main] }", "main", Some(true)),
        ] {
            assert_eq!(takes(&yaml(event), branch), wants, "{event} {branch}");
        }
    }

    #[test]
    fn a_filter_takes_a_tag_or_not() {
        for (event, wants) in [
            ("", Some(true)),
            ("{ paths: [src] }", Some(true)),
            ("{ branches: [main] }", Some(false)),
            ("{ branches-ignore: [main] }", Some(false)),
            ("{ tags: ['v*'] }", Some(true)),
            ("{ tags: ['v*'], branches: [main] }", Some(true)),
            ("{ tags: ['next-*'] }", Some(false)),
            ("{ tags: ['v*', '!v2*'] }", Some(false)),
            ("{ tags: ['v[0-9]+'] }", None),
            ("{ tags: }", None),
            ("{ tags-ignore: ['v*'] }", Some(false)),
            ("{ tags-ignore: ['next-*'] }", Some(true)),
        ] {
            assert_eq!(takes_tag(&yaml(event), "v2.4.0"), wants, "{event}");
        }
    }

    #[test]
    fn a_filter_takes_files_or_not() {
        let files =
            |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
        for (event, names, wants) in [
            ("", &["a.md"][..], Some(true)),
            (
                "{ paths: ['server/**'] }",
                &["a.md", "server/x/y"],
                Some(true),
            ),
            (
                "{ paths: ['server/**'] }",
                &["a.md", "src/server/x"],
                Some(false),
            ),
            ("{ paths: ['**.md'] }", &["docs/a.md"], Some(true)),
            ("{ paths: ['*.md'] }", &["docs/a.md"], Some(false)),
            (
                "{ paths: ['server/**', '!server/*.md'] }",
                &["server/a.md"],
                Some(false),
            ),
            (
                "{ paths: ['server/**', '!server/*.md'] }",
                &["server/a.md", "server/b"],
                Some(true),
            ),
            ("{ paths: ['src/[ab]/**'] }", &["src/a/x"], None),
            ("{ paths: ['src/[ab]/**'] }", &["docs/x"], Some(false)),
            ("{ paths: }", &["a"], None),
            (
                "{ paths-ignore: ['docs/**'] }",
                &["docs/a", "docs/b"],
                Some(false),
            ),
            (
                "{ paths-ignore: ['docs/**'] }",
                &["docs/a", "src/b"],
                Some(true),
            ),
            ("{ paths-ignore: ['src/[ab]'] }", &["src/a"], None),
            ("{ paths: ['a'] }", &[], None),
        ] {
            let got = touches(&yaml(event), &files(names), true);
            assert_eq!(got, wants, "{event} {names:?}");
            // One that is not here could be one.
            let part = touches(&yaml(event), &files(names), false);
            assert_eq!(part, wants.filter(|is| *is), "{event} {names:?}");
        }
    }

    #[test]
    fn a_filter_that_picks_the_branch_out_is_found() {
        for (filter, branch, wants) in [
            ("[main]", "fix/cart", false),
            ("main", "main", true),
            ("[main, 'release/**']", "release/1.0", true),
            ("['release/**']", "release/1.0/x", true),
            ("['release/*']", "release/1.0/x", false),
            ("['release/*']", "release/1.0", true),
            ("['release/*']", "prerelease/1.0", false),
            ("['*-stable']", "v1-stable", true),
            ("['*-stable']", "a/v1-stable", false),
            ("['**-stable']", "a/v1-stable", true),
            ("['r\u{e9}*']", "r\u{e9}lease", true),
            // Every branch is ordinary CI.
            ("['**']", "release/1", false),
            ("['*']", "fix", false),
            ("['*', 'release/**']", "release/1", true),
            // `**/` may be nothing.
            ("['**/release']", "release", true),
            ("['**/release']", "a/b/release", true),
            ("['a/**/b']", "a/b", true),
            ("['a/**/b']", "a/x/y/b", true),
            ("['a/**/b']", "ab", false),
        ] {
            let event = format!("branches: {filter}");
            assert_eq!(asks(&event, branch), wants, "{filter} {branch}");
        }
    }

    #[test]
    fn a_filter_goes_by_its_order() {
        for (filter, branch, wants) in [
            ("['**', '!**', 'release/**']", "release/1", true),
            ("['**', 'release/**']", "release/1", false),
            ("['release/**', '**']", "release/1", false),
            ("['**', '!main']", "x", false),
            ("['**', '!main']", "main", false),
            ("['**', '!release/**', 'release/1']", "release/1", true),
            (
                "['release/**', '!release/**-alpha']",
                "release/1-alpha",
                false,
            ),
            ("['!release/1', 'release/**']", "release/1", true),
        ] {
            let event = format!("branches: {filter}");
            assert_eq!(asks(&event, branch), wants, "{filter} {branch}");
        }
    }

    #[test]
    fn a_filter_that_cannot_be_told_asks() {
        for (event, wants) in [
            ("branches: ['f[a-z]x']", true),
            ("branches: ['[a-z]*']", true),
            ("branches: ['*[a-z]']", true),
            ("branches: ['fi?x']", true),
            ("branches: ['fix?']", true),
            ("branches: ['fixe?']", true),
            ("branches: ['f+ix']", true),
            // What can be read of it is not this one.
            ("branches: [main, 'v[0-9]+', 'vx?', 'feat/v[0-9]']", false),
            ("branches: ['**', '!v[0-9]']", false),
            ("branches: ['**', 'f[a-z]x']", false),
            ("branches: ['f[a-z]x', '**']", false),
            ("branches: ['**', '!f[a-z]x']", true),
            ("branches: ['**', '!f[a-z]x', '**']", false),
            ("branches: ['f[a-z]x', '!**']", false),
            // With the slash it stays in, and without it goes.
            ("branches: ['**', '!**/fix']", true),
            ("branches: ['**', '!a/**/fix']", false),
            ("branches: [7]", true),
            ("branches: { main: }", true),
            ("branches:", true),
            ("branches-ignore: [main]", false),
            ("branches-ignore: main", false),
            ("branches-ignore: ['f[a-z]x']", false),
            ("branches-ignore: ['**', '!fix']", true),
            ("branches-ignore: [7]", true),
            ("branches-ignore: { main: }", true),
            ("branches-ignore:", true),
            ("tags: ['v*']", false),
            ("paths: [src]", false),
            ("", false),
        ] {
            assert_eq!(asks(event, "fix"), wants, "{event}");
        }
    }
}
