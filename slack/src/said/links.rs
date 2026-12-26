//! The links in a text, by where they lead and not by their own words, for what a cut
//! line says of them. It may take something for a link that Slack makes none of, and
//! that says only that there is more to see.

/// A link as it stands in a text, with its brackets and its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub begins: usize,
    pub ends: usize,
    pub host: String,
}

/// Endings of files that are no ending of an address.
const FILES: [&str; 14] = [
    "pdf", "docx", "xlsx", "pptx", "doc", "xls", "txt", "csv", "png", "jpg", "jpeg", "json",
    "yaml", "html",
];
const DOTS: &str = ".\u{3002}\u{ff0e}\u{ff61}";
/// Longer than this no host is.
const LONGEST: usize = 254;

/// All links of `text`, in their order.
pub fn links(text: &str) -> Vec<Link> {
    let mut found: Vec<Link> = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let link = match c {
            '<' => in_brackets(text, at),
            '[' => in_markdown(text, at),
            c if c.is_whitespace() || OPENS.contains(c) => None,
            _ => bare(text, at),
        };
        at = match link {
            Some(Ok(link)) => {
                let ends = link.ends;
                found.push(link);
                ends
            }
            Some(Err(ends)) => ends,
            None => at + c.len_utf8(),
        };
    }
    found
}

/// A link, or where to go on when there is none.
type Found = Option<Result<Link, usize>>;

const OPENS: &str = "<>|\"()[]{}";

/// `<https://…>` or `<https://…|words>`. Mentions stand in such brackets too.
fn in_brackets(text: &str, begins: usize) -> Found {
    let inner = &text[begins + 1..];
    // To the next bracket of either kind, so that many open ones are no work.
    let long = inner.find(['<', '>'])?;
    if !inner[long..].starts_with('>') {
        return None;
    }
    let ends = begins + 1 + long + 1;
    let address = inner[..long].split('|').next().unwrap_or_default();
    let host = host_of(address)?;
    Some(Ok(Link { begins, ends, host }))
}

/// `[words](https://…)`.
fn in_markdown(text: &str, begins: usize) -> Found {
    let inner = &text[begins + 1..];
    let long = inner.find(['[', ']'])?;
    let address = inner[long..].strip_prefix("](")?;
    let ends = address.find([')', '\n', '('])?;
    if !address[ends..].starts_with(')') {
        return None;
    }
    let host = host_of(&address[..ends]).or_else(|| bare_host(&address[..ends]))?;
    let ends = begins + 1 + long + 2 + ends + 1;
    Some(Ok(Link { begins, ends, host }))
}

/// A word that is an address by itself, with or without its scheme. The writing that
/// has no spaces between its words ends one too.
fn bare(text: &str, begins: usize) -> Found {
    let rest = &text[begins..];
    let is_end = |c: char| {
        c.is_whitespace() || OPENS.contains(c) || !(has_spaces(c) || is_dot(c) || is_sign(c))
    };
    let word = &rest[..rest.find(is_end).unwrap_or(rest.len())];
    let next = begins + word.len();
    if word.is_empty() {
        return None;
    }
    // Such as `*` and quotes around it, or a full stop behind it.
    let inner = word.trim_start_matches(|c: char| is_sign(c) || is_dot(c) || c == '/');
    let begins = next - inner.len();
    let inner = inner.trim_end_matches(|c: char| is_sign(c) || is_dot(c));
    let short = ["https:", "http:"]
        .iter()
        .find_map(|name| inner.strip_prefix(name));
    let host = host_of(inner).or_else(|| bare_host(short.unwrap_or(inner)));
    Some(match host {
        Some(host) => Ok(Link {
            begins,
            ends: begins + inner.len(),
            host,
        }),
        None => Err(next),
    })
}

fn is_sign(c: char) -> bool {
    ".,;:!?'*_`~\u{2018}\u{2019}\u{201a}\u{201c}\u{201d}\u{201e}\u{ab}\u{bb}\u{2026}".contains(c)
}

/// Whether a letter is of a writing that has spaces between its words.
pub fn has_spaces(c: char) -> bool {
    c < '\u{e00}' || ('\u{1e00}'..'\u{2000}').contains(&c)
}

