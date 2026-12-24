//! The name a function gets as a tool of its own.
//!
//! Claude Code sends no tool whose full name (`mcp__<server>__<tool>`) is over
//! 128 characters. Codex turns everything but letters, digits and `_` into
//! `_`, so `a-b` and `a_b` would become one name there. Other clients stop at
//! 64 characters in all.

use super::keys::sha256;

/// `mcp__iii-chat__` and this many characters make 64.
const MAX: usize = 49;
/// Before the hash. A name without a hash never holds three in a row.
const MARK: &str = "___";
const HASH: usize = 12;

/// `mail::send_draft` is `mail__send_draft`. An id that this could not be read
/// back from, or one with a namespace, ends in a hash of both.
pub(super) fn tool_name(namespace: Option<&str>, function_id: &str) -> String {
    if namespace.is_none() && function_id.len() <= MAX && reversible(function_id) {
        return function_id.replace("::", "__");
    }
    let mut head = String::new();
    for c in function_id.chars() {
        match c {
            c if c.is_ascii_alphanumeric() => head.push(c),
            _ if head.ends_with('_') => {}
            _ => head.push('_'),
        }
    }
    head.truncate(MAX - MARK.len() - HASH);
    let head = head.trim_matches('_');
    let hash = sha256(format!("{}\0{function_id}", namespace.unwrap_or_default()).as_bytes());
    format!("{head}{MARK}{}", &hash[..HASH])
}

/// At least two parts, each of letters and digits with single `_` between them.
fn reversible(function_id: &str) -> bool {
    function_id.contains("::")
        && function_id.split("::").all(|part| {
            part.split('_')
                .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_plain_id_keeps_its_words() {
        assert_eq!(tool_name(None, "mail::send_draft"), "mail__send_draft");
        assert_eq!(tool_name(None, "a::b::c"), "a__b__c");
    }

    #[test]
    fn ids_that_look_alike_never_share_a_name() {
        let long = "x".repeat(80);
        let ids = [
            "a::b_c".to_string(),
            "a::b-c".into(),
            "a::b.c".into(),
            "a::b__c".into(),
            "a::b::c".into(),
            "a::_b".into(),
            "a::b_".into(),
            "a_b".into(),
            "a-b".into(),
            "a::é".into(),
            "a::è".into(),
            "::".into(),
            String::new(),
            format!("a::{long}1"),
            format!("a::{long}2"),
        ];
        let mut names = HashSet::new();
        for id in &ids {
            for namespace in [None, Some("default"), Some("orders")] {
                let name = tool_name(namespace, id);
                assert!(names.insert(name.clone()), "{id:?} is {name} too");
                assert!(name.len() <= MAX, "{name}");
                assert!(
                    name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_hashed_name_cannot_be_the_plain_name_of_another_id() {
        let hashed = tool_name(None, "a::b-c");
        assert!(hashed.contains(MARK), "{hashed}");
        assert!(!reversible(&hashed.replace("__", "::")));
    }
}
