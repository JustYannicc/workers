//! Whether a merge closes an issue of another repository. GitHub does that for a
//! word like `Fixes` before it, in the text of the pull request and in the
//! message of each commit, wherever the account may close issues.

use serde_json::Value;

use super::look::Seen;

const WORDS: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

pub(super) const CLOSES: &str = "it closes issues in other repositories";

/// Why it is not known to close only its own: none when it is.
pub(super) fn elsewhere(seen: &Seen) -> Option<&'static str> {
    let (there, item) = (seen.there(), seen.item());
    let tied = &item["closingIssuesReferences"];
    let here = there["id"].as_str();
    let is_told = |nodes: &&Vec<Value>| tied["totalCount"] == nodes.len() && here.is_some();
    let Some(nodes) = tied["nodes"].as_array().filter(is_told) else {
        return Some("GitHub does not say which issues it closes, or there are too many");
    };
    if nodes
        .iter()
        .any(|one| one["repository"]["id"].as_str() != here)
    {
        return Some(CLOSES);
    }
    let messages = seen.ends.as_ref().and_then(|ends| ends.messages.as_ref());
    let (Some(name), Some(title), Some(messages)) = (
        there["nameWithOwner"].as_str(),
        item["title"].as_str(),
        messages,
    ) else {
        return Some("GitHub does not say what the messages of its commits are");
    };
    // `null` for one without a text.
    let body = item["body"].as_str().unwrap_or_default();
    let mut texts = [title, body]
        .into_iter()
        .chain(messages.iter().map(String::as_str));
    texts
        .any(|text| closes_another(text, name))
        .then_some(CLOSES)
}

/// Whether one of the words stands before an issue of another repository than
/// `own`, with nothing but signs between the two.
fn closes_another(text: &str, own: &str) -> bool {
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
