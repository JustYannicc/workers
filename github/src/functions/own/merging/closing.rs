//! Whether a merge closes an issue of another repository. GitHub does that for a
//! word like `Fixes` before it, in the text of the pull request and in the
//! message of each commit, wherever the account may close issues.

use serde_json::Value;

use super::super::super::shown::shown;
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
    let (there, item) = (seen.there(), seen.item());
    let tied = &item["closingIssuesReferences"];
    let nodes = tied["nodes"].as_array();
    let (Some(here), Some(name)) = (there["id"].as_str(), there["nameWithOwner"].as_str()) else {
        return Err("GitHub does not say which repository that is");
    };
    let is_other = |one: &Value| one["repository"]["id"].as_str() != Some(here);
    if nodes.is_some_and(|nodes| nodes.iter().any(is_other)) {
        return Ok(true);
    }
    let messages = seen.ends.as_ref().and_then(|ends| ends.messages.as_ref());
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

/// As GitHub puts them into the message of the merge: a word at the end of one
/// stands before what the next one begins with.
fn joined(texts: &[&str]) -> String {
    texts.join("\n\n")
}

/// Whether one of the words stands before an issue of another repository than
/// `own`, with nothing but signs between the two: as it is written, or as GitHub
/// shows it. A text that takes too long to tell counts as one.
fn closes_another(text: &str, own: &str) -> bool {
    names_another(text, own) || shown(text).is_none_or(|text| names_another(&text, own))
}

fn names_another(text: &str, own: &str) -> bool {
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
        if repository_in(after).is_some_and(|it| !it.eq_ignore_ascii_case(own)) {
            return true;
        }
    }
    false
}

/// The repository of an issue or a pull request at the start of a text:
/// `owner/name#1`, or its address on any host.
fn repository_in(text: &str) -> Option<String> {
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

    /// What GitHub shows is not known for sure: so what stands there counts too.
    #[test]
    fn a_text_goes_by_both() {
        let text = "Fixes <!-- acme/other#1 -->";
        assert!(closes_another(text, "acme/shop"));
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
            // As GitHub reads them, which linked each on 25 December 2026.
            r"Fixes acme/other\#1",
            r"Fixes acme\/other#1",
            "Fixes acme/other&num;1",
            "Fixes acme&sol;other#1",
            "Fixes&Tab;acme/other#1",
            "Fixes&colon; acme/other#1",
            "Fixes&nbsp;acme/other#1",
            "Fixes&ensp;acme/other#1",
            "&#70;ixes acme/other#&#49;",
            r"Fixes ac&#109;e/ot\-her#1",
            "Fixes https&colon;//github.com/acme/other/issues/1",
            "Fixes <!-- the retries -->acme/other#1",
            "Fixes <b title=\"> it\">acme/other#1</b>",
            "<b>Fixes</b> acme/other#1",
            "<p>Fixes&nbspacme/other#1</p>",
            "Fixes <i>&#97;cme&sol;other&num;1</i>",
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
            // Code, and what GitHub links to an issue of its own.
            r"Fix the pattern `acme\/.*\#\d+`, like acme/other#1",
            r"Fixes `s/a\/b/c\/d/` and C:\acme\other",
            "Fixes Vec<acme>, HashMap<a, b> and R&D",
            r"Fixes acme\/shop\#1 and <b>ACME/shop&num;2</b>",
            "Fixes acme/other<b>#1</b>",
            "Fixes acme/<!-- x -->other#1",
            "Fixes acme/other&amp;num;1",
            r"Fixes acme/other\\#1",
        ] {
            assert!(!closes(text), "{text}");
        }
    }
}
