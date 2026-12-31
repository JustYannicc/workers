//! The line a person reads before they allow a call: what it does and where,
//! whole or not at all, and what the caller wrote as far as it fits. Nothing
//! in it passes for something else.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// A held call, as an approval gate hands it over.
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct Held {
    pub arguments: Value,
    /// How long GitHub has to add what it knows, for a caller that can wait
    /// longer than a gate: 300 when omitted, 4000 at most.
    #[serde(default)]
    pub within_ms: Option<u64>,
}

/// As much as `approval-gate` shows of a line.
pub(crate) const LINE: usize = 256;
/// What is left of it for the title and the text: half of it for one of them.
pub(crate) const TEXTS: usize = 60;
/// As much as it shows of a title that GitHub gave.
const TITLE: usize = 60;
pub(crate) const STARTS: &str = "may start a workflow with the repository's secrets";
/// Said when there is room for it, so that the warning means more without it.
const UNKNOWN: &str = " (couldn't look it up in time)";
const PUBLISHES: &str = "may publish or deploy with the repository's secrets";
/// Of a branch from a commit id: GitHub also finds those of a stranger's fork.
const STRANGER: &str =
    ", maybe a stranger's commit, whose scripts CI may run with the repository's secrets";
const SIGN: &str = "be its landing bot's sign";
const MAYBE_SIGN: &str = "maybe be a landing bot's sign";
/// A commit as a person reads it. Two with the same first 7 letters can be made
/// on purpose.
pub(crate) const SHORT: usize = 16;

/// So many letters of the first text have to fit, or all of it: nobody says yes
/// to words of which they see none.
const LETTERS: usize = 12;

/// What a call says to the person.
#[derive(Debug, Default)]
pub(crate) struct Said {
    /// What it does, up to the number of what it is about.
    pub does: String,
    /// The rest of it, after the title that belongs to the number.
    pub how: String,
    /// What it says to people, all of it: whom that names is on the line.
    pub texts: Vec<(&'static str, String)>,
    /// What else there is to it: what it is, and the caller's name for it.
    pub more: Vec<(&'static str, String)>,
    /// A workflow may start with it, unless none listens.
    pub starts: bool,
    /// It runs what ran before, whatever that did.
    pub publishes: bool,
    /// It can be the last thing that an auto-merge waits for.
    pub merges: bool,
    /// It names a commit that may be nobody's here.
    pub stranger: bool,
    /// A bot that lands there may take it for its sign.
    pub bot: bool,
}

/// What GitHub said of it in time, or a moment ago. Without that the line
/// claims the worst.
#[derive(Debug, Clone, Default)]
pub(crate) struct Heard {
    /// Of the pull request, the issue or the run.
    pub title: Option<String>,
    /// What started the run.
    pub event: Option<String>,
    /// Whether a workflow listens to it.
    pub listens: Option<bool>,
    /// Why the open one of the two left it to a person: for a merge alone.
    pub why: Option<String>,
    /// That could not be looked up in time.
    pub is_why_unknown: bool,
    /// Whether the branch has a merge queue: for a merge alone too.
    pub queue: Option<bool>,
    /// The branch it goes into: for a merge alone, like the next five.
    pub base: Option<String>,
    /// Whether it changes what GitHub runs by itself.
    pub github: Option<bool>,
    /// No check ran on it, and none had to.
    pub unchecked: bool,
    /// Whether it closes issues of other repositories.
    pub elsewhere: Option<bool>,
    /// Workflows that check it and were skipped as a whole.
    pub skipped: Vec<String>,
    /// Files that it changes and that its checks run: a hint, as far as it is seen.
    pub used: Vec<String>,
    /// The other pull requests that are merged with it.
    pub along: Option<Vec<u64>>,
    /// The labels that are on the pull request: none are on an issue here.
    pub labels: Option<Vec<String>>,
    /// What a merge deploys: none while nobody looked.
    pub deploys: Option<Deploys>,
    /// Whether a bot lands there and would take this for its sign.
    pub bot: Option<bool>,
}

/// What a merge deploys, each by its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Deploys {
    /// The merge itself sets them off.
    pub sure: Vec<String>,
    /// They follow when something else went well.
    pub maybe: Vec<String>,
    /// There may be more: something could not be read.
    pub is_unknown: bool,
}

impl Deploys {
    /// What the shortest of its words take: it is always said.
    pub(crate) const LEAST: usize = ", may deploy".len();

