//! Whether a shell command that ended with an error may have failed to open its
//! pull request. An address it printed can then be from something else, such as
//! the `cat body.md` before a `gh pr create --body-file body.md`.

use std::sync::LazyLock;

use regex::Regex;

use super::shell::{BACKGROUND, STARTS_CREATE, code_of, creates_in, regex, script_of};

/// A line that the next one goes on with.
static GOES_ON: LazyLock<Regex> = LazyLock::new(|| regex(r"(&&|\|)[^\S\n]*\n\s*"));
/// A script that stops at the first error, by its shell's flags or its own.
static STOPS: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?:^\s*(?:\S*/)?(?:ba|z|da|k)?sh|\bset)\s+",
        r"(?:-\w+\s+(?:pipefail\s+)?)*-(?:\w*e\w*|o\s+errexit)\b",
    ))
});
/// Conditions, loops, groups, waiting and a script's own end: whose status is
/// the script's can't be read from the order of its commands.
static UNCLEAR: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?:^|[^$])\(|(?:^|[\s;&|(])",
        r"(?:if|case|for|while|until|select|\{|exit|return|exec|wait|trap)(?:[\s;]|$)",
    ))
});
/// Commands that print no pull request's address on a line of its own.
static QUIET: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^\s*(?:cd|export|set|git\s+(?:-C\s+\S+\s+)?(?:add|commit|push|switch|checkout))(?:\s|$)",
    )
});

/// Whether the error with which `command` ended may be its create command's,
/// and an address in the output something else's. `killed`: it was stopped, so
/// nobody knows how far it came.
pub(super) fn may_have_failed(command: &str, killed: bool) -> bool {
    let script = script_of(command);
    let code = code_of(&script);
    let code = GOES_ON.replace_all(&code, "$1 ");
    let creates = |part: &str| !creates_in(part).is_empty();
    let blank = |c: char| c.is_whitespace() || c == '\'';
    let mut lists: Vec<&str> = code
        .split(['\n', ';'])
        .filter(|list| !list.trim_matches(blank).is_empty())
        .collect();
    let last = lists.pop().unwrap_or_default();
    let unclear = UNCLEAR.is_match(&code) || script.contains("$?");
    let stops = STOPS.is_match(&code) || STOPS.is_match(&code_of(command));
    if !(killed || stops || unclear || creates(last)) {
        // It went on after the create command, and the error is a later one's.
        return false;
    }
    // Unless nothing else would have printed one, had it failed:
    // `git push && gh pr create && gh pr checks`.
    let steps: Vec<&str> = last.split("&&").collect();
    let first = steps.iter().position(|step| creates(step));
    let alone = first.is_some_and(|at| {
        let before = lists.iter().chain(&steps[..at]);
        STARTS_CREATE.is_match(steps[at])
            && at + 1 < steps.len()
            && before
                .flat_map(|list| list.split("&&"))
                .all(|step| QUIET.is_match(step))
    });
    unclear || !alone || last.contains('|') || BACKGROUND.is_match(last)
}
