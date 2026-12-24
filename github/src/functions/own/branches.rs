//! Whether a workflow's filter of branches picks one out, such as
//! `release/**`. A filter that takes every branch is ordinary CI and picks
//! none.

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
