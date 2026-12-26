//! The line a person reads before they allow a merge, and what its answer says.

use super::super::super::line::{Deploys, Heard, LINE, quoted, short, whole};
use super::super::super::pr::{MergeMethod, MergeRequest};

pub(super) const TOO_LONG: &str =
    "The repository and the branch have to fit into the line a person reads, and here they don't.";
/// A merge queue decides how it merges.
const QUEUE: &str = ", by merge queue";
const UNCHECKED: &str = ", no check ran";
const SINCE: &str = ". It asks since ";
const UNKNOWN: &str = ". Why it asks could not be looked up";
/// The least that is said of others that are merged with it.
const AND_MORE: &str = " and more";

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

/// Which others are merged with it, in at most so many letters: as many numbers as
/// fit, or that there are some. Nothing when not even that fits.
fn beside_it(along: Option<&[u64]>, most: usize) -> String {
    let with = |shown: usize, all: &[u64]| {
        let numbers: Vec<String> = all[..shown].iter().map(|n| format!("#{n}")).collect();
        let more = match all.len() - shown {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        format!(", also merges {}{more}", numbers.join(", "))
    };
    let mut ways: Vec<String> = match along {
        Some([]) => return String::new(),
        Some(all) => (1..=all.len())
            .rev()
            .map(|shown| with(shown, all))
            .collect(),
        None => vec![", may merge others along".to_string()],
    };
    ways.push(AND_MORE.into());
    let fits = ways.into_iter().find(|way| long(way) <= most);
    fits.unwrap_or_default()
}

/// Which workflows did nothing for it.
fn skipped(files: &[String]) -> String {
    let names: Vec<String> = files.iter().map(|file| quoted(file, 60)).collect();
    match files.len() {
        0 => String::new(),
        1 => format!(", {} was skipped", names[0]),
        _ => format!(", {} were skipped", names.join(", ")),
    }
}

/// Which files it changes that its checks run, in at most so many letters: with
/// names, without, or not at all.
fn hint(used: &[String], most: usize) -> String {
    let named = |shown: usize| {
        let names: Vec<String> = used[..shown].iter().map(|path| quoted(path, 60)).collect();
        let more = match used.len() - shown {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        format!(", changes {}{more}, which its checks run", names.join(", "))
    };
    if used.is_empty() {
        return String::new();
    }
    let short = ", changes what its checks run".to_string();
    let mut ways = (1..=used.len().min(5)).rev().map(named).chain([short]);
    ways.find(|way| long(way) <= most).unwrap_or_default()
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
    // A queue decides that itself, and then it is said where there is room for it.
    let keeps_commits = matches!(call.method, MergeMethod::Merge);
    let of_along = if keeps_commits { long(AND_MORE) } else { 0 };
    let kept = long(method).max(long(QUEUE)) + most_beside(which) + of_along;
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

    // What the words beside it leave of their room, but for what their names may take.
    let words = long(&beside(heard, bot, which, 0)) + Deploys::LEAST;
    let mut left = LINE - fixed - long(&into) + most_beside(which).saturating_sub(words);
    if heard.unchecked && left >= long(UNCHECKED) {
        how.push_str(UNCHECKED);
        left -= long(UNCHECKED);
    }
    // By their names, or that there was one.
    let short = match heard.skipped.len() {
        0 => "",
        1 => ", a check was skipped",
        _ => ", checks were skipped",
    };
    let ways = [skipped(&heard.skipped), short.to_string()];
    if let Some(skipped) = ways.iter().find(|way| long(way) <= left) {
        how.push_str(skipped);
        left -= long(skipped);
    }
    let along = match keeps_commits || heard.queue == Some(true) {
        true => beside_it(heard.along.as_deref(), (of_along + left).min(60)),
        false => String::new(),
    };
    left = left + of_along - long(&along);
    // The names of what it deploys come before the title, which gets half of it.
    let title = heard.title.as_deref().map(|title| quoted(title, 60));
    let of_title = title.map_or(0, |title| 1 + long(&title)).min(left / 2);
    how.push_str(&beside(heard, bot, which, Deploys::LEAST + left - of_title));
    how.push_str(&along);

    let mut left = LINE.checked_sub(long(&line) + long(&how))?;
    // A hint gives way to everything else: to the title and to why it asks too.
    let title = heard.title.as_deref().map(|title| quoted(title, 60));
    let of_title = title.map_or(0, |title| 1 + long(&title));
    let of_why = match &heard.why {
        Some(why) => SINCE.len() + long(why),
        None if heard.is_why_unknown => UNKNOWN.len(),
        None => 0,
    };
    let hint = hint(&heard.used, left.saturating_sub(of_title + of_why));
    left -= long(&hint);
    how.push_str(&hint);
    if let Some(title) = heard.title.as_ref().filter(|_| left > 12) {
        let title = quoted(title, (left - 1).min(60));
        left -= 1 + long(&title);
        line.push_str(&format!(" {title}"));
    }
    line.push_str(&how);
    if heard.why.is_none() && heard.is_why_unknown && left >= UNKNOWN.len() {
        line.push_str(UNKNOWN);
    }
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
    let along = beside_it(heard.along.as_deref(), usize::MAX);
    let hint = hint(&heard.used, usize::MAX);
    let all = beside(heard, Some(false), Which::Any, usize::MAX) + &along + unchecked;
    let all = all + &skipped(&heard.skipped) + &hint;
    all.strip_prefix(", ").map(str::to_string)
}
