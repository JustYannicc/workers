//! A text as GitHub shows it once its Markdown and its HTML are read, as far as
//! a reference to an issue goes: GitHub looks for those in what is shown.

use super::line::rendered;

/// For a reference that gives no sign of ASCII: whatever it is, it is no letter
/// of a repository's name.
const OTHER: char = '\u{fffd}';
/// HTML takes these without their `;` too, whatever comes after them. The other
/// ones without it give neither a sign of ASCII nor a blank.
const UNENDED: [&str; 9] = ["nbsp", "quot", "QUOT", "amp", "AMP", "lt", "LT", "gt", "GT"];
/// More tags than this that never end are no text of anybody's.
const MANY: usize = 100;

/// None when nobody can tell in a reasonable time. A tag and a comment are a
/// blank here: GitHub takes a reference only from one piece of text, so none goes
/// on behind them, and one may well begin there.
pub(crate) fn shown(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut endless = 0;
    while let Some((mut c, mut long)) = rendered(rest) {
        // The only one that is two letters.
        if let Some(after) = rest.strip_prefix("&fjlig;") {
            out.push_str("fj");
            rest = after;
            continue;
        }
        if is_markup(rest) {
            match end_of(rest) {
                Some(end) => (c, long) = (' ', end),
                None => endless += 1,
            }
            if endless > MANY {
                return None;
            }
        } else if (c, long) == ('&', 1)
            && let Some(end) = other(rest)
        {
            (c, long) = (OTHER, end);
        }
        out.push(c);
        rest = &rest[long..];
    }
    Some(out)
}

/// A reference by a name that is no sign of ASCII, a blank for example.
fn other(text: &str) -> Option<usize> {
    let name = &text[1..];
    let long = name.find(|c: char| !c.is_ascii_alphanumeric());
    let long = long.unwrap_or(name.len());
    if long > 0 && name[long..].starts_with(';') {
        return Some(long + 2);
    }
    let unended = UNENDED.iter().find(|one| name.starts_with(**one))?;
    Some(1 + unended.len())
}

/// A tag, a comment, or what HTML takes for one. An address in `<` and `>` is none.
fn is_markup(text: &str) -> bool {
    let Some(inner) = text.strip_prefix('<') else {
        return false;
    };
    if inner.starts_with(['/', '!', '?']) {
        return true;
    }
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let after = inner.trim_start_matches(is_name);
    inner.starts_with(|c: char| c.is_ascii_alphabetic())
        && after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
}

/// Where it ends. In a tag a `>` in quotes does not end it, and quotes are some
/// only right after a `=`.
fn end_of(text: &str) -> Option<usize> {
    if text.starts_with("<!--") {
        let mut ends = text.match_indices('>').map(|(at, _)| at);
        let is_end = |at: &usize| text[2..*at].ends_with("--") || text[2..*at].ends_with("--!");
        return ends.find(is_end).map(|at| at + 1);
    }
    let mut quote = None;
    let mut is_value = false;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '>') => return Some(at + 1),
            (None, '"' | '\'') if is_value => quote = Some(c),
            _ => {}
        }
        is_value = c == '=' || (is_value && c.is_whitespace());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those of https://html.spec.whatwg.org/entities.json that give a sign of
    /// ASCII or a blank of it, on 25 December 2026.
    #[test]
    fn a_reference_is_what_it_stands_for() {
        for (names, sign) in [
            ("Tab", "\t"),
            ("NewLine", "\n"),
            ("excl", "!"),
            ("quot QUOT", "\""),
            ("num", "#"),
            ("dollar", "$"),
            ("percnt", "%"),
            ("amp AMP", "&"),
            ("apos", "'"),
            ("lpar", "("),
            ("rpar", ")"),
            ("ast midast", "*"),
            ("plus", "+"),
            ("comma", ","),
            ("period", "."),
            ("sol", "/"),
            ("colon", ":"),
            ("semi", ";"),
            ("lt LT", "<"),
            ("equals", "="),
            ("gt GT", ">"),
            ("quest", "?"),
            ("commat", "@"),
            ("lsqb lbrack", "["),
            ("bsol", "\\"),
            ("rsqb rbrack", "]"),
            ("Hat", "^"),
            ("lowbar UnderBar", "_"),
            ("grave DiacriticalGrave", "`"),
            ("lcub lbrace", "{"),
            ("verbar vert VerticalLine", "|"),
            ("rcub rbrace", "}"),
            ("fjlig", "fj"),
            ("#35 #0000035 #x23 #X23", "#"),
            // Blanks of other alphabets, and whatever else.
            ("nbsp NonBreakingSpace ensp ThickSpace mdash", "\u{fffd}"),
        ] {
            for name in names.split(' ') {
                let text = format!("a&{name};b");
                assert_eq!(shown(&text).unwrap(), format!("a{sign}b"), "{name}");
            }
        }
        // What it stands for is not read once more.
        assert_eq!(shown("&amp;num;1 \\&num;1").unwrap(), "&num;1 &num;1");
        assert_eq!(shown("R&D &NUM1 a &; b").unwrap(), "R&D &NUM1 a &; b");
        assert_eq!(shown("x&nbspy").unwrap(), "x\u{fffd}y");
    }

    #[test]
    fn a_backslash_goes_before_a_sign_alone() {
        let text = r"\# \/ \\# C:\dir \<b>";
        assert_eq!(shown(text).unwrap(), r"# / \# C:\dir <b>");
    }

    /// Each as GitHub's own Markdown showed it on 25 December 2026.
    #[test]
    fn a_tag_is_a_blank() {
        for tag in [
            "<b>",
            "</b>",
            "<br/>",
            "<x-y>",
            "<b\ntitle=\"x\">",
            "<b title=\"> x\">",
            "<b title= '> x'>",
            "<b title=x\">",
            "<b \">",
            "<!-- x -->",
            "<!-- <b> -- x -->",
            "<!-->",
            "<!-- x --->",
            "<!--x--!>",
            "<!X y>",
            "<?x?>",
            "</ x>",
        ] {
            assert_eq!(shown(&format!("a{tag}c")).unwrap(), "a c", "{tag}");
        }
        for text in [
            "a < b > c",
            "<https://github.com>",
            "1<2",
            "a <b",
            "<b title=\">",
        ] {
            assert_eq!(shown(text).unwrap(), text);
        }
    }

    #[test]
    fn a_long_text_is_read_once() {
        let began = std::time::Instant::now();
        assert_eq!(shown(&"<a ".repeat(100_000)), None);
        assert_eq!(shown(&"<!-- ".repeat(100_000)), None);
        for part in ["<a>", "<!-- x -->", "&x", "&#", "\\"] {
            assert!(shown(&part.repeat(100_000)).is_some(), "{part}");
        }
        assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
    }
}
