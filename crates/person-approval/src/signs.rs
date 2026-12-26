//! The signs of a line that nobody sees, or that turn the text around them or end
//! its line: with one of those a line reads as something else than it says. The rule
//! is that of `person-approval`'s `line-words.ts`, and `unseen.json` holds this to it.

use crate::Wrong;
use crate::asks::{LINE, NO_ROOM, TOO_LONG, UNREADABLE};

/// A line that a person can read as it is. Only [`check_line`] makes one, and
/// [`take_yes`](crate::take_yes) wants it: no yes is taken for a call without.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line(String);

impl Line {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Line> for String {
    fn from(line: Line) -> Self {
        line.0
    }
}

const UNSEEN: &str =
    "The line your person reads would have signs that nobody sees, or that turn the text around.";

/// Unicode's controls, formats, separators of lines and what it calls ignorable: the
/// first and the last of each run.
#[rustfmt::skip]
const RUNS: [(u32, u32); 27] = [
    (0x0, 0x1f), (0x7f, 0x9f), (0xad, 0xad), (0x34f, 0x34f), (0x600, 0x605), (0x61c, 0x61c),
    (0x6dd, 0x6dd), (0x70f, 0x70f), (0x890, 0x891), (0x8e2, 0x8e2), (0x115f, 0x1160),
    (0x17b4, 0x17b5), (0x180b, 0x180f), (0x200b, 0x200f), (0x2028, 0x202e), (0x2060, 0x206f),
    (0x3164, 0x3164), (0xfe00, 0xfe0f), (0xfeff, 0xfeff), (0xffa0, 0xffa0), (0xfff0, 0xfffb),
    (0x110bd, 0x110bd), (0x110cd, 0x110cd), (0x13430, 0x1343f), (0x1bca0, 0x1bca3),
    (0x1d173, 0x1d17a), (0xe0000, 0xe0fff),
];

/// What emoji are made around: `Extended_Pictographic`.
#[rustfmt::skip]
const PICTOGRAPHS: [(u32, u32); 156] = [
    (0xa9, 0xa9), (0xae, 0xae), (0x203c, 0x203c), (0x2049, 0x2049), (0x2122, 0x2122),
    (0x2139, 0x2139), (0x2194, 0x2199), (0x21a9, 0x21aa), (0x231a, 0x231b), (0x2328, 0x2328),
    (0x23cf, 0x23cf), (0x23e9, 0x23f3), (0x23f8, 0x23fa), (0x24c2, 0x24c2), (0x25aa, 0x25ab),
    (0x25b6, 0x25b6), (0x25c0, 0x25c0), (0x25fb, 0x25fe), (0x2600, 0x2604), (0x260e, 0x260e),
    (0x2611, 0x2611), (0x2614, 0x2615), (0x2618, 0x2618), (0x261d, 0x261d), (0x2620, 0x2620),
    (0x2622, 0x2623), (0x2626, 0x2626), (0x262a, 0x262a), (0x262e, 0x262f), (0x2638, 0x263a),
    (0x2640, 0x2640), (0x2642, 0x2642), (0x2648, 0x2653), (0x265f, 0x2660), (0x2663, 0x2663),
    (0x2665, 0x2666), (0x2668, 0x2668), (0x267b, 0x267b), (0x267e, 0x267f), (0x2692, 0x2697),
    (0x2699, 0x2699), (0x269b, 0x269c), (0x26a0, 0x26a1), (0x26a7, 0x26a7), (0x26aa, 0x26ab),
    (0x26b0, 0x26b1), (0x26bd, 0x26be), (0x26c4, 0x26c5), (0x26c8, 0x26c8), (0x26ce, 0x26cf),
    (0x26d1, 0x26d1), (0x26d3, 0x26d4), (0x26e9, 0x26ea), (0x26f0, 0x26f5), (0x26f7, 0x26fa),
    (0x26fd, 0x26fd), (0x2702, 0x2702), (0x2705, 0x2705), (0x2708, 0x270d), (0x270f, 0x270f),
    (0x2712, 0x2712), (0x2714, 0x2714), (0x2716, 0x2716), (0x271d, 0x271d), (0x2721, 0x2721),
    (0x2728, 0x2728), (0x2733, 0x2734), (0x2744, 0x2744), (0x2747, 0x2747), (0x274c, 0x274c),
    (0x274e, 0x274e), (0x2753, 0x2755), (0x2757, 0x2757), (0x2763, 0x2764), (0x2795, 0x2797),
    (0x27a1, 0x27a1), (0x27b0, 0x27b0), (0x27bf, 0x27bf), (0x2934, 0x2935), (0x2b05, 0x2b07),
    (0x2b1b, 0x2b1c), (0x2b50, 0x2b50), (0x2b55, 0x2b55), (0x3030, 0x3030), (0x303d, 0x303d),
    (0x3297, 0x3297), (0x3299, 0x3299), (0x1f004, 0x1f004), (0x1f02c, 0x1f02f),
    (0x1f094, 0x1f09f), (0x1f0af, 0x1f0b0), (0x1f0c0, 0x1f0c0), (0x1f0cf, 0x1f0d0),
    (0x1f0f6, 0x1f0ff), (0x1f170, 0x1f171), (0x1f17e, 0x1f17f), (0x1f18e, 0x1f18e),
    (0x1f191, 0x1f19a), (0x1f1ae, 0x1f1e5), (0x1f201, 0x1f20f), (0x1f21a, 0x1f21a),
    (0x1f22f, 0x1f22f), (0x1f232, 0x1f23a), (0x1f23c, 0x1f23f), (0x1f249, 0x1f25f),
    (0x1f266, 0x1f321), (0x1f324, 0x1f393), (0x1f396, 0x1f397), (0x1f399, 0x1f39b),
    (0x1f39e, 0x1f3f0), (0x1f3f3, 0x1f3f5), (0x1f3f7, 0x1f3fa), (0x1f400, 0x1f4fd),
    (0x1f4ff, 0x1f53d), (0x1f549, 0x1f54e), (0x1f550, 0x1f567), (0x1f56f, 0x1f570),
    (0x1f573, 0x1f57a), (0x1f587, 0x1f587), (0x1f58a, 0x1f58d), (0x1f590, 0x1f590),
    (0x1f595, 0x1f596), (0x1f5a4, 0x1f5a5), (0x1f5a8, 0x1f5a8), (0x1f5b1, 0x1f5b2),
    (0x1f5bc, 0x1f5bc), (0x1f5c2, 0x1f5c4), (0x1f5d1, 0x1f5d3), (0x1f5dc, 0x1f5de),
    (0x1f5e1, 0x1f5e1), (0x1f5e3, 0x1f5e3), (0x1f5e8, 0x1f5e8), (0x1f5ef, 0x1f5ef),
    (0x1f5f3, 0x1f5f3), (0x1f5fa, 0x1f64f), (0x1f680, 0x1f6c5), (0x1f6cb, 0x1f6d2),
    (0x1f6d5, 0x1f6e5), (0x1f6e9, 0x1f6e9), (0x1f6eb, 0x1f6f0), (0x1f6f3, 0x1f6ff),
    (0x1f7da, 0x1f7ff), (0x1f80c, 0x1f80f), (0x1f848, 0x1f84f), (0x1f85a, 0x1f85f),
    (0x1f888, 0x1f88f), (0x1f8ae, 0x1f8af), (0x1f8bc, 0x1f8bf), (0x1f8c2, 0x1f8cf),
    (0x1f8d9, 0x1f8ff), (0x1f90c, 0x1f93a), (0x1f93c, 0x1f945), (0x1f947, 0x1f9ff),
    (0x1fa58, 0x1fa5f), (0x1fa6e, 0x1faff), (0x1fc00, 0x1fffd),
];

/// The colours of skin, `Emoji_Modifier`.
const MODIFIERS: (u32, u32) = (0x1f3fb, 0x1f3ff);
/// Shows the sign before it as an emoji.
const AS_EMOJI: char = '\u{fe0f}';
/// Makes one emoji of two.
const JOINER: char = '\u{200d}';

fn is_in(runs: &[(u32, u32)], one: char) -> bool {
    let one = u32::from(one);
    let at = runs.partition_point(|(_, last)| *last < one);
    runs.get(at).is_some_and(|(first, _)| *first <= one)
}

fn is_pictograph(one: char) -> bool {
    is_in(&PICTOGRAPHS, one)
}

/// Whether nobody sees the `n`th of `all`. The two signs that emoji are made of are
/// fine where they make one, and there alone.
fn is_unseen(all: &[char], n: usize) -> bool {
    let before = |back: usize| n.checked_sub(back).map(|at| all[at]);
    let is_emoji =
        |one: Option<char>| one.is_some_and(|one| is_pictograph(one) || is_in(&[MODIFIERS], one));
    match all[n] {
        AS_EMOJI => !is_emoji(before(1)),
        JOINER => {
            let follows = is_emoji(before(1)) || before(1) == Some(AS_EMOJI) && is_emoji(before(2));
            let next = all.get(n + 1);
            !(follows && next.is_some_and(|next| is_pictograph(*next)))
        }
        one => is_in(&RUNS, one),
    }
}

/// `line`, when a person can read it as it is: it says something, a gate shows all of
/// it, and it has no signs that nobody sees. Otherwise the code and the words of the
/// refusal, which [`refused`](crate::refused) makes an error. A function that calls
/// [`take_yes`](crate::take_yes) itself gives it what its describer answers for the
/// same call.
pub fn check_line(line: impl Into<String>) -> Result<Line, Wrong> {
    let line = line.into();
    if line.trim().is_empty() || line.chars().count() > LINE {
        return Err((TOO_LONG, NO_ROOM.to_string()));
    }
    let all: Vec<char> = line.chars().collect();
    if (0..all.len()).any(|n| is_unseen(&all, n)) {
        return Err((UNREADABLE, UNSEEN.to_string()));
    }
    Ok(Line(line))
}

/// A text that somebody chose, for a line: in quotes, so that nothing in it passes for
/// the end of it, and each sign that nobody sees by its number, `\u200c`. A name can
/// have such a sign by right, as Persian ones do, and nobody could change it.
pub fn quoted(text: &str) -> String {
    let all: Vec<char> = serde_json::Value::from(text).to_string().chars().collect();
    let shown = |n: usize| match (is_unseen(&all, n), u32::from(all[n])) {
        (false, _) => all[n].to_string(),
        (true, code @ 0x10000..) => format!("\\u{{{code:x}}}"),
        (true, code) => format!("\\u{code:04x}"),
    };
    (0..all.len()).map(shown).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn examples() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/unseen.json")).unwrap()
    }

