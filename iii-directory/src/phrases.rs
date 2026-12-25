//! The phrases of a skill: words in a person's message that ask for it
//! ("babysit this PR"), without picking it from a menu.
//!
//! A skill's file lists them (`triggers:` in the frontmatter, the key
//! OpenHands uses), and the person's own list in `skill_phrases` replaces
//! that. This worker only says what they are; a client finds them while the
//! person writes and shows them before anything is sent.

use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_yaml_ng::Value;

/// A shorter one would light up all the time.
const MIN_CHARS: usize = 3;
const MAX_CHARS: usize = 60;
const MAX_WORDS: usize = 8;
/// Phrases of one skill that count.
const MAX_PHRASES: usize = 20;

/// Who chose a skill's phrases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhrasesBy {
    /// The person, in this worker's settings.
    Person,
    /// Whoever wrote the skill's file.
    Skill,
}

/// The phrases of the skill `id` and who chose them. `in_file`: those its own
/// file lists.
pub fn of_skill(
    id: &str,
    in_file: Vec<String>,
    chosen: &BTreeMap<String, Vec<String>>,
) -> (Vec<String>, Option<PhrasesBy>) {
    let (phrases, by) = match chosen.get(id) {
        Some(own) => (usable(own.iter().cloned()), PhrasesBy::Person),
        None => (in_file, PhrasesBy::Skill),
    };
    let by = (!phrases.is_empty()).then_some(by);
    (phrases, by)
}

/// `triggers:` as a skill's file has it. Whatever is no phrase is left out: a
/// skill written for another program must not become unreadable over it.
pub fn in_file<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let listed = match Value::deserialize(deserializer)? {
        Value::Sequence(listed) => listed,
        one @ Value::String(_) => vec![one],
        _ => Vec::new(),
    };
    Ok(usable(listed.into_iter().filter_map(|value| match value {
        Value::String(phrase) => Some(phrase),
        _ => None,
    })))
}

/// The phrases of a sensible length, on one line, each once. A client asks a
/// little more of them, such as whole words.
fn usable(listed: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    listed
        .map(|phrase| phrase.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|phrase| {
            let chars = phrase.chars().count();
            // Two signs can be a whole word in Chinese or Japanese.
            let min = if phrase.is_ascii() { MIN_CHARS } else { 2 };
            // "c++" or "@me" would light up every bare "c" and "me".
            let is_words = !phrase.starts_with(|c: char| c.is_ascii_punctuation())
                && !phrase.ends_with(|c: char| c.is_ascii_punctuation())
                && phrase.chars().any(char::is_alphanumeric);
            is_words && (min..=MAX_CHARS).contains(&chars) && phrase.split(' ').count() <= MAX_WORDS
        })
        .filter(|phrase| seen.insert(phrase.to_lowercase()))
        .take(MAX_PHRASES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs_source::SkillFrontmatter;

    fn read(yaml: &str) -> Vec<String> {
        let read: SkillFrontmatter = serde_yaml_ng::from_str(yaml).unwrap();
        assert_eq!(read.title.as_deref(), Some("Babysit"), "{yaml}");
        read.triggers
    }

    #[test]
    fn a_file_lists_them_and_nonsense_never_costs_the_skill() {
        let list = "title: Babysit\ntriggers: [babysit, 'keep  an eye on', Babysit]";
        assert_eq!(read(list), ["babysit", "keep an eye on"]);
        assert_eq!(read("title: Babysit\ntriggers: babysit"), ["babysit"]);
        let mixed =
            "title: Babysit\ntriggers: [7, ~, {webhook: true}, [x], ab, '…', '見る', watch]";
        assert_eq!(read(mixed), ["見る", "watch"]);
        let signs =
            "title: Babysit\ntriggers: [c++, '@me', /goal, .net, follow-up, a b c d e f g h i]";
        assert_eq!(read(signs), ["follow-up"]);
        for none in [
            "",
            "triggers:",
            "triggers: 7",
            "triggers: {keywords: [babysit]}",
        ] {
            assert!(read(&format!("title: Babysit\n{none}")).is_empty());
        }
    }

    #[test]
    fn too_long_and_too_many_are_left_out() {
        let long = "x".repeat(61);
        let many = (0..30).map(|n| format!("phrase {n}"));
        let phrases = usable([long].into_iter().chain(many));
        assert_eq!((phrases.len(), phrases[0].as_str()), (20, "phrase 0"));
    }

    #[test]
    fn the_persons_list_replaces_the_files() {
        let file = || vec!["babysit".to_string()];
        let chosen = BTreeMap::from([
            ("mine".to_string(), vec![" watch  it ".to_string()]),
            ("off".to_string(), vec![]),
        ]);
        let of = |id: &str| of_skill(id, file(), &chosen);
        assert_eq!(of("other"), (file(), Some(PhrasesBy::Skill)));
        let watch = vec!["watch it".to_string()];
        assert_eq!(of("mine"), (watch, Some(PhrasesBy::Person)));
        assert_eq!(of("off"), (vec![], None));
    }
}
