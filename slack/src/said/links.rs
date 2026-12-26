//! The links in a text, by where they lead and not by their own words, for what a cut
//! line says of them. It may take something for a link that Slack makes none of, and
//! that says only that there is more to see.

/// A link as it stands in a text, with its brackets and its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub begins: usize,
    pub ends: usize,
    pub host: String,
    /// Where its host ends: whoever reads that far knows where it leads.
    pub leads: usize,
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
    let address = inner[..long].split('|').next().unwrap_or_default();
    let (host, leads) = host_of(address)?;
    Some(Ok(Link {
        begins,
        ends: begins + 1 + long + 1,
        host,
        leads: begins + 1 + leads,
    }))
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
    let at = begins + 1 + long + 2;
    // A title may stand behind it.
    let address = address[..ends].split([' ', '"']).next().unwrap_or_default();
    let (host, leads) = host_of(address).or_else(|| bare_host(address))?;
    Some(Ok(Link {
        begins,
        ends: at + ends + 1,
        host,
        leads: at + leads,
    }))
}

/// A word that is an address by itself, with or without its scheme. What glues it to
/// other words ends it, and so does the writing that has no spaces between them.
fn bare(text: &str, begins: usize) -> Found {
    let is_end = |c: char| {
        c.is_whitespace() || OPENS.contains(c) || !(has_spaces(c) || is_dot(c) || is_sign(c))
    };
    let rest = &text[begins..];
    let glues = |at: usize, c: char| {
        let after = &rest[at + c.len_utf8()..];
        ",;=&:\u{2026}".contains(c) || c == '.' && after.starts_with('.')
    };
    let mut chars = rest.char_indices();
    let stop = chars.find(|(at, c)| is_end(*c) || glues(*at, *c));
    let long = stop.map_or(rest.len(), |(at, _)| at);
    let (word, behind) = rest.split_at(long);
    let has_scheme = behind.starts_with("://");
    let scheme = match has_scheme {
        true => word.len() - word.trim_end_matches(is_of_a_scheme).len(),
        false => 0,
    };
    // Such as `*` and quotes around it, or a full stop behind it.
    let signs = |c: char| is_sign(c) || is_dot(c);
    let inner = word[..long - scheme].trim_start_matches(|c| signs(c) || c == '/');
    let at = begins + long - scheme - inner.len();
    let inner = inner.trim_end_matches(signs);
    if let Some((host, leads)) = bare_host(inner) {
        return Some(Ok(Link {
            begins: at,
            ends: at + inner.len(),
            host,
            leads: at + leads,
        }));
    }
    if !has_scheme {
        return (long > 0).then_some(Err(begins + long));
    }
    // To its end, or to where the next one begins.
    let address = &rest[long - scheme..];
    let mut ends = address.len();
    let mut word = 0;
    for (at, c) in address.char_indices().skip(scheme + 3) {
        if is_end(c) {
            ends = at;
            break;
        }
        if address[at..].starts_with("://") {
            ends = word;
            break;
        }
        if !is_of_a_scheme(c) {
            word = at + c.len_utf8();
        }
    }
    let at = begins + long - scheme;
    let address = address[..ends].trim_end_matches(signs);
    Some(match host_of(address) {
        Some((host, leads)) => Ok(Link {
            begins: at,
            ends: at + address.len(),
            host,
            leads: at + leads,
        }),
        None => Err(begins + long + 3),
    })
}

fn is_of_a_scheme(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn is_sign(c: char) -> bool {
    ".,;:!?'*_`~\u{2018}\u{2019}\u{201a}\u{201c}\u{201d}\u{201e}\u{ab}\u{bb}\u{2026}".contains(c)
}

/// Whether a letter is of a writing that has spaces between its words.
pub fn has_spaces(c: char) -> bool {
    c < '\u{e00}' || ('\u{1e00}'..'\u{2000}').contains(&c)
}

/// The host that an address with a scheme leads to: behind a name and a password, and
/// before a port. And where that ends in the address.
fn host_of(address: &str) -> Option<(String, usize)> {
    let begins = address.find("://")? + 3;
    let host = address[begins..].split(['/', '?', '#', '\\', '|']).next()?;
    let ends = begins + host.len();
    let host = host.rsplit('@').next()?;
    let host = match host.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|c| c.is_ascii_digit()) => host,
        _ => host,
    };
    (!host.is_empty()).then(|| (host.to_string(), ends))
}

/// The host at the start of a word without a scheme, if it can be one that Slack makes
/// a link of. A mail address is none.
fn bare_host(word: &str) -> Option<(String, usize)> {
    let host = word.split(['/', '?', '#', ':']).next()?;
    let ending = host.rsplit(is_dot).next()?;
    let is_word = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || "-_".contains(c))
    };
    let is_host = host.chars().take(LONGEST + 1).count() <= LONGEST
        && host.contains(is_dot)
        && host.split(is_dot).all(is_word)
        && ending.chars().count() > 1
        && (ending.chars().all(char::is_alphabetic) || ending.starts_with("xn--"))
        && !FILES.contains(&ending.to_ascii_lowercase().as_str());
    is_host.then(|| (host.to_string(), host.len()))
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
            "Siehe:HOST",
            "Hallo,HOST/x",
            "ok...HOST",
            "ok\u{2026}HOST",
            "HOST&x=1",
            "u=HOST;",
            "[here](https://HOST \"title\")",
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
        let hosts =
            |text: &str| -> Vec<String> { links(text).into_iter().map(|link| link.host).collect() };
        let text = "a.example b.example/x <https://c.example> [d](https://e.example)";
        assert_eq!(
            hosts(text),
            ["a.example", "b.example", "c.example", "e.example"]
        );
        // Glued to each other.
        for text in [
            "https://a.example,https://b.example/x",
            "https://a.example/x,https://b.example/x",
            "a.example,b.example",
            "a.example/https://b.example",
        ] {
            assert_eq!(hosts(text), ["a.example", "b.example"], "{text}");
        }
    }

    /// Whoever reads as far as that has seen the host.
    #[test]
    fn a_link_says_where_its_host_ends() {
        for (text, read) in [
            ("https://a.example:80/x y", "https://a.example:80"),
            ("(a.example/x)", "(a.example"),
            ("<https://a.example/x|b.example>", "<https://a.example"),
            (
                "[b.example](https://a.example/x)",
                "[b.example](https://a.example",
            ),
        ] {
            assert_eq!(&text[..links(text)[0].leads], read);
        }
    }

    /// A text of nothing but the starts of links takes no longer than another one.
    #[test]
    fn many_open_brackets_are_no_work() {
        for start in [
            "<",
            "[",
            "](",
            "<https://",
            "a.",
            "a.bc,",
            "https://a.bc,",
            "x:",
        ] {
            let text = start.repeat(40_000);
            assert!(links(&text).len() <= 40_000);
        }
    }
}
