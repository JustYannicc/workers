//! The line a person reads before they allow a call: what it does and where,
//! whole or not at all, and what somebody wrote as far as it fits. Nothing in
//! it passes for something else: words that are not the worker's own stand in
//! quotes, and what nobody sees is written by its number.

use super::links::{Link, has_spaces, is_dot, links};

/// As much as an approval gate shows of a line.
pub const LINE: usize = 256;
/// The least of a text that has to fit: nobody says yes to words of which they
/// see none.
const LEAST: usize = 12;
/// The room for the words about a text's length, and some more. A text that is cut
/// can be longer by so much than the whole one.
const LENGTH: usize = 72;
/// The most characters of a host that is named behind a cut text. A longer one is
/// counted.
const HOST: usize = 100;
/// A text gives up this much before a name gives way to a count.
const READABLE: usize = 60;
/// As many names as are tried; the others are counted.
const NAMES: usize = 12;

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// The worker's own words, and what may never be cut ([`whole`]).
    Own(String),
    /// Words the person knows by their start, in at most so many characters.
    Start(String, usize),
    /// A text whose length matters: a cut one says how long it is, which links follow,
    /// and `open` that the call holds all of it.
    Text {
        words: String,
        open: bool,
        long: usize,
        links: Vec<Link>,
    },
    /// Who is told, after `, telling `: `always` whole or not at all, of `names` as
    /// many as fit, and how many others there are, `more` among them.
    Telling {
        always: Vec<String>,
        names: Vec<String>,
        more: usize,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line(Vec<Part>);

impl Line {
    pub fn own(mut self, words: impl Into<String>) -> Self {
        self.0.push(Part::Own(words.into()));
        self
    }

    pub fn start(mut self, words: impl Into<String>, most: usize) -> Self {
        self.0.push(Part::Start(words.into(), most));
        self
    }

    pub fn text(self, words: impl Into<String>) -> Self {
        self.text_of(words.into(), true)
    }

    /// A text that stands in Slack and not in the call.
    pub fn text_there(self, words: impl Into<String>) -> Self {
        self.text_of(words.into(), false)
    }

    fn text_of(mut self, words: String, open: bool) -> Self {
        let (long, links) = (words.chars().count(), links(&words));
        self.0.push(Part::Text {
            words,
            open,
            long,
            links,
        });
        self
    }

    pub fn telling(mut self, always: Vec<String>, names: Vec<String>, more: usize) -> Self {
        self.0.push(Part::Telling {
            always,
            names,
            more,
        });
        self
    }

    pub fn and(mut self, more: Line) -> Self {
        self.0.extend(more.0);
        self
    }

    /// The line with the most in it that fits. None when what may not be cut has
    /// no room.
    pub fn fit(&self) -> Option<String> {
        for least in [READABLE, LEAST] {
            for names in (0..=self.most_names()).rev() {
                // Where the links lead gives way before a name does.
                for hosts in [true, false] {
                    if hosts && !self.names_hosts() {
                        continue;
                    }
                    let more = if hosts { LENGTH + HOST } else { LENGTH };
                    // A short text may have room whole and none when it is cut.
                    let first = (least..=least + more)
                        .find_map(|most| Some((most, self.written(most, names, hosts)?)));
                    let Some((most, line)) = first else {
                        continue;
                    };
                    // A text can't grow by more than what is left, and the words about
                    // its length, which go once it is whole.
                    let left = LINE - line.chars().count();
                    let mut longest = (most..=LINE.min(most + left + more)).rev();
                    return longest.find_map(|most| self.written(most, names, hosts));
                }
            }
        }
        None
    }

    /// Whether a text of it has a link whose host may be named.
    fn names_hosts(&self) -> bool {
        self.0
            .iter()
            .any(|part| matches!(part, Part::Text { links, .. } if !links.is_empty()))
    }

    /// As many names as it may show.
    fn most_names(&self) -> usize {
        let names = self.0.iter().map(|part| match part {
            Part::Telling { names, .. } => names.len().min(NAMES),
            _ => 0,
        });
        names.max().unwrap_or(0)
    }

    /// How many characters it is too long at its shortest.
    pub fn over(&self) -> usize {
        let long = |most, names| -> usize {
            let pieces = self.pieces(most, names, false);
            pieces.map(|next| next.chars().count()).sum()
        };
        // How many names stand in it changes nothing about the texts.
        let names = (0..=self.most_names()).min_by_key(|names| long(LEAST, *names));
        let names = names.unwrap_or(0);
        let least = (LEAST..=LEAST + LENGTH).map(|most| long(most, names)).min();
        least.unwrap_or(0).saturating_sub(LINE)
    }

    fn written(&self, most: usize, names: usize, hosts: bool) -> Option<String> {
        let mut line = String::new();
        let mut long = 0;
        for next in self.pieces(most, names, hosts) {
            long += next.chars().count();
            if long > LINE {
                return None;
            }
            line.push_str(&next);
        }
        Some(line)
    }

    fn pieces(&self, most: usize, shown: usize, hosts: bool) -> impl Iterator<Item = String> {
        self.0.iter().map(move |part| match part {
            Part::Own(words) => words.clone(),
            Part::Start(words, cap) => started(words, most.min(*cap)).0,
            Part::Text {
                words,
                open,
                long,
                links,
            } => {
                let (shown, end) = cut(words, most, links);
                let about = end.map(|end| behind(*long, end, links, *open, hosts));
                shown + &about.unwrap_or_default()
            }
            Part::Telling {
                always,
                names,
                more,
            } => telling(always, names, shown, *more),
        })
    }
}

fn telling(always: &[String], names: &[String], shown: usize, more: usize) -> String {
    let shown = &names[..shown.min(names.len())];
    let more = more + names.len() - shown.len();
    let said: Vec<&str> = always.iter().chain(shown).map(String::as_str).collect();
    match (said.len(), more) {
        (0, 0) => String::new(),
        (0, 1) => ", telling 1 person or group".into(),
        (0, more) => format!(", telling {more} people or groups"),
        (_, 0) => format!(", telling {}", said.join(", ")),
        (_, more) => format!(", telling {} and {more} more", said.join(", ")),
    }
}

/// In quotes and whole. One that is longer than a line has no room anywhere, so
/// it is not read to its end.
pub fn whole(words: &str) -> String {
    let mut out = String::from("\"");
    let mut before = None;
    let mut rest = words.chars().take(LINE + 1).peekable();
    while let Some(c) = rest.next() {
        out.push_str(&shown(before, c, rest.peek().copied()));
        before = Some(c);
    }
    out.push('"');
    out
}

/// In quotes, in at most `most` characters, and whether something is missing. It
/// is cut between letters, and never inside the host of a link: the start of a
/// host can read as another one.
pub fn started(words: &str, most: usize) -> (String, bool) {
    let (start, end) = cut(words, most, &[]);
    (start, end.is_some())
}

/// The same, and where it was cut. It is cut before any of `links`, and not inside it:
/// only one with nothing before it is cut behind its host.
fn cut(words: &str, most: usize, links: &[Link]) -> (String, Option<usize>) {
    let mut pieces: Vec<(usize, String)> = Vec::new();
    let mut long = 2;
    let mut before = None;
    let mut end = None;
    let mut rest = words.char_indices().peekable();
    while let Some((at, c)) = rest.next() {
        let piece = shown(before, c, rest.peek().map(|(_, next)| *next));
        long += piece.chars().count();
        if long > most {
            end = Some(at);
            break;
        }
        pieces.push((at, piece));
        before = Some(c);
    }
    let Some(mut end) = end else {
        let all: String = pieces.into_iter().map(|(_, piece)| piece).collect();
        return (format!("\"{all}\""), None);
    };
    // Room for the mark, and nothing that belongs to the letter before the cut.
    let length = |pieces: &[(usize, String)]| -> usize {
        pieces.iter().map(|(_, piece)| piece.chars().count()).sum()
    };
    while length(&pieces) + 3 > most || words[end..].starts_with(joins) {
        match pieces.pop() {
            Some((at, _)) => end = at,
            None => break,
        }
    }
    if let Some(link) = split_link(words, end).or_else(|| split_host(words, end)) {
        end = link;
    }
    // The links stand one behind the other.
    let next = links.partition_point(|link| link.ends <= end);
    let inside = links.get(next).filter(|link| link.begins <= end);
    if let Some(link) = inside {
        // What only opened it goes too.
        let opens = |c: char| c.is_whitespace() || "([{<|".contains(c);
        let before = words[..link.begins].trim_end_matches(opens);
        if !before.is_empty() {
            end = before.len();
        }
    }
    pieces.retain(|(at, _)| *at < end);
    let start: String = pieces.into_iter().map(|(_, piece)| piece).collect();
    (format!("\"{start}…\""), Some(end))
}

/// What is said of a text that was cut at `end`: how long it is, and which links nobody
/// sees. With `hosts` a single one is named by where it leads.
fn behind(long: usize, end: usize, links: &[Link], open: bool, hosts: bool) -> String {
    // One that is cut before its host ends leads nowhere that anybody could see.
    let hidden = &links[links.partition_point(|link| link.leads <= end)..];
    let follow = match hidden {
        [] => String::new(),
        [link] if hosts && link.host.chars().count() <= HOST => {
            format!(", a link to {} follows", whole(&link.host))
        }
        [_] => ", a link follows".into(),
        _ => format!(", {} links follow", grouped(hidden.len())),
    };
    let open = if open { ": open the whole call" } else { "" };
    format!(" ({} characters{follow}{open})", grouped(long))
}

/// Where the link begins that a cut at `end` would split before the end of its
/// host.
fn split_link(words: &str, end: usize) -> Option<usize> {
    let ends = |c: char| c.is_whitespace() || "/?#|>".contains(c);
    // Its sign may stand behind the cut, but not far: `https` is short. The rest of a
    // long text is not looked at, since this is asked for every place to cut it.
    let near = (end..=words.len().min(end + 19))
        .rev()
        .find(|at| words.is_char_boundary(*at))?;
    let mut signs = words[..near].match_indices("://");
    signs.find_map(|(sign, _)| {
        let begins = words[..sign]
            .trim_end_matches(|c: char| c.is_ascii_alphanumeric())
            .len();
        let is_over = words.get(sign + 3..end).is_some_and(|host| {
            host.contains(ends) || words[end..].starts_with(ends) || end == words.len()
        });
        (begins < end && !is_over).then_some(begins)
    })
}

/// The same for an address without its `https://`, which Slack makes a link of too:
/// anything with a dot between its words and more than a number at its end, or four
/// numbers. Longer than a host can be, it is none.
fn split_host(words: &str, end: usize) -> Option<usize> {
    const LONGEST: usize = 254;
    // Not the writing without spaces: a whole text is no host.
    let in_host =
        |c: char| (c.is_alphanumeric() && has_spaces(c)) || is_dot(c) || "-_@".contains(c);
    let begins = words[..end].trim_end_matches(in_host).len();
    let rest = &words[begins..];
    let near = rest.char_indices().take(LONGEST + 1);
    let host = near.take_while(|(_, c)| in_host(*c));
    let (long, ends) = host.fold((0, 0), |(long, _), (at, c)| (long + 1, at + c.len_utf8()));
    let host = rest[..ends].trim_end_matches(is_dot);
    let parts: Vec<_> = host.split(is_dot).filter(|part| !part.is_empty()).collect();
    let is_number = |part: &&str| part.bytes().all(|c| c.is_ascii_digit());
    let is_host = match parts.last() {
        Some(last) if is_number(last) => parts.len() == 4 && parts.iter().all(is_number),
        _ => parts.len() > 1,
    };
    (is_host && long <= LONGEST && begins < end && end < begins + host.len()).then_some(begins)
}

/// `3200` as `3,200`.
pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A letter as the line has it: what could end the quotes is escaped, and what
/// nobody sees, turns the direction or ends the line stands by its number. The
/// two that emoji are made of stand where they make one.
fn shown(before: Option<char>, c: char, after: Option<char>) -> String {
    let makes_one = match c {
        '\u{fe0f}' => before.is_some_and(is_picture),
        '\u{200d}' => {
            before.is_some_and(|c| is_picture(c) || c == '\u{fe0f}')
                && after.is_some_and(is_picture)
        }
        _ => false,
    };
    if makes_one {
        return c.to_string();
    }
    match c {
        '\'' => return c.to_string(),
        c if is_blank(c) => return c.escape_unicode().to_string(),
        _ => {}
    }
    // After another letter, so that an accent of its own stays one.
    let text = format!("a{c}");
    text.escape_debug().skip(1).collect()
}

/// Letters that show nothing and that Rust prints all the same.
fn is_blank(c: char) -> bool {
    matches!(c,
        '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
}

fn is_picture(c: char) -> bool {
    matches!(c, '\u{2190}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}') && c != '\u{2800}'
}

/// Whether a letter belongs to the one before it: an accent, or a part of an emoji.
fn joins(c: char) -> bool {
    matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}')
        // By itself an accent is escaped, and after a letter it isn't.
        || (!c.is_ascii() && shown(None, c, None).chars().count() == 1 && c.escape_debug().count() > 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_sees_stands_by_its_number_and_quotes_do_not_end() {
        for (given, line) in [
            ("See you", r#""See you""#),
            ("it's \"done\"\\", r#""it's \"done\"\\""#),
            ("a\nSlack: b\tc", r#""a\nSlack: b\tc""#),
            ("pay\u{202e}001", r#""pay\u{202e}001""#),
            (
                "a\u{200b}b\u{ad}c\u{3164}\u{2800}",
                r#""a\u{200b}b\u{ad}c\u{3164}\u{2800}""#,
            ),
            ("a\u{fe0f}b\u{200d}c", r#""a\u{fe0f}b\u{200d}c""#),
            // Other writing, accents and emoji stay what they are.
            ("Zoë e\u{301}té สวัสดี नमस्ते", "\"Zoë e\u{301}té สวัสดี नमस्ते\""),
            ("❤\u{fe0f} 👩\u{200d}🚀 👍🏽", "\"❤\u{fe0f} 👩\u{200d}🚀 👍🏽\""),
        ] {
            assert_eq!(whole(given), line);
            assert_eq!(started(given, LINE), (line.to_string(), false));
        }
    }

    #[test]
    fn a_cut_text_shows_it_and_says_how_long_it_is() {
        assert_eq!(started("abcdefgh", 10), ("\"abcdefgh\"".into(), false));
        assert_eq!(started("abcdefghi", 10), ("\"abcdefg…\"".into(), true));
        assert_eq!(
            behind(1204, 7, &[], true, true),
            " (1,204 characters: open the whole call)"
        );
        // Never between a letter and what belongs to it.
        assert_eq!(started("abcdefe\u{301}xyz", 10).0, "\"abcdef…\"");
        assert_eq!(started("abcde👩\u{200d}🚀xyz", 9).0, "\"abcde…\"");
        // An escape is whole too.
        assert_eq!(started("abcd\u{202e}xyz", 10).0, "\"abcd…\"");
    }

    #[test]
    fn a_host_is_shown_whole_or_not_at_all() {
        let text = "See https://example.com.evil.test/login now";
        for most in 5..40 {
            let (line, _) = started(text, most);
            assert!(
                !line.contains("http") || line.contains("https://example.com.evil.test"),
                "{line}"
            );
        }
        assert!(started(text, 40).0.contains("evil.test/"));
    }

    #[test]
    fn so_is_one_without_its_scheme() {
        for host in [
            "login.example.com.attacker.example",
            "login.example.com@attacker.example",
            "login-example.com.attacker.example",
            "логин.example.com.attacker.example",
            "login.example.com。attacker．example",
        ] {
            for text in [format!("See {host}/login now"), format!("({host}). Bye")] {
                for most in 5..60 {
                    let (line, _) = started(&text, most);
                    let begins = host.chars().next().unwrap();
                    assert!(!line.contains(begins) || line.contains(host), "{line}");
                }
            }
        }
        for around in [
            "*HOST:8443/x*",
            "_HOST_",
            "`HOST`",
            "//HOST/x",
            "请看HOST，谢谢",
        ] {
            let text = around.replace("HOST", "login.example.com.attacker.example");
            for most in 5..60 {
                let (line, _) = started(&text, most);
                let whole = line.contains("login.example.com.attacker.example");
                assert!(!line.contains('l') || whole, "{line}");
            }
        }
        let text = "See 192.168.10.100 now";
        for most in 5..22 {
            let (line, _) = started(text, most);
            assert!(
                !line.contains('1') || line.contains("192.168.10.100"),
                "{line}"
            );
        }
        // Other words are cut as before, with a dot at their end or none.
        assert_eq!(started("It is done. Goodbye", 17).0, "\"It is done. Go…\"");
        assert_eq!(started("It is done.", 12).0, "\"It is don…\"");
        assert_eq!(started("It costs 1234.50 now", 16).0, "\"It costs 1234…\"");
        assert_eq!(started("Version 2.14.1", 14).0, "\"Version 2.1…\"");
        // A text without spaces is no host, and nothing longer than one is.
        let text = "版本2.0发布了".repeat(20);
        assert_eq!(started(&text, 12).0.chars().count(), 12);
        let text = "a.".repeat(200);
        assert_eq!(started(&text, 12).0, "\"a.a.a.a.a…\"");
    }

    /// `room` is what a line has for a text and the words about it.
    fn text_in(room: usize, text: &str) -> Option<String> {
        let line = Line::default().own("h".repeat(LINE - room)).text(text);
        let line = line.fit()?;
        assert!(line.chars().count() <= LINE, "{line}");
        Some(line.trim_start_matches('h').to_string())
    }

    #[test]
    fn a_link_that_nobody_sees_is_named_by_where_it_leads() {
        let words = "word ".repeat(60);
        let link = "<https://attacker.example/x|login.example.com>";
        let line = text_in(LINE, &format!("{words}{link}")).unwrap();
        let said = r#"(346 characters, a link to "attacker.example" follows: open the whole call)"#;
        assert!(line.ends_with(said), "{line}");
        assert!(!line.contains("login"), "{line}");
        // Without room for the host it is counted, and so are several.
        let line = text_in(75, &format!("{words}{link}")).unwrap();
        assert!(
            line.ends_with("(346 characters, a link follows: open the whole call)"),
            "{line}"
        );
        let line = text_in(LINE, &format!("{words}{link} {link} b.example")).unwrap();
        assert!(line.contains(" characters, 3 links follow: open"), "{line}");
        let long = format!("{words}https://{}.example", "a".repeat(120));
        let line = text_in(LINE, &long).unwrap();
        assert!(line.contains(", a link follows: open"), "{line}");
        // A text that stands in Slack is not in the call.
        let there = Line::default().text_there(format!("{words}{link}"));
        let line = there.fit().unwrap();
        assert!(
            line.ends_with(r#", a link to "attacker.example" follows)"#),
            "{line}"
        );
    }

    #[test]
    fn a_link_stands_whole_or_behind_the_cut() {
        let link = "https://example.com/a/path/that/is/long";
        let text = format!("Read this ({link}) and then {}", "word ".repeat(60));
        for room in 60..=LINE {
            let Some(line) = text_in(room, &text) else {
                continue;
            };
            let (shown, about) = line.split_once("…\"").unwrap();
            let is_named = about.contains("a link");
            assert_ne!(shown.contains(link), is_named, "{room}: {line}");
            assert!(
                shown.contains(link) || !shown.contains("http"),
                "{room}: {line}"
            );
            assert!(!shown.ends_with('('), "{room}: {line}");
        }
        // With nothing before it, where it leads is what a person has to see.
        let line = text_in(100, &format!("{link}/{}", "a".repeat(300))).unwrap();
        assert!(line.starts_with("\"https://example.com/"), "{line}");
        assert!(!line.contains("follows"), "{line}");
    }

    /// Its words stand there, and may name another host.
    #[test]
    fn a_link_at_the_start_is_named_when_only_its_words_are_seen() {
        let words = "Please confirm your account at login.example.com before Friday";
        let rest = "word ".repeat(80);
        for (link, is_named) in [
            (format!("[{words}](https://attacker.example/x)"), true),
            // Here the address stands before the words.
            (format!("<https://attacker.example/x|{words}>"), false),
        ] {
            let line = text_in(120, &format!("{link} {rest}")).unwrap();
            let named = line.contains(r#"a link to "attacker.example" follows"#);
            let counted = line.contains(", a link follows");
            assert_eq!(named || counted, is_named, "{line}");
            assert_eq!(
                line.contains("https://attacker.example"),
                !is_named,
                "{line}"
            );
        }
    }

    /// Each try to cut it looks only at what is near the cut.
    #[test]
    fn a_very_long_text_full_of_links_has_a_line() {
        let text = "word https://a.example/x, b.example ".repeat(1_200);
        let names = (0..12).map(|n| format!("\"Person {n}\"")).collect();
        let line = Line::default().own("h".repeat(140));
        let line = line.telling(vec![], names, 0).text(&*text);
        assert!(line.fit().unwrap().contains("2,400 links follow"));
    }

    #[test]
    fn what_may_not_be_cut_is_whole_and_the_text_takes_the_rest() {
        let line = |how: usize, text: &str, names: usize| {
            Line::default()
                .own("h".repeat(how))
                .telling(vec!["@here".into()], vec!["\"Ann\"".into(); names], 0)
                .own(": ")
                .text(text)
                .fit()
        };
        assert_eq!(line(3, "Hi", 0).unwrap(), "hhh, telling @here: \"Hi\"");
        assert_eq!(
            line(3, "Hi", 1).unwrap(),
            "hhh, telling @here, \"Ann\": \"Hi\""
        );
        let long = "t".repeat(5000);
        for how in 0..=LINE {
            for names in [0, 1, 3, 40] {
                let Some(line) = line(how, &long, names) else {
                    assert!(how > 170, "{how} {names}");
                    continue;
                };
                assert!(line.chars().count() <= LINE, "{line}");
                assert!(line.starts_with(&"h".repeat(how)), "{line}");
                assert!(line.contains(&"t".repeat(LEAST - 3)), "{line}");
                assert!(
                    line.ends_with("(5,000 characters: open the whole call)"),
                    "{line}"
                );
                assert!(line.contains(", telling @here"), "{line}");
            }
        }
        assert_eq!(line(LINE, "x", 0), None);
    }

    /// Cut, a short text is longer than whole, by the words about its length. So the
    /// words beside it give way first.
    #[test]
    fn a_short_text_that_has_room_whole_is_whole() {
        let line = |room: usize| {
            Line::default()
                .own("h".repeat(LINE - room))
                .start("Shall we meet? ".repeat(9), 60)
                .text("Invoice 13!")
        };
        // 13 for the text in its quotes, and as many for the start of the other.
        for room in 26..=80 {
            let line = line(room).fit().expect("it has room");
            assert!(line.ends_with(r#"…""Invoice 13!""#), "{room}: {line}");
        }
        assert_eq!((line(25).fit(), line(25).over()), (None, 1));
        // One that is longer than what is always shown of a text.
        let long = "t".repeat(90);
        let line = Line::default().own("h".repeat(LINE - 92)).text(&*long);
        assert!(line.fit().unwrap().ends_with(&format!("h\"{long}\"")));
    }

    /// A short name takes less room than the words that count it.
    #[test]
    fn how_much_too_long_a_line_is_goes_by_its_shortest_form() {
        // 14 for `, telling "Al"`, and 4 for the text.
        let line = |room: usize| {
            Line::default()
                .own("h".repeat(LINE - room))
                .telling(vec![], vec!["\"Al\"".into()], 0)
                .text("Hi")
        };
        assert!(line(18).fit().is_some());
        for room in 0..18 {
            assert_eq!((line(room).fit(), line(room).over()), (None, 18 - room));
        }
    }

    #[test]
    fn names_that_do_not_fit_are_counted() {
        let names: Vec<String> = (0..40).map(|n| format!("\"Person {n:02}\"")).collect();
        let line = Line::default().own("x").telling(vec![], names, 3);
        let line = line.own(": ").text("Hi");
        let line = line.fit().unwrap();
        assert!(line.contains("\"Person 11\" and 31 more: \"Hi\""), "{line}");
    }

    #[test]
    fn nobody_is_told_without_a_word_and_a_line_says_how_much_too_long_it_is() {
        let only = |names: usize, more: usize| {
            let names = vec!["n".repeat(300); names];
            let line = Line::default().own("x").telling(vec![], names, more);
            line.fit().unwrap()
        };
        assert_eq!(only(0, 0), "x");
        assert_eq!(only(1, 0), "x, telling 1 person or group");
        assert_eq!(only(1, 2), "x, telling 3 people or groups");
        let long = |how: usize| Line::default().own("h".repeat(how)).own("!");
        assert_eq!((long(LINE - 1).over(), long(LINE + 4).over()), (0, 5));
    }
}
