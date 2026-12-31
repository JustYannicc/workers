//! The filters of a workflow: whether one of branches picks a branch out, such as
//! `release/**`, where one that takes every branch is ordinary CI and picks none.
//! And whether what happens to a branch, or to some files, starts the workflow.

use serde_yaml_ng::Value as Yaml;

use super::workflows::{is_empty, part, text};

/// Nobody writes a longer pattern by hand. What it takes nobody can tell.
const LONGEST: usize = 1_000;
const UNREAD: Option<&str> = Some("has a filter of branches that can't be read");

/// `event`: what the workflow says of `push`, or of `workflow_run`.
pub(super) fn picks(event: &Yaml, branch: &str) -> Option<&'static str> {
    if let Some(ignored) = part(event, "branches-ignore") {
        let is_plain = texts(ignored).is_some_and(|all| !all.iter().any(|p| p.starts_with('!')));
        if !is_plain {
            return UNREAD;
        }
    }
    let patterns = texts(part(event, "branches")?).filter(|all| !all.is_empty());
    let Some(patterns) = patterns else {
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
    if let Some(ignored) = part(event, "branches-ignore") {
        return last_fit(&texts(ignored)?, branch, fits).map(|is| !is);
    }
    match part(event, "branches") {
        Some(listed) => last_fit(&texts(listed)?, branch, fits),
        // With tags alone no branch counts.
        None => is_without(event, ["tags", "tags-ignore"]),
    }
}

/// Whether an event has no filter of the other kind: none for one that is empty.
fn is_without(event: &Yaml, keys: [&str; 2]) -> Option<bool> {
    let filters: Vec<_> = keys.iter().filter_map(|key| part(event, key)).collect();
    if filters.iter().any(|list| !is_empty(list)) {
        return Some(false);
    }
    filters.is_empty().then_some(true)
}

/// The same for a new tag.
pub(super) fn takes_tag(push: &Yaml, tag: &str) -> Option<bool> {
    if let Some(ignored) = part(push, "tags-ignore") {
        return last_fit(&texts(ignored)?, tag, fits).map(|is| !is);
    }
    match part(push, "tags") {
        Some(listed) => last_fit(&texts(listed)?, tag, fits),
        // With branches alone no tag counts.
        None => is_without(push, ["branches", "branches-ignore"]),
    }
}

/// Whether a list of names of workflows takes one. GitHub does not say whether a `*`
/// stops at a `/` there, nor whether capitals count: nobody can tell where that matters.
pub(super) fn takes_name(listed: &Yaml, name: &str) -> Option<bool> {
    let all: Vec<String> = match listed {
        Yaml::Sequence(all) => all.iter().map(text).collect::<Option<_>>()?,
        one => vec![text(one)?],
    };
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    last_fit(&all, name, fits_name)
}

/// The same for one of its patterns. `is_not`: it takes the workflow out again.
pub(super) fn fits_name(pattern: &str, name: &str, is_not: bool) -> Option<bool> {
    if pattern == name {
        // Somebody can mean the name as it is, or not know that these are signs.
        let has_sign = pattern.contains(['?', '+', '[', ']', '*', '\\']);
        return (!is_not || !has_sign).then_some(true);
    }
    if pattern.len() > LONGEST {
        return None;
    }
    let (pieces, is_whole) = pieces(pattern);
    let name: Vec<char> = name.chars().collect();
    if !is_whole {
        // What stands before the sign can be read: `Docs[12]` is never `Build`.
        let starts = [&pieces[..], &[Piece::Any(true)]].concat();
        return (!walks(&starts, &name, true, true)).then_some(false);
    }
    let fits = |is_loose| walks(&pieces, &name, is_loose, is_loose);
    match (fits(true), fits(false)) {
        (false, _) => Some(false),
        (_, true) => Some(true),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
enum Piece {
    Is(char),
    /// `**`, and without that `*`, which stops at a `/`.
    Any(bool),
    /// `**/`, which may stand for nothing, or not.
    Folders,
}

/// A pattern up to the first sign that is about single letters, and whether that is all
/// of it. A sign after a backslash is itself.
fn pieces(pattern: &str) -> (Vec<Piece>, bool) {
    let mut all = Vec::new();
    let mut rest = pattern.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\\' => all.push(Piece::Is(rest.next().unwrap_or(c))),
            '*' if rest.next_if_eq(&'*').is_none() => all.push(Piece::Any(false)),
            '*' if rest.next_if_eq(&'/').is_some() => all.push(Piece::Folders),
            '*' => all.push(Piece::Any(true)),
            // These two are about what stands before them.
            '?' | '+' => {
                all.pop();
                return (all, false);
            }
            '[' | ']' => return (all, false),
            c => all.push(Piece::Is(c)),
        }
    }
    (all, true)
}

