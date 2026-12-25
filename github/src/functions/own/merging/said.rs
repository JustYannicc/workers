//! The line a person reads before they allow a merge, and what its answer says.

use super::super::super::line::{Deploys, Heard, LINE, quoted, short, whole};
use super::super::super::pr::{MergeMethod, MergeRequest};

pub(super) const TOO_LONG: &str =
    "The repository and the branch have to fit into the line a person reads, and here they don't.";
/// A merge queue decides how it merges.
const QUEUE: &str = ", by merge queue";
const UNCHECKED: &str = ", no check ran";

/// Which of the two functions it is about: a bot that lands there gets it from the
/// one, and is gone past by the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Which {
    Open,
    Any,
}

impl Which {
    fn with_bot(self) -> [&'static str; 2] {
        match self {
            Self::Open => [", by its landing bot", "go to a landing bot"],
            Self::Any => [", past its landing bot", "pass a landing bot"],
        }
    }
}

fn long(text: &str) -> usize {
    text.chars().count()
}

/// What it does beside the merge: first what is known, then what it may do as far
/// as anybody can tell. `deploys`: how many letters its names may take.
fn beside(heard: &Heard, bot: Option<bool>, which: Which, deploys: usize) -> String {
    let mut known = String::new();
    let mut maybe = Vec::new();
    match &heard.deploys {
        Some(told) if !told.is_unnamed() => known.push_str(&told.words(deploys)),
        _ => maybe.push("deploy"),
    }
    let [with_bot, maybe_bot] = which.with_bot();
    for (is, says, may) in [
        (heard.github, ", changes .github", "change .github"),
        (
            heard.elsewhere,
            ", closes issues elsewhere",
            "close issues elsewhere",
        ),
        (bot, with_bot, maybe_bot),
    ] {
        match is {
            Some(true) => known.push_str(says),
            Some(false) => {}
            None => maybe.push(may),
        }
    }
    match maybe[..] {
        [] => {}
        [one] => known.push_str(&format!(", may {one}")),
        [ref all @ .., last] => known.push_str(&format!(", may {} or {last}", all.join(", "))),
    }
    known
}

/// The most that takes with no name in it: room for that is always kept, so that
/// what a list or GitHub says, or does not say in time, refuses no call.
fn most_beside(which: Which) -> usize {
    let told = |sure: &[&str], maybe: &[&str]| Deploys {
        sure: sure.iter().map(|name| name.to_string()).collect(),
        maybe: maybe.iter().map(|name| name.to_string()).collect(),
        is_unknown: false,
    };
    let any = [None, Some(true)];
    let mut most = 0;
    for deploys in [None, Some(told(&["a"], &[])), Some(told(&[], &["a"]))] {
        for github in any {
            for elsewhere in any {
                let heard = Heard {
                    deploys: deploys.clone(),
                    github,
                    elsewhere,
                    ..Heard::default()
                };
                let with = any.map(|bot| long(&beside(&heard, bot, which, 0)));
                most = with.into_iter().fold(most, usize::max);
            }
        }
    }
    most
}

/// What is merged, which commit and into what: whole, or none. What it does beside
/// that. Then the title and why it asks, as far as they fit. `bot`: whether one
/// lands there. What is not known is said as well.
pub(super) fn line(
    call: &MergeRequest,
    heard: &Heard,
    bot: Option<bool>,
    which: Which,
) -> Option<String> {
    let mut line = format!("GitHub: merge pull request #{}", call.number);
    let mut how = format!(" in {}", whole(call.repo.as_str()));
    if let Some(head) = &call.head_sha {
        how.push_str(&format!(", at {}", short(head)));
    }
    let into = |base: &str| format!(", into {}", whole(base));
    let is_auto = call.auto == Some(true);
    let method = match call.method {
        MergeMethod::Merge => ", merge commit",
        MergeMethod::Squash => ", squashed",
        MergeMethod::Rebase => ", rebased",
    };
    let mut after = String::new();
    if call.delete_branch == Some(true) {
        after.push_str(", deleting its branch");
    }
    if is_auto {
        after.push_str(", now or later, with new pushes");
    }
    let kept = long(method).max(long(QUEUE)) + most_beside(which);
    let fixed = long(&line) + long(&how) + long(&after) + kept;
    let fits = |into: &String| fixed + long(into) <= LINE;
    let into = match (&call.base, &heard.base) {
        (Some(base), _) => Some(into(base)).filter(&fits)?,
        // The call does not say it: then it is told where there is room for it.
        (None, told) => {
            let told = told.as_deref().map(into).filter(&fits);
            told.or_else(|| Some(", into its branch".to_string()).filter(&fits))?
        }
    };
    how.push_str(&into);
    how.push_str(if heard.queue == Some(true) {
        QUEUE
    } else {
        method
    });
    how.push_str(&after);

    let mut left = LINE - fixed - long(&into);
    if heard.unchecked && left >= long(UNCHECKED) {
        how.push_str(UNCHECKED);
        left -= long(UNCHECKED);
    }
    // The names of what it deploys come before the title, which gets half of it.
    let title = heard.title.as_deref().map(|title| quoted(title, 60));
    let of_title = title.map_or(0, |title| 1 + long(&title)).min(left / 2);
    how.push_str(&beside(heard, bot, which, Deploys::LEAST + left - of_title));

    let mut left = LINE.checked_sub(long(&line) + long(&how))?;
    if let Some(title) = heard.title.as_ref().filter(|_| left > 12) {
        let title = quoted(title, (left - 1).min(60));
        left -= 1 + long(&title);
        line.push_str(&format!(" {title}"));
    }
    line.push_str(&how);
    const SINCE: &str = ". It asks since ";
    if let Some(why) = heard.why.as_ref().filter(|_| left > SINCE.len() + 12) {
        line.push_str(SINCE);
        let most = left - SINCE.len();
        if long(why) <= most {
            line.push_str(why);
        } else {
            line.extend(why.chars().take(most - 1));
            line.push('…');
        }
    }
    Some(line)
}

/// The same for whoever called it, whole: none when there is nothing beside the
/// merge, and that is known.
pub(super) fn sets_off(heard: &Heard) -> Option<String> {
    let unchecked = if heard.unchecked { UNCHECKED } else { "" };
    let all = beside(heard, Some(false), Which::Any, usize::MAX) + unchecked;
    all.strip_prefix(", ").map(str::to_string)
}