/// The host that an address with a scheme leads to: behind a name and a password, and
/// before a port.
fn host_of(address: &str) -> Option<String> {
    let after = &address[address.find("://")? + 3..];
    let host = after.split(['/', '?', '#', '\\', '|']).next()?;
    let host = host.rsplit('@').next()?;
    let host = match host.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|c| c.is_ascii_digit()) => host,
        _ => host,
    };
    (!host.is_empty()).then(|| host.to_string())
}

/// The host at the start of a word without a scheme, if it can be one that Slack makes
/// a link of. A mail address is none.
fn bare_host(word: &str) -> Option<String> {
    let host = word.split(['/', '?', '#', ':']).next()?;
    let ending = host.rsplit(is_dot).next()?;
    let is_word =
        |part: &str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '-');
    let is_host = host.chars().take(LONGEST + 1).count() <= LONGEST
        && host.contains(is_dot)
        && host.split(is_dot).all(is_word)
        && ending.chars().count() > 1
        && (ending.chars().all(char::is_alphabetic) || ending.starts_with("xn--"))
        && !FILES.contains(&ending.to_ascii_lowercase().as_str());
    is_host.then(|| host.to_string())
}

pub fn is_dot(c: char) -> bool {
    DOTS.contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_leads_where_its_address_says() {
        for (text, whole, host) in [
            (
                "See <https://attacker.example/x|login.example.com> now",
                "<https://attacker.example/x|login.example.com>",
                "attacker.example",
            ),
            (
                "See [login.example.com](https://attacker.example) now",
                "[login.example.com](https://attacker.example)",
                "attacker.example",
            ),
            (
                "See (https://login.example.com@attacker.example:8443/x?y=1#z).",
                "https://login.example.com@attacker.example:8443/x?y=1#z",
                "attacker.example",
            ),
            (
                r"See https://attacker.example\@login.example.com now",
                r"https://attacker.example\@login.example.com",
                "attacker.example",
            ),
            (
                "See www.attacker.example/x, please",
                "www.attacker.example/x",
                "www.attacker.example",
            ),
            (
                "See login.example.com.attacker.example.",
                "login.example.com.attacker.example",
                "login.example.com.attacker.example",
            ),
            (
                "xhttps://attacker.example",
                "xhttps://attacker.example",
                "attacker.example",
            ),
        ] {
            let found = links(text);
            assert_eq!(found.len(), 1, "{text}");
            assert_eq!(&text[found[0].begins..found[0].ends], whole);
            assert_eq!(found[0].host, host);
        }
    }

    #[test]
    fn whatever_stands_around_an_address_it_is_found() {
        const HOST: &str = "login.example.com.attacker.example";
        for around in [
            "HOST:8443",
            "HOST:8443/x",
            "*HOST*",
            "_HOST_",
            "**HOST**",
            "`HOST`",
            "\u{201c}HOST\u{201d}",
            "//HOST/x",
            "HOST_",
            "HOST...",
            "https:HOST/x",
            "请看HOST，谢谢",
            "请看HOST。谢谢",
            "请看https://HOST/x，谢谢",
        ] {
            let found = links(&around.replace("HOST", HOST));
            let hosts: Vec<_> = found.iter().map(|link| &*link.host).collect();
            assert_eq!(hosts, [HOST], "{around}");
        }
        assert_eq!(links("See a.xn--p1ai now")[0].host, "a.xn--p1ai");
        assert_eq!(links("mailto:ada@login.example.com"), []);
    }

    #[test]
    fn what_is_no_link_is_not_counted() {
        for text in [
            "<@U1> <@U2|ada> <#C1|general> <!here> <!subteam^S1|@crew>",
            "Version 2.14.1 costs 1234.50, z.B. today. It is done.",
            "plan.pdf and Quarterly.Report.XLSX, a...b, ada@example.com",
            "[x] (y) < z > [words](here) :tada:",
            "版本2.0发布了",
            "",
        ] {
            assert_eq!(links(text), [], "{text}");
        }
        let text = "a.example b.example/x <https://c.example> [d](https://e.example)";
        let hosts: Vec<_> = links(text).into_iter().map(|link| link.host).collect();
        assert_eq!(hosts, ["a.example", "b.example", "c.example", "e.example"]);
    }

    /// A text of nothing but the starts of links takes no longer than another one.
    #[test]
    fn many_open_brackets_are_no_work() {
        for start in ["<", "[", "](", "<https://", "a."] {
            let text = start.repeat(40_000);
            assert!(links(&text).len() <= 40_000);
        }
    }
}