/// `is_loose`: capitals don't count, and a `*` is anything. `may_skip`: `**/` may be
/// nothing.
fn walks(pieces: &[Piece], name: &[char], is_loose: bool, may_skip: bool) -> bool {
    let is_same = |a: char, b: char| a == b || (is_loose && a.to_lowercase().eq(b.to_lowercase()));
    // Up to which letters of the name the pieces so far can reach.
    let mut ends = vec![false; name.len() + 1];
    ends[0] = true;
    for piece in pieces {
        let mut next = vec![false; ends.len()];
        // Whether they could reach any letter up to there.
        let mut ever = false;
        for at in 0..ends.len() {
            let before = at.checked_sub(1).map(|last| (last, name[last]));
            next[at] = match piece {
                Piece::Is(c) => before.is_some_and(|(last, is)| ends[last] && is_same(*c, is)),
                Piece::Any(is_wide) => {
                    let goes_on = |is: char| is_loose || *is_wide || is != '/';
                    ends[at] || before.is_some_and(|(last, is)| next[last] && goes_on(is))
                }
                Piece::Folders => {
                    (may_skip && ends[at]) || (ever && before.is_some_and(|(_, is)| is == '/'))
                }
            };
            ever |= ends[at];
        }
        ends = next;
    }
    ends[name.len()]
}

/// Whether one of these files is one that the workflow takes. `are_all`: without
/// that a file which is not here could be one.
pub(super) fn touches(event: &Yaml, files: &[String], are_all: bool) -> Option<bool> {
    let (listed, ignored) = (part(event, "paths"), part(event, "paths-ignore"));
    let Some(patterns) = listed.or(ignored) else {
        return Some(true);
    };
    let patterns = texts(patterns)?;
    let mut is_sure = are_all && !files.is_empty();
    for file in files {
        match last_fit(&patterns, file, fits) {
            Some(is) if is == listed.is_some() => return Some(true),
            Some(_) => {}
            None => is_sure = false,
        }
    }
    is_sure.then_some(false)
}