    #[test]
    fn what_nobody_sees_is_what_the_other_program_counts_as_that() {
        let examples = examples();
        let of = |name: &str| -> Vec<(u32, u32)> {
            serde_json::from_value(examples[name].clone()).unwrap()
        };
        let all = [of("runs"), of("pictographs"), of("modifiers")];
        assert!(all[0].len() > 20 && all[1].len() > 100);
        for one in '\0'..=char::MAX {
            let code = u32::from(one);
            let is_there = |runs: &Vec<(u32, u32)>| {
                let mut runs = runs.iter();
                runs.any(|(first, last)| (*first..=*last).contains(&code))
            };
            let [runs, pictographs, modifiers] = &all;
            let is = [
                is_in(&RUNS, one),
                is_pictograph(one),
                is_in(&[MODIFIERS], one),
            ];
            let wants = [runs, pictographs, modifiers].map(is_there);
            assert_eq!(is, wants, "{}", one.escape_unicode());
        }
    }

    #[test]
    fn a_name_is_quoted_as_the_other_program_does_it() {
        let examples = examples();
        let all = examples["quoted"].as_array().unwrap();
        assert!(all.len() >= 30, "{}", all.len());
        for one in all {
            let (text, wants) = (one[0].as_str().unwrap(), one[1].as_str().unwrap());
            assert_eq!(quoted(text), wants, "{}", text.escape_unicode());
            // Then nothing is left in it that a line is refused for.
            assert!(check_line(quoted(text)).is_ok(), "{wants}");
        }
    }

    #[test]
    fn a_line_that_nobody_can_read_as_it_is_says_why() {
        let of = |line: &str| check_line(line).map(|_| ()).map_err(|(code, _)| code);
        assert_eq!(of("Shop: tea for \u{1f469}\u{200d}\u{1f4bb}"), Ok(()));
        assert_eq!(of(&"é".repeat(LINE)), Ok(()));
        assert_eq!(of(&"é".repeat(LINE + 1)), Err(TOO_LONG));
        assert_eq!(of(" "), Err(TOO_LONG));
        for odd in ["te\u{200d}a", "tea\n", "te\u{fe0f}a", "te\u{3164}a"] {
            assert_eq!(of(odd), Err(UNREADABLE), "{odd:?}");
        }
    }
}
