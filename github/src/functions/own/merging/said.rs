//! The line a person reads before they allow a merge.

use super::super::super::line::{Heard, LINE, quoted, short, whole};
use super::super::super::pr::{MergeMethod, MergeRequest};
use super::closing;

pub(super) const TOO_LONG: &str =
    "The repository and the branch have to fit into the line a person reads, and here they don't.";
const PAST: &str = ", past its landing bot";
const MAYBE: &str = ", maybe past a landing bot";
const ELSEWHERE: &str = ", closes issues elsewhere";
/// A merge queue decides how it merges.
const QUEUE: &str = ", by its merge queue";
const MAYBE_QUEUE: &str = " or by a queue";

/// What is merged, which commit and into what: whole, or none. Then the title and
/// why it asks, as far as they fit. `bot`: whether one lands there otherwise. What
/// is not known is said as well.
pub(super) fn line(call: &MergeRequest, heard: &Heard, bot: Option<bool>) -> Option<String> {
    let long = |text: &str| text.chars().count();
    let mut line = format!("GitHub: merge pull request #{}", call.number);
    let mut how = format!(" in {}", whole(call.repo.as_str()));
    if let Some(head) = &call.head_sha {
        how.push_str(&format!(", commit {}", short(head)));
    }
    if let Some(base) = &call.base {
        how.push_str(&format!(", into {}", whole(base)));
    }
    let is_auto = call.auto == Some(true);
    let method = match call.method {
        MergeMethod::Merge => ", with a merge commit",
        MergeMethod::Squash => ", squashed",
        MergeMethod::Rebase => ", rebased",
    };
    let way = match heard.queue {
        Some(true) => QUEUE.into(),
        None if is_auto => format!("{method}{MAYBE_QUEUE}"),
        _ => method.to_string(),
    };
    let mut after = String::new();
    if call.delete_branch == Some(true) {
        after.push_str(", deleting its branch");
    }
    if is_auto {
        after.push_str(", now or later, with what is pushed by then");
    }
    // Room for the longest of it always: a call is not refused by what a list or
    // GitHub says, or does not say in time.
    let longest = long(method) + if is_auto { long(MAYBE_QUEUE) } else { 0 };
    let longest = longest.max(long(QUEUE)) + long(MAYBE) + long(closing::MAYBE);
    let mut left = LINE.checked_sub(long(&line) + long(&how) + long(&after) + longest)?;
    how.push_str(&way);
    how.push_str(&after);
    if let Some(title) = heard.title.as_ref().filter(|_| left > 12) {
        let title = quoted(title, (left - 1).min(60));
        left -= 1 + long(&title);
        line.push_str(&format!(" {title}"));
    }
    line.push_str(&how);
    line.push_str(match bot {
        Some(true) => PAST,
        Some(false) => "",
        None => MAYBE,
    });
    line.push_str(match heard.elsewhere {
        Some(true) => ELSEWHERE,
        Some(false) => "",
        None => closing::MAYBE,
    });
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