/// GitHub goes by the order: the last pattern that fits decides, and one with a
/// `!` takes it out again. It wants one without a `!` at least, and does not say what it
/// makes of a list that has none.
fn last_fit(
    patterns: &[&str],
    name: &str,
    fits: impl Fn(&str, &str, bool) -> Option<bool>,
) -> Option<bool> {
    if patterns.iter().all(|pattern| pattern.starts_with('!')) {
        return None;
    }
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
    if pattern.len() > LONGEST {
        return None;
    }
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

/// `**` is anything, and `*` anything but a `/`. `loose`: `**/` may stand for nothing.
/// Nothing in it is about single letters: see [`fits`].
fn matches(pattern: &str, name: &str, loose: bool) -> bool {
    let name: Vec<char> = name.chars().collect();
    walks(&pieces(pattern).0, &name, false, loose)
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

    /// GitHub says that these take patterns, and how a sign is written that is itself.
    #[test]
    fn a_list_takes_the_name_of_a_workflow_or_not() {
        for (list, name, wants) in [
            ("[Build]", "Build", Some(true)),
            ("Build", "Build", Some(true)),
            ("[Build]", "Docs", Some(false)),
            ("['*']", "Build", Some(true)),
            ("['Build*']", "Build and test", Some(true)),
            ("['Build*']", "Docs", Some(false)),
            ("['*', '!Docs']", "Build", Some(true)),
            ("['*', '!Docs']", "Docs", Some(false)),
            ("['!Docs', '*']", "Docs", Some(true)),
            ("['Build \\+ Test']", "Build + Test", Some(true)),
            ("['Build \\+ Test']", "Build Test", Some(false)),
            ("[\"Build C\\\\+\\\\+\"]", "Build C++", Some(true)),
            ("['\\*']", "Build", Some(false)),
            ("[2024, true]", "2024", Some(true)),
            ("[2024, true]", "true", Some(true)),
            // As somebody writes it who does not know that these are signs.
            ("['Build C++']", "Build C++", Some(true)),
            ("['Build (a?)']", "Build (a?)", Some(true)),
            // About single letters: not looked at any closer.
            ("['Build[12]']", "Build1", None),
            ("['Build[12]']", "Docs1", Some(false)),
            ("['Builds?']", "Build", None),
            ("['Bu+ild']", "Buuild", None),
            // Behind a `!` that one may be about the name, or about other ones.
            ("['**', '!Build + Test']", "Build + Test", None),
            ("['**', '!Build (a?)']", "Build (a?)", None),
            ("['**', '!Build[12]']", "Build[12]", None),
            ("['**', '!Docs*']", "Docs*", None),
            ("['**', '!Build \\+ Test']", "Build + Test", Some(false)),
            // Whether that stands for nothing too.
            ("['**/Build']", "Build", None),
            ("['**/Build']", "CI/Build", Some(true)),
            ("['**/Build']", "a/b/Build", Some(true)),
            ("['**/Build']", "Docs", Some(false)),
            ("['**', '!**/Build']", "Build", None),
            ("['**', '!**/Build']", "CI/Build", Some(false)),
            // GitHub does not say whether it stops there.
            ("['*']", "CI / Build", None),
            ("['*', '!C*']", "CI / Build", None),
            ("['**']", "CI / Build", Some(true)),
            ("['*', '!C**']", "CI / Build", Some(false)),
            // Nor whether capitals count.
            ("[build]", "Build", None),
            ("['*', '!docs']", "Docs", None),
            // Nor what these are.
            ("[]", "Build", None),
            ("", "Build", None),
            ("['!Docs']", "Build", None),
            ("{ a: b }", "Build", None),
            ("[[Build]]", "Build", None),
        ] {
            assert_eq!(takes_name(&yaml(list), name), wants, "{list} {name}");
        }
        // One that is made to take long.
        let long = format!("['{}b']", "*a".repeat(200));
        assert_eq!(takes_name(&yaml(&long), &"a".repeat(400)), Some(false));
        let longer = format!("['{}b']", "*a".repeat(LONGEST));
        assert_eq!(takes_name(&yaml(&longer), &"a".repeat(400)), None);
    }

    /// What GitHub makes of these it does not say.
    #[test]
    fn a_filter_that_says_nothing_takes_nothing_for_sure() {
        for event in [
            "{ branches: [] }",
            "{ branches: ['!next'] }",
            "{ branches-ignore: ['!next'] }",
            "{ tags: }",
            "{ tags: [] }",
            "{ tags-ignore: '' }",
        ] {
            assert_eq!(takes(&yaml(event), "main"), None, "{event}");
        }
        assert_eq!(takes(&yaml("{ Branches: [next] }"), "main"), Some(false));
        assert_eq!(takes(&yaml("{ tags: [1.0] }"), "main"), Some(false));
        for event in [
            "{ tags: [] }",
            "{ tags: ['!v1'] }",
            "{ branches: }",
            "{ branches-ignore: [] }",
        ] {
            assert_eq!(takes_tag(&yaml(event), "v2.4.0"), None, "{event}");
        }
        for event in ["{ paths: [] }", "{ paths: ['!docs/**'] }"] {
            let files = ["src/a".to_string()];
            assert_eq!(touches(&yaml(event), &files, true), None, "{event}");
        }
        assert!(asks("{ branches: [] }", "fix/cart"));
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
        // A long one.
        let long = format!("{{ paths: ['{}b'] }}", "*a".repeat(200));
        let name = "a".repeat(400);
        assert_eq!(touches(&yaml(&long), &files(&[&name]), true), Some(false));
        // One that is too long to be looked at.
        let longer = format!("{{ paths: ['{}b'] }}", "*a".repeat(LONGEST));
        assert_eq!(touches(&yaml(&longer), &files(&[&name]), true), None);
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