    /// Whether nothing is known but that there may be something.
    pub(crate) fn is_unnamed(&self) -> bool {
        self.is_unknown && self.sure.is_empty() && self.maybe.is_empty()
    }

    /// In at most so many letters, as many names as fit in and how many more there
    /// are. Nothing when it is known that there is nothing.
    pub(crate) fn words(&self, most: usize) -> String {
        let names = self.sure.len() + self.maybe.len();
        // One name says more than how many there are at least.
        let ways = (1..=names).rev().map(|shown| (shown, false));
        let ways = ways.chain((names > 0).then_some((1, true)));
        let mut all = ways.map(|(shown, is_short)| self.with(shown, is_short));
        let fits = all.find(|words| words.chars().count() <= most);
        fits.unwrap_or_else(|| match (self.sure.is_empty(), names, self.is_unknown) {
            (_, 0, false) => String::new(),
            (false, _, _) => ", deploys".into(),
            _ => ", may deploy".into(),
        })
    }

    fn with(&self, shown: usize, is_short: bool) -> String {
        let list = |what: &str, names: &[String]| match names {
            [] => String::new(),
            names => {
                let names: Vec<String> = names.iter().map(|name| quoted(name, 40)).collect();
                format!(", {what} {}", names.join(", "))
            }
        };
        let sure = &self.sure[..shown.min(self.sure.len())];
        let maybe = &self.maybe[..shown - sure.len()];
        let rest = match self.sure.len() + self.maybe.len() - shown {
            0 if self.is_unknown => ", maybe more".into(),
            0 => String::new(),
            _ if self.is_unknown && is_short => " and more".into(),
            more if self.is_unknown => format!(" and at least {more} more"),
            more => format!(" and {more} more"),
        };
        list("deploys", sure) + &list("may deploy", maybe) + &rest
    }
}

impl Said {
    /// Everybody it tells by their name.
    fn named(&self) -> Vec<String> {
        let texts = self.texts.iter().map(|(_, text)| Some(text.as_str()));
        named(&texts.collect::<Vec<_>>())
    }

    /// What may happen by itself then, in words that are always the same.
    fn sets_off(&self, heard: &Heard) -> String {
        if self.stranger {
            return STRANGER.into();
        }
        let may = match (self.publishes, self.starts && heard.listens != Some(false)) {
            (true, _) => Some(PUBLISHES),
            (_, true) => Some(STARTS),
            _ => None,
        };
        let sign = match heard.bot {
            _ if !self.bot => None,
            Some(false) => None,
            Some(true) => Some(SIGN),
            None => Some(MAYBE_SIGN),
        };
        match (may, self.merges, sign) {
            (None, false, None) => String::new(),
            (None, true, None) => ", and may merge with auto-merge on".into(),
            (Some(may), false, None) => format!(", which {may}"),
            // A run is nothing that is merged itself.
            (Some(may), true, None) if self.publishes => {
                format!(", which {may}, or merge with auto-merge on")
            }
            (Some(may), true, None) => format!(", which {may}, or auto-merge it"),
            (None, false, Some(sign)) => format!(", which may {sign}"),
            (None, true, Some(sign)) => format!(", which may auto-merge it, or {sign}"),
            (Some(may), false, Some(sign)) => format!(", which {may}, or {sign}"),
            (Some(may), true, Some(sign)) => format!(", which {may}, auto-merge it, or {sign}"),
        }
    }

