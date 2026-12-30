//! Whether a merge closes an issue of another repository. GitHub does that for a
//! word like `Fixes` before it, in the text of the pull request and in the
//! message of each commit, wherever the account may close issues.

use serde_json::Value;

use super::look::Seen;
use crate::repo::Repo;

const WORDS: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

pub(super) const CLOSES: &str = "it closes issues in other repositories";
/// On a line, where nobody knows that it does not.
pub(in super::super) const MAYBE: &str = ", may close issues elsewhere";

/// Whether it does, or why nobody can tell. One that is known to does, whatever
/// else GitHub left out.
pub(super) fn elsewhere(seen: &Seen) -> Result<bool, &'static str> {
    let ends = seen.ends.as_ref();
    let messages = ends.and_then(|ends| ends.messages.as_deref());
    of(seen.there(), seen.item(), messages)
}

/// The same for one pull request of a repository, with the messages of its commits.
pub(super) fn of(
    there: &Value,
    item: &Value,
    messages: Option<&[String]>,
) -> Result<bool, &'static str> {
    let tied = &item["closingIssuesReferences"];
    let nodes = tied["nodes"].as_array();
    let (Some(here), Some(name)) = (there["id"].as_str(), there["nameWithOwner"].as_str()) else {
        return Err("GitHub does not say which repository that is");
    };
    let is_other = |one: &Value| one["repository"]["id"].as_str() != Some(here);
    if nodes.is_some_and(|nodes| nodes.iter().any(is_other)) {
        return Ok(true);
    }
    let (head, title) = (item["headRefName"].as_str(), item["title"].as_str());
    // `null` for one without a text.
    let body = item["body"].as_str().unwrap_or_default();
    let title = title.unwrap_or_default();
    let squashed = messages.into_iter().flatten().map(String::as_str);
    let squashed: Vec<&str> = std::iter::once(title).chain(squashed).collect();
    let merged = [head.unwrap_or_default(), title, body];
    if [&merged[..], &squashed]
        .iter()
        .any(|texts| closes_another(&joined(texts), name))
    {
        return Ok(true);
    }
    if nodes.is_none_or(|nodes| tied["totalCount"] != nodes.len()) {
        return Err("GitHub does not say which issues it closes, or there are too many");
    }
    if head.is_none() || title.is_empty() || messages.is_none() {
        return Err("GitHub does not say what the messages of its commits are");
    }
    Ok(false)
}

/// Whether the merge of a pull request closes one once it has this title and this
/// text; the other one of the two stays as it is. Nothing merges an issue.
pub(in super::super) fn after_edit(there: &Value, [title, body]: [Option<&str>; 2]) -> bool {
    let item = &there["item"];
    let now = |new: Option<&str>, field: &str| {
        let text = new.or(item[field].as_str());
        text.unwrap_or_default().to_string()
    };
    let texts = [
        now(None, "headRefName"),
        now(title, "title"),
        now(body, "body"),
    ];
    let own = there["nameWithOwner"].as_str().unwrap_or_default();
    item["__typename"] != "Issue"
        && closes_another(&joined(&texts.each_ref().map(String::as_str)), own)
}

/// The same by what the call says alone, for its line.
pub(in super::super) fn says(repo: &Repo, texts: [Option<&str>; 2]) -> &'static str {
    let (_, owner, name) = repo.parts();
    let text = joined(&texts.map(Option::unwrap_or_default));
    match closes_another(&text, &format!("{owner}/{name}")) {
        true => MAYBE,
        false => "",
    }
}

/// Whether a commit with this text closes an issue, of whatever repository.
pub(super) fn may_close(text: &str) -> bool {
    is_closed(text, |before, after| {
        let is_number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
        let short = after.get(..3);
        let short = short.filter(|short| short.eq_ignore_ascii_case("GH-"));
        (before.ends_with('#') && is_number(after))
            || short.is_some_and(|_| is_number(&after[3..]))
            || repository_in(after).is_some()
    })
}

/// As GitHub puts them into the message of the merge: a word at the end of one
/// stands before what the next one begins with.
pub(super) fn joined(texts: &[&str]) -> String {
    texts.join("\n\n")
}

/// Whether one of the words stands before an issue of another repository than
/// `own`, with nothing but signs between the two.
fn closes_another(text: &str, own: &str) -> bool {
    is_closed(text, |_, after| {
        repository_in(after).is_some_and(|it| !it.eq_ignore_ascii_case(own))
    })
}