    /// None when what it does has no room: that is so whatever GitHub says.
    pub(crate) fn line(&self, heard: &Heard) -> Option<String> {
        let long = |text: &str| text.chars().count();
        let trimmed = |(what, text): &(&'static str, String)| (*what, text.trim().to_string());
        let parts = self.texts.iter().map(trimmed);
        let parts = parts.filter(|(_, text)| !text.is_empty());
        let parts: Vec<_> = parts.chain(self.more.iter().cloned()).collect();
        let mut line = format!("GitHub: {}", self.does);
        let how = format!("{}{}", self.how, self.sets_off(heard));
        let room = match parts.len() {
            0 => 0,
            1 => 2 + TEXTS / 2,
            _ => 2 + TEXTS,
        };
        // The texts give way to what it does, but for the start of the first one.
        // Other paths don't: one that is only counted is not known.
        let gives_way = self.more.is_empty();
        let first = parts.first().map_or(0, |(what, text)| {
            let start: String = text.chars().take(LETTERS).collect();
            2 + what.len() + long(&quoted(&start, usize::MAX)) + 1
        });
        let rest = match parts.len() {
            0 | 1 => String::new(),
            many => format!(", and {} more", many - 1),
        };
        let spare = LINE.checked_sub(long(&line) + long(&how))?;
        let names = self.named();
        let least = first + long(&rest) + long(&naming(&names, 0));
        let left = match spare.checked_sub(room) {
            Some(left) if !gives_way || spare >= least => left,
            None if gives_way && spare >= least => 0,
            _ => return None,
        };
        let naming = naming(&names, left);
        // Their number alone may take some of the room of the texts.
        let mut left = left.saturating_sub(long(&naming));
        let is_unknown =
            self.starts && !self.publishes && !self.stranger && heard.listens.is_none();
        let has_room = is_unknown && long(UNKNOWN) <= left;
        let unknown = if has_room { UNKNOWN } else { "" };
        left -= long(unknown);
        let event = heard
            .event
            .as_ref()
            .map(|by| format!(" started by {}", whole(by)));
        let event = event
            .filter(|event| long(event) <= left)
            .unwrap_or_default();
        left -= long(&event);
        if let Some(title) = heard.title.as_ref().filter(|_| left > 12) {
            line.push(' ');
            line.push_str(&quoted(title, (left - 1).min(TITLE)));
        }
        line.push_str(&event);
        line.push_str(&how);
        line.push_str(unknown);
        line.push_str(&naming);
        for (n, (what, text)) in parts.iter().enumerate() {
            let left = LINE - long(&line);
            let after = parts.len() - n - 1;
            if gives_way && n == 0 && after > 0 && left < first + TEXTS / 2 {
                let most = left - 2 - what.len() - long(&rest);
                line.push_str(&format!(": {what}{}{rest}", quoted(text, most)));
                break;
            }
            line.push_str(if n == 0 { ": " } else { ", " });
            let left = LINE - long(&line);
            if n > 0 && after > 0 && left < TEXTS {
                line.push_str(&format!("and {} more", after + 1));
                break;
            }
            // The next one gets a part of it too, however long this one is.
            let most = match after {
                0 => left,
                _ => (left - TEXTS / 2).min(100),
            };
            line.push_str(what);
            line.push_str(&quoted(text, most - what.len()));
        }
        Some(line)
    }
}

/// The first letters of a commit's id, as a person reads it.
pub(crate) fn short(sha: &str) -> String {
    whole(&sha.chars().take(SHORT).collect::<String>())
}

/// In quotes and whole. A letter of another alphabet can look like one of ours:
/// it is spelled out.
pub(crate) fn whole(text: &str) -> String {
    let plain = |c: char| match c {
        '"' | '\\' => c.escape_default().to_string(),
        c if c.is_ascii() && !c.is_ascii_control() => c.to_string(),
        c => c.escape_unicode().to_string(),
    };
    format!("\"{}\"", text.chars().map(plain).collect::<String>())
}

/// Whom it tells, in at most so many characters: each name that still fits, and
/// how many more there are. Where none fits their number stands, in the room
/// that is kept for the texts: names alone refuse nothing.
pub(crate) fn naming(names: &[String], most: usize) -> String {
    let said = |shown: &[&str]| match (shown.len(), names.len() - shown.len()) {
        (0, 0) => String::new(),
        (0, more) => format!(", naming {more}"),
        (_, 0) => format!(", naming {}", shown.join(", ")),
        (_, more) => format!(", naming {} and {more} more", shown.join(", ")),
    };
    // All of them first: without the count of the rest they may just fit.
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    if said(&all).len() <= most {
        return said(&all);
    }
    let mut shown: Vec<&str> = Vec::new();
    for name in names.iter().filter(|name| name.len() < most) {
        shown.push(name);
        if said(&shown).len() > most {
            shown.pop();
        }
    }
    said(&shown)
}

/// In quotes, in at most so many characters: a longer one ends in `…`.
pub(crate) fn quoted(text: &str, most: usize) -> String {
    let mut out = String::from("\"");
    let mut count = 1;
    for c in text.chars() {
        let shown = format!("{:?}", c.to_string());
        let shown = &shown[1..shown.len() - 1];
        count += shown.chars().count();
        if count + 2 > most {
            out.push_str("\"…");
            return out;
        }
        out.push_str(shown);
    }
    out.push('"');
    out
}

/// Everybody a text may tell: `@login` and `@org/team`, each once.
pub(crate) fn named(texts: &[Option<&str>]) -> Vec<String> {
    let is_name = |c: &char| c.is_ascii_alphanumeric() || "-_/".contains(*c);
    let mut found: Vec<String> = Vec::new();
    let mut known = HashSet::new();
    for text in texts.iter().flatten() {
        for (at, _) in text.match_indices(['@', '&']) {
            // An address has a name before it. In HTML that can be the end of a
            // reference without its `;`, as in `&#32@mira`.
            let before = text[..at].trim_end_matches(|c: char| c.is_ascii_alphanumeric());
            if before.len() < at && !before.ends_with('&') && !before.ends_with("&#") {
                continue;
            }
            let Some(('@', long)) = rendered(&text[at..]) else {
                continue;
            };
            let mut rest = &text[at + long..];
            let mut read = String::new();
            // Where a letter is written in another way, the name may also end
            // before it: HTML and Markdown don't take the same ones.
            let mut names = Vec::new();
            loop {
                let (shown, long) = match rendered(rest) {
                    // The only one that is two letters.
                    _ if rest.starts_with("&fjlig;") => ("fj".to_string(), "&fjlig;".len()),
                    Some((c, long)) if is_name(&c) => (c.to_string(), long),
                    _ => break,
                };
                // One that has no room on the line is only counted.
                if long > 1 && read.len() <= LINE {
                    names.push(read.clone());
                }
                read.push_str(&shown);
                rest = &rest[long..];
            }
            names.push(read);
            for name in names {
                let name = format!("@{}", name.trim_end_matches('/'));
                if name.len() > 1 && known.insert(name.to_ascii_lowercase()) {
                    found.push(name);
                }
            }
        }
    }
    found
}

/// The first letter a text shows once Markdown is rendered, and how much of
/// the text it takes: `\/`, `&#64;`, `&#x40;` and `&commat;` are one letter.
fn rendered(text: &str) -> Option<(char, usize)> {
    let first = text.chars().next()?;
    let rest = &text[first.len_utf8()..];
    let other = match first {
        '\\' => rest
            .chars()
            .next()
            .filter(char::is_ascii_punctuation)
            .map(|c| (c, 2)),
        '&' => {
            let is_in = |c: char| c.is_ascii_alphanumeric() || c == '#';
            let name = &rest[..rest.find(|c: char| !is_in(c)).unwrap_or(rest.len())];
            entity(name)
                .filter(|_| rest[name.len()..].starts_with(';'))
                .map(|c| (c, name.len() + 2))
                .or_else(|| unended(rest))
        }
        _ => None,
    };
    Some(other.unwrap_or((first, first.len_utf8())))
}

/// Those a name can be written with: every number, however long, and the signs
/// in it. GitHub's Markdown takes up to eight digits, HTML any number.
fn entity(name: &str) -> Option<char> {
    let number = match name {
        "commat" => return Some('@'),
        "sol" => return Some('/'),
        "lowbar" | "UnderBar" => return Some('_'),
        _ => name.strip_prefix('#')?,
    };
    let number = match number.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => number.parse(),
    };
    char::from_u32(number.ok()?)
}

/// A number without its `;`, which HTML takes and Markdown does not. GitHub
/// takes HTML in a text, and `<p>&#64mira</p>` tells mira.
fn unended(rest: &str) -> Option<(char, usize)> {
    let number = rest.strip_prefix('#')?;
    let (start, radix) = match number.strip_prefix(['x', 'X']) {
        Some(_) => (1, 16),
        None => (0, 10),
    };
    let digits = number[start..].chars().take_while(|c| c.is_digit(radix));
    let long = start + digits.count();
    // The `&` and the `#` before it.
    Some((entity(&rest[..1 + long])?, 2 + long))
}

/// Whether a text may name somebody, for a call that nobody is asked about: any
/// `@`, however it is written. An address asks too.
pub(crate) fn may_name(text: &str) -> bool {
    text.contains('@') || has_reference(text)
}

/// The same for a commit's message, where addresses are usual: an `@` right
/// after a letter or a digit is one. Of ours: GitHub tells `é@mira`.
pub(crate) fn may_name_in_commit(message: &str) -> bool {
    let is_address = |at: usize| message[..at].ends_with(|c: char| c.is_ascii_alphanumeric());
    let mut signs = message.match_indices('@');
    signs.any(|(at, _)| !is_address(at)) || has_reference(message)
}

/// A letter that is written as a number, or an `@` as its name.
fn has_reference(text: &str) -> bool {
    text.contains("&#") || text.to_ascii_lowercase().contains("&commat")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_may_name_somebody_does() {
        for text in [
            "@mira",
            "_cc_@mira",
            "a@mira",
            "&commat;mira",
            "&COMMAT mira",
            "&#64;mira",
            "&#64mira",
            "&#x40;mira",
            "&#X0040mira",
            "&#109;",
        ] {
            assert!(may_name(text), "{text}");
        }
        for text in ["", "mira", "R&D #64", "a & b; #4", "acme/engine#4"] {
            assert!(!may_name(text), "{text}");
        }
        for (message, may) in [
            ("Fix it\n\nCo-Authored-By: Mira <mira@example.com>", false),
            ("a1@mira", false),
            ("Fix it, @mira", true),
            ("_cc_@mira", true),
            ("\u{e9}@mira", true),
            ("mira@example.com, @leo", true),
            ("a&#64;mira", true),
            ("a&commat;mira", true),
        ] {
            assert_eq!(may_name_in_commit(message), may, "{message}");
        }
    }

    /// Each as GitHub's own Markdown showed it on 24 December 2026.
    #[test]
    fn a_name_in_disguise_is_found() {
        for (text, names) in [
            // Without its `;`, in HTML.
            ("<p>&#64mira</p>", "@mira"),
            ("<p>&#x40;mira</p> &#X40-leo", "@mira, @-leo"),
            ("<p>&#32@mira</p>", "@mira"),
            ("<p>Look&nbsp@mira</p>", "@mira"),
            // As many digits as Markdown takes, and more, which end the name.
            ("&#00000064;mira", "@mira"),
            ("@mira&#000000097;", "@mira, @miraa"),
            ("@mir&#97;&#0000000097;", "@mir, @mira, @miraa"),
            ("@mira&#97", "@mira, @miraa"),
            // Two letters.
            ("@mira&fjlig;x", "@mira, @mirafjx"),
            ("&fjlig;@mira", "@mira"),
        ] {
            assert_eq!(named(&[Some(text)]).join(", "), names, "{text}");
        }
        // GitHub tells nobody here.
        for nobody in [
            "@<!-- -->mira",
            "&#",
            "&#x",
            "&#64",
            "&#6mira",
            "a1@mira",
            "&fjlig;",
        ] {
            assert_eq!(named(&[None, Some(nobody)]), [""; 0], "{nobody}");
        }
    }

    fn said(does: &str, how: &str, texts: &[&str]) -> Said {
        Said {
            does: does.into(),
            how: how.into(),
            texts: texts.iter().map(|t| ("", t.to_string())).collect(),
            ..Said::default()
        }
    }

    fn titled(title: &str) -> Heard {
        Heard {
            title: Some(title.into()),
            ..Heard::default()
        }
    }

    #[test]
    fn what_is_deployed_is_said_by_name_as_far_as_it_fits() {
        let all = |sure: &[&str], maybe: &[&str], is_unknown: bool| Deploys {
            sure: sure.iter().map(|name| name.to_string()).collect(),
            maybe: maybe.iter().map(|name| name.to_string()).collect(),
            is_unknown,
        };
        for (deploys, wants) in [
            (all(&[], &[], false), ""),
            (all(&[], &[], true), ", may deploy"),
            (all(&["Shop"], &[], false), ", deploys \"Shop\""),
            (all(&[], &["Release"], false), ", may deploy \"Release\""),
            (
                all(&["Shop", "Docs"], &["Release"], true),
                ", deploys \"Shop\", \"Docs\", may deploy \"Release\", maybe more",
            ),
            (all(&["a\"b\n"], &[], false), r#", deploys "a\"b\n""#),
        ] {
            assert_eq!(deploys.words(200), wants);
        }
        let many = all(&["Shop", "Docs"], &["Release"], false);
        assert_eq!(many.words(40), ", deploys \"Shop\", \"Docs\" and 1 more");
        assert_eq!(many.words(30), ", deploys \"Shop\" and 2 more");
        // Of these nobody knows how many there are.
        let some = all(&["Shop", "Docs"], &["Release"], true);
        let least = ", deploys \"Shop\" and at least 2 more";
        assert_eq!(some.words(40), least);
        let short = ", deploys \"Shop\" and more";
        for most in short.len()..least.len() {
            assert_eq!(some.words(most), short);
        }
        assert_eq!(some.words(short.len() - 1), ", deploys");
        for (deploys, short) in [
            (many, ", deploys"),
            (some, ", deploys"),
            (all(&[], &["Release"], true), ", may deploy"),
            (all(&[], &[], true), ", may deploy"),
        ] {
            for most in Deploys::LEAST..100 {
                let words = deploys.words(most);
                assert!(words.chars().count() <= most, "{words}");
                assert!(words.starts_with(short), "{words}");
            }
        }
    }

    #[test]
    fn what_it_does_is_whole_and_the_rest_as_it_fits() {
        let line = said("close issue #7", " in \"acme/shop\"", &["Done"]);
        assert_eq!(
            line.line(&titled("It \"broke\"")).unwrap(),
            r#"GitHub: close issue #7 "It \"broke\"" in "acme/shop": "Done""#
        );
        assert_eq!(
            line.line(&Heard::default()).unwrap(),
            r#"GitHub: close issue #7 in "acme/shop": "Done""#
        );
        let long = "t".repeat(400);
        for how in 0..260 {
            for texts in 0..5 {
                let given = said("do it", &"h".repeat(how), &vec![long.as_str(); texts]);
                let mut heard = titled(&long);
                heard.event = Some("push".into());
                let (bare, titled) = (given.line(&Heard::default()), given.line(&heard));
                // Twelve letters of the first one, and how many more there are.
                let least = [0, 17, 29, 29, 29][texts];
                let room = LINE - "GitHub: do it".len() - least;
                assert_eq!(bare.is_some(), how <= room, "{how} {texts}");
                assert_eq!(bare.is_some(), titled.is_some(), "{how} {texts}");
                for line in bare.iter().chain(&titled) {
                    assert!(line.chars().count() <= LINE, "{line}");
                    assert!(line.contains(&"h".repeat(how)), "{line}");
                    let shown = format!("\"{}", "t".repeat(LETTERS));
                    assert!(texts == 0 || line.contains(&shown), "{line}");
                }
            }
        }
    }

    /// Words that nobody can read past, and the worst while GitHub is silent.
    #[test]
    fn what_it_may_set_off_is_said() {
        let told = |listens| Heard {
            listens,
            ..Heard::default()
        };
        let may = |starts, publishes, merges, heard: &Heard| {
            let said = Said {
                starts,
                publishes,
                merges,
                ..said("x", "", &[])
            };
            said.line(heard).unwrap()["GitHub: x".len()..].to_string()
        };
        let starts = "which may start a workflow with the repository's secrets";
        let publishes = "which may publish or deploy with the repository's secrets";
        for (given, loud, silent) in [
            ((false, false, false), String::new(), String::new()),
            ((true, false, false), format!(", {starts}"), String::new()),
            (
                (true, false, true),
                format!(", {starts}, or auto-merge it"),
                ", and may merge with auto-merge on".into(),
            ),
            // Whatever listens: it did already.
            (
                (true, true, false),
                format!(", {publishes}"),
                format!(", {publishes}"),
            ),
        ] {
            let (a, b, c) = given;
            assert_eq!(may(a, b, c, &told(Some(true))), loud);
            assert_eq!(may(a, b, c, &told(Some(false))), silent);
            // Only what GitHub could have said is missing.
            let unknown = if a && !b { UNKNOWN } else { "" };
            assert_eq!(may(a, b, c, &told(None)), format!("{loud}{unknown}"));
        }
        // It takes no room from anything else.
        for how in 0..200 {
            let mut given = said("x", &"h".repeat(how), &["Look, @mira"]);
            given.starts = true;
            let known = given.line(&told(Some(true)));
            let unknown = given.line(&told(None));
            assert_eq!(known.is_some(), unknown.is_some(), "{how}");
            if let Some(line) = unknown {
                assert!(line.chars().count() <= LINE, "{line}");
                assert!(line.contains(STARTS) && line.contains("naming "), "{line}");
            }
        }
    }

    /// What is not known takes the most room, so that nothing GitHub says later
    /// makes a line too long.
    #[test]
    fn a_sign_for_a_bot_is_said_unless_none_lands_there() {
        for (starts, merges) in [(false, false), (true, false), (false, true), (true, true)] {
            let given = Said {
                starts,
                merges,
                bot: true,
                ..said("x", "", &[])
            };
            let line = |bot| {
                let heard = Heard {
                    listens: Some(true),
                    bot,
                    ..Heard::default()
                };
                given.line(&heard).unwrap()
            };
            assert!(line(Some(true)).ends_with(SIGN), "{}", line(Some(true)));
            assert!(line(None).ends_with(MAYBE_SIGN), "{}", line(None));
            assert!(line(None).len() > line(Some(true)).len());
            assert!(!line(Some(false)).contains("bot"));
        }
        let none = said("x", "", &[]).line(&Heard::default()).unwrap();
        assert!(!none.contains("bot"));
    }

    #[test]
    fn the_texts_give_way_to_what_a_call_does() {
        let mut shapes = std::collections::BTreeSet::new();
        for texts in [
            vec!["one"],
            vec!["One text that is long", "two"],
            vec!["@mira", "2", "3"],
        ] {
            for how in 0..=LINE {
                let given = said("do it", &"h".repeat(how), &texts);
                let line = given.line(&titled("A title"));
                let Some(line) = line else {
                    // Not one letter more has room.
                    assert!(how > LINE - 46, "{how} {texts:?}");
                    continue;
                };
                assert!(line.chars().count() <= LINE, "{line}");
                assert!(line.contains(&"h".repeat(how)), "{line}");
                assert_eq!(line.contains("naming"), texts[0] == "@mira", "{line}");
                let first: String = texts[0].chars().take(LETTERS).collect();
                assert!(line.contains(&format!("\"{first}")), "{line}");
                shapes.insert(line.ends_with(" more"));
            }
        }
        assert_eq!(shapes.len(), 2, "{shapes:?}");
        // Blanks before it are no letters, and one that is written long counts so.
        for (text, shown) in [
            (format!("{}Delete it", " \n".repeat(200)), "\"Delete it\""),
            ("\u{7}".repeat(300), "\"\\u{7}\\u{7}"),
        ] {
            for how in 0..=LINE {
                let given = said("do it", &"h".repeat(how), &[&text]);
                let line = given.line(&Heard::default());
                assert!(line.is_none_or(|line| line.contains(shown)), "{how}");
            }
        }
    }

    /// What else a call changes keeps its room, or the call is refused.
    #[test]
    fn a_path_does_not_hide_behind_the_number_of_texts() {
        let mut fits = 0;
        for how in 0..=LINE {
            let given = Said {
                more: vec![
                    ("writing ", "a.ts".into()),
                    ("deleting ", "src/checkout".into()),
                ],
                ..said("do it", &"h".repeat(how), &["Fix it"])
            };
            let Some(line) = given.line(&titled("A title")) else {
                assert!(how > LINE - 13 - 62, "{how}");
                continue;
            };
            fits += 1;
            assert!(line.chars().count() <= LINE, "{line}");
            assert!(line.contains(r#": "Fix it", "#), "{line}");
        }
        assert_eq!(fits, LINE - 13 - 62 + 1);
    }

    #[test]
    fn names_are_counted_and_leave_the_room_to_what_it_does() {
        let crowd = |count: usize| {
            let names: Vec<String> = (0..count).map(|n| format!("@person-{n}")).collect();
            names.join(" ")
        };
        for count in [1, 2, 11, 40, 3000] {
            for how in [0, 60, 100, 195] {
                let given = said("do it", &"h".repeat(how), &[&crowd(count)]);
                let line = given.line(&titled("A title")).unwrap();
                assert!(line.chars().count() <= LINE, "{line}");
                let shown = line.split(": \"").next().unwrap().matches('@').count();
                let more = match (shown, count - shown) {
                    (_, 0) => ": \"@person-0".into(),
                    (0, more) => format!(", naming {more}: "),
                    (_, more) => format!(" and {more} more: "),
                };
                assert!(line.contains(&more), "{shown} of {count}: {line}");
            }
        }
        // None fits: their number takes some of the room of the texts, also when
        // these are two with a name of their own.
        for texts in [vec!["@mira"], vec!["@mira", "Look"]] {
            for more in 0..=3 {
                let room = LINE - "GitHub: do it".len() - [32, 62][texts.len() - 1];
                let mut given = said("do it", &"h".repeat(room - more), &texts);
                given.texts[0].0 = "new title ";
                let line = given.line(&titled("A title")).unwrap();
                assert!(line.contains("h, naming 1: new title \""), "{line}");
                assert!(line.chars().count() <= LINE, "{line}");
            }
        }
        let line = said("do it", "", &["@Mira @mira @MIRA @ana"]);
        let line = line.line(&Heard::default()).unwrap();
        assert!(line.contains(", naming @Mira, @ana: "), "{line}");
        // Many letters that are written as numbers are read once.
        let long = format!("@{}", "&#97;".repeat(20_000));
        assert!(named(&[Some(&long)]).len() <= LINE + 2);
    }
}