/// Whether one of the words stands before something that `is_it`: it gets the signs
/// between the two, and the text from the first letter after them.
fn is_closed(text: &str, is_it: impl Fn(&str, &str) -> bool) -> bool {
    let is_letter = |c: char| c.is_alphanumeric();
    let mut rest = text;
    while let Some(start) = rest.find(is_letter) {
        let word = &rest[start..];
        let end = word.find(|c: char| !is_letter(c)).unwrap_or(word.len());
        rest = &word[end..];
        if !WORDS
            .iter()
            .any(|one| word[..end].eq_ignore_ascii_case(one))
        {
            continue;
        }
        let after = rest.trim_start_matches(|c: char| !is_letter(c));
        if is_it(&rest[..rest.len() - after.len()], after) {
            return true;
        }
    }
    false
}

/// The repository of an issue or a pull request at the start of a text:
/// `owner/name#1`, or its address on any host.
fn repository_in(text: &str) -> Option<String> {
    // No name is as long, and a text made for it would take ever longer.
    let text = &text[..text.floor_char_boundary(300)];
    let is_part = |c: char| c.is_alphanumeric() || "-_./#:".contains(c);
    let text = &text[..text.find(|c: char| !is_part(c)).unwrap_or(text.len())];
    let is_number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    if let Some((name, number)) = text.split_once('#')
        && name.split('/').filter(|part| !part.is_empty()).count() == 2
        && is_number(number)
    {
        return Some(name.to_string());
    }
    let address = text.split_once("://").map_or(text, |(_, address)| address);
    let parts: Vec<&str> = address.split('/').collect();
    match parts[..] {
        [_, owner, name, "issues" | "pull" | "pulls", number, ..] if is_number(number) => {
            Some(format!("{owner}/{name}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A merge and every edit wait for each other while it is read.
    #[test]
    fn a_long_text_is_read_in_no_time() {
        let began = std::time::Instant::now();
        for part in ["fix.", "fix ", "fix#", "fix/a/b", "..", "fix"] {
            let text = part.repeat(200_000 / part.len());
            assert!(!closes_another(&text, "acme/shop"), "{part}");
            let text = text + " fixes acme/other#1";
            assert!(closes_another(&text, "acme/shop"), "{part}");
        }
        // Letter by letter, and not each with every other: a busy machine takes seconds.
        assert!(began.elapsed().as_secs() < 30, "{:?}", began.elapsed());
        // It ends within a letter of two bytes.
        let odd = format!("Fixes a{}", "\u{e9}".repeat(400));
        assert!(!closes_another(&odd, "acme/shop"));
        let name = "n".repeat(100);
        assert!(closes_another(&format!("Fixes acme/{name}#1"), "acme/shop"));
    }

    #[test]
    fn a_word_before_any_issue_may_close_it() {
        for text in [
            "Fixes #12",
            "closed: #3",
            "Resolves GH-12",
            "Fixes acme/shop#12",
            "Fixes acme/other#12",
            "Retry\n\nFixes https://github.com/acme/shop/issues/3",
        ] {
            assert!(may_close(text), "{text}");
        }
        for text in [
            "",
            "Retry (#12)",
            "Fixes the retries of #12",
            "Fixes 12",
            "See GH-12",
            "Fixes GH-x",
        ] {
            assert!(!may_close(text), "{text}");
        }
    }

    #[test]
    fn a_word_before_an_issue_of_another_repository_closes_it() {
        let closes = |text: &str| closes_another(text, "Acme/Shop");
        for word in WORDS {
            assert!(closes(&format!("{word} acme/other#12")), "{word}");
            assert!(
                closes(&format!("{}: acme/other#12", word.to_uppercase())),
                "{word}"
            );
        }
        for text in [
            "Retry (fixes acme/other#12)",
            "Fixes #3, closes acme/other#4",
            "Resolves\nacme/other#1",
            "- Fixes: `acme/other#1`",
            "Fixes [acme/other#1](https://github.com/acme/other/issues/1)",
            "Fixes https://github.com/acme/other/issues/12",
            "fixed http://www.github.com/acme/other/pull/12#issuecomment-1",
            "closes github.com/acme/other/issues/12.",
            "auto-fix acme/other#1",
            "Fix fixes acme/other#1",
            "Fixes acme/shop.js#1",
        ] {
            assert!(closes(text), "{text}");
        }
        for text in [
            "",
            "Fixes #12",
            "Fixes acme/shop#12 and https://github.com/ACME/shop/issues/3",
            "Like acme/other#12, which fixes it",
            "Fixes the retries of acme/other#12",
            "prefixes acme/other#12",
            "fixesacme/other#12",
            "Fixes acme/other",
            "Fixes src/a.ts and https://github.com/acme/other",
            "Fixes acme/other#next",
        ] {
            assert!(!closes(text), "{text}");
        }
    }
}
