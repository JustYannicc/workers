//! Whether a workflow may decide something by the branch of a push, or by its
//! message. Many run for every push and decide inside what they publish.
//!
//! There are endless ways to write that. So a name about the push asks wherever
//! it stands, except in a few places that decide nothing, and in a few forms of
//! an `if:` that are known to say nothing about this push. What a script or an
//! action does with the branch is not seen.

use serde_yaml_ng::Value as Yaml;

const MESSAGE: &str = "github.event.head_commit.message";
const DEFAULT: &str = "github.event.repository.default_branch";
const BRANCHES: [&str; 4] = [
    "github.ref",
    "github.ref_name",
    "github.event.ref",
    "github.event.workflow_run.head_branch",
];
/// What else tells pushes apart. `github.head_ref` and `github.base_ref` do not:
/// they are empty for a push.
const OTHERS: [&str; 8] = [
    "github.ref_protected",
    "github.workflow_ref",
    "github.event.head_commit",
    "github.event.commits",
    "github.event.workflow_run.head_commit",
    "github.event.workflow_run.display_title",
    "github.event.workflow_run.pull_requests",
    "job.workflow_ref",
];
/// Of a new branch these are not what they are of every push.
const OF_A_NEW_ONE: [&str; 4] = [
    "github.event.created",
    "github.event.before",
    "github.event.base_ref",
    "github.event.compare",
];
/// More brackets in each other than anybody writes.
const DEEP: usize = 32;

/// `message`: of the commit that is pushed, when it is known. `is_new`: the push
/// makes the branch.
pub(super) fn picks(
    workflow: &Yaml,
    branch: &str,
    message: Option<&str>,
    is_new: bool,
) -> Option<&'static str> {
    let mut push = Push {
        branch: branch.to_ascii_lowercase(),
        full: format!("refs/heads/{}", branch.to_ascii_lowercase()),
        message: message.map(str::to_ascii_lowercase),
        is_new,
        hidden: Vec::new(),
    };
    push.hidden = push.hidden_in(workflow);
    let mut conditions = Vec::new();
    find(workflow, &mut |key, value| {
        conditions.extend(value.as_str().filter(|_| key == "if"));
    });
    let whole = |text: &str| {
        let inside = text.trim().strip_prefix("${{");
        read(inside.and_then(|t| t.strip_suffix("}}")).unwrap_or(text))
    };
    if !conditions
        .into_iter()
        .all(|text| push.is_quiet(&whole(text), 0))
    {
        return Some("may decide by the branch or the message");
    }
    if push.is_named(workflow, At::Top) {
        return Some("uses the branch or the message for more than a script");
    }
    let mut used = Vec::new();
    find(workflow, &mut |key, value| {
        used.extend(value.as_str().filter(|_| key == "uses"));
    });
    let is_elsewhere = |used: &str| used.contains(".github/workflows/") && !used.starts_with("./");
    let is_there = used.into_iter().any(is_elsewhere);
    is_there.then_some("runs a workflow that is not read here")
}

/// Calls `with` for each key and its value, however deep.
fn find<'a>(value: &'a Yaml, with: &mut impl FnMut(&str, &'a Yaml)) {
    match value {
        Yaml::Sequence(all) => all.iter().for_each(|one| find(one, with)),
        Yaml::Mapping(all) => {
            for (key, value) in all {
                with(key.as_str().unwrap_or_default(), value);
                find(value, with);
            }
        }
        Yaml::Tagged(tagged) => find(&tagged.value, with),
        _ => {}
    }
}

/// Where a value stands in a workflow. All that is not known is `Open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Top,
    Jobs,
    Job,
    Steps,
    Step,
    Environment,
    Services,
    Container,
    Open,
}

impl At {
    /// Under this key. None for what decides nothing here: a name, a link, a
    /// group of runs, and what goes to a script or to an action. `if`, `env` and
    /// `outputs` are looked at by themselves. The same key elsewhere, such as in
    /// a matrix, is only a name that somebody chose.
    fn under(self, key: &str) -> Option<Self> {
        match (self, key) {
            (Self::Top, "name" | "run-name" | "concurrency" | "env") => None,
            (Self::Job, "name" | "concurrency" | "if" | "env" | "outputs") => None,
            (Self::Step, "name" | "run" | "working-directory" | "with" | "if" | "env") => None,
            (Self::Environment, "url") | (Self::Container, "env") => None,
            (Self::Top, "jobs") => Some(Self::Jobs),
            (Self::Jobs, _) => Some(Self::Job),
            (Self::Job, "steps") => Some(Self::Steps),
            (Self::Job, "environment") => Some(Self::Environment),
            (Self::Job, "services") => Some(Self::Services),
            (Self::Job, "container") | (Self::Services, _) => Some(Self::Container),
            _ => Some(Self::Open),
        }
    }
}

// ---- reading ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    Text(String),
    /// `a.b.c`, also when it was `a['b'].c`.
    Name(String),
    /// `?` is anything that is not known here, and `'` a text without an end.
    Sign(&'static str),
}
use Token::{Name, Sign, Text};

/// GitHub ignores capitals.
pub(super) fn read(text: &str) -> Vec<Token> {
    read_to(None, &text.to_ascii_lowercase()).0
}

/// Up to `end`, but not to one inside a quoted text; and what comes after it.
fn read_to<'a>(end: Option<&str>, text: &'a str) -> (Vec<Token>, &'a str) {
    let mut rest = text.trim_start();
    let mut all = Vec::new();
    while let Some(c) = rest.chars().next() {
        if let Some(after) = end.and_then(|end| rest.strip_prefix(end)) {
            return (all, after);
        }
        let (token, after) = match c {
            '\'' => quoted(rest),
            _ if word(rest) > 0 => name(rest),
            _ => sign(rest),
        };
        all.push(token);
        rest = after.trim_start();
    }
    (all, "")
}

/// All that stands between `${{` and `}}` in a text.
fn expressions(value: &Yaml) -> Vec<Token> {
    let text = value.as_str().unwrap_or_default().to_ascii_lowercase();
    let mut rest = text.as_str();
    let mut all = Vec::new();
    while let Some((_, after)) = rest.split_once("${{") {
        let (tokens, after) = read_to(Some("}}"), after);
        all.extend(tokens);
        rest = after;
    }
    all
}

/// Each gives a token and what comes after it.
fn quoted(text: &str) -> (Token, &str) {
    let mut said = String::new();
    let mut rest = &text[1..];
    while let Some((part, after)) = rest.split_once('\'') {
        said.push_str(part);
        // Two are one that belongs to the text.
        let Some(more) = after.strip_prefix('\'') else {
            return (Text(said), after);
        };
        said.push('\'');
        rest = more;
    }
    (Sign("'"), "")
}

fn word(text: &str) -> usize {
    let is_in = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c);
    match text.starts_with('-') {
        true => 0,
        false => text.find(|c: char| !is_in(c)).unwrap_or(text.len()),
    }
}

fn name(text: &str) -> (Token, &str) {
    let (first, mut rest) = text.split_at(word(text));
    let mut said = first.to_string();
    loop {
        // Spaces around a dot or an index change nothing.
        let next = rest.trim_start();
        let (part, after) = if let Some(after) = next.strip_prefix('.') {
            let after = after.trim_start();
            let long = word(after).max(usize::from(after.starts_with('*')));
            (after[..long].to_string(), &after[long..])
        } else if let Some(after) = next.strip_prefix('[')
            && after.trim_start().starts_with('\'')
            && let (Text(key), after) = quoted(after.trim_start())
            && let Some(after) = after.trim_start().strip_prefix(']')
        {
            (key, after)
        } else {
            return (Name(said), rest);
        };
        if part.is_empty() {
            return (Name(said), rest);
        }
        said.push('.');
        said.push_str(&part);
        rest = after;
    }
}

fn sign(text: &str) -> (Token, &str) {
    let known = ["==", "!=", "&&", "||", "(", ")", "[", "]", ",", "!"];
    for sign in known {
        if let Some(after) = text.strip_prefix(sign) {
            return (Sign(sign), after);
        }
    }
    let mut rest = text.chars();
    rest.next();
    (Sign("?"), rest.as_str())
}

// ---- values that a condition names ----

/// A name under `env:` or `outputs:`. None is one that can't be read: any.
type Place = (&'static str, Option<String>);

/// Where a name leads.
fn place(name: &str) -> Option<Place> {
    let named = |name: Option<&str>| name.filter(|n| !["", "*"].contains(n)).map(str::to_string);
    if name == "env" || name.starts_with("env.") {
        return Some(("env", named(name.strip_prefix("env."))));
    }
    let mut parts = name.splitn(4, '.');
    let (of, _, kind) = (parts.next()?, parts.next(), parts.next());
    let is_output = matches!(kind, None | Some("outputs" | "*"));
    (["needs", "steps"].contains(&of) && is_output).then(|| ("outputs", named(parts.next())))
}

fn is_same(a: &Place, b: &Place) -> bool {
    a.0 == b.0 && (a.1.is_none() || b.1.is_none() || a.1 == b.1)
}

fn leads_to(name: &str, hidden: &[Place]) -> bool {
    place(name).is_some_and(|to| hidden.iter().any(|one| is_same(one, &to)))
}

fn names(tokens: &[Token]) -> impl Iterator<Item = &str> {
    tokens.iter().filter_map(|token| match token {
        Name(name) => Some(name.as_str()),
        _ => None,
    })
}

// ---- judging ----

struct Push {
    branch: String,
    full: String,
    message: Option<String>,
    is_new: bool,
    hidden: Vec<Place>,
}

impl Push {
    /// Whether a name is one of those, a part of one, or all that one is a part
    /// of.
    fn is_about(&self, name: &str) -> bool {
        let name = name.split(".*").next().unwrap_or_default();
        let is_in = |part: &str, whole: &str| {
            let rest = part.strip_prefix(whole);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let new = OF_A_NEW_ONE.iter().filter(|_| self.is_new);
        let mut known = BRANCHES.iter().chain(&OTHERS).chain(new);
        known.any(|known| is_in(name, known) || is_in(known, name))
    }

    /// The names under which something about the push may be: said there, or by a
    /// value that one leads to. Those that lead to each other in a circle count.
    /// What a step puts out comes from its script, and leads nowhere.
    fn hidden_in(&self, workflow: &Yaml) -> Vec<Place> {
        let mut values: Vec<(Place, Vec<Token>)> = Vec::new();
        find(workflow, &mut |key, value| {
            let kind = match key {
                "env" => "env",
                "outputs" => "outputs",
                _ => return,
            };
            let Some(all) = value.as_mapping() else {
                values.push(((kind, None), expressions(value)));
                return;
            };
            for (name, value) in all {
                // GitHub takes an expression for a key too: it can give any name.
                let known = name.as_str().filter(|name| !name.contains("${{"));
                let known = known.map(str::to_ascii_lowercase);
                let tokens = [expressions(name), expressions(value)].concat();
                values.push(((kind, known), tokens));
            }
        });
        loop {
            let before = values.len();
            let all: Vec<Place> = values.iter().map(|(place, _)| place.clone()).collect();
            values.retain(|(_, tokens)| {
                let mut named = names(tokens).filter(|name| !name.starts_with("steps"));
                self.says(tokens) || named.any(|name| leads_to(name, &all))
            });
            if values.len() == before {
                return all;
            }
        }
    }

    /// Whether it names something about the push itself, or can't be read.
    fn says(&self, tokens: &[Token]) -> bool {
        tokens.contains(&Sign("'")) || names(tokens).any(|name| self.is_about(name))
    }

    /// The same, or a value that has it.
    fn tells(&self, tokens: &[Token]) -> bool {
        self.says(tokens) || names(tokens).any(|name| leads_to(name, &self.hidden))
    }

    /// Whether a value does, wherever that decides something.
    fn is_named(&self, value: &Yaml, at: At) -> bool {
        match value {
            Yaml::Mapping(all) => all.iter().any(|(key, value)| {
                let at = at.under(key.as_str().unwrap_or_default());
                self.tells(&expressions(key)) || at.is_some_and(|at| self.is_named(value, at))
            }),
            Yaml::Sequence(all) => {
                let at = if at == At::Steps { At::Step } else { At::Open };
                all.iter().any(|one| self.is_named(one, at))
            }
            Yaml::Tagged(tagged) => self.is_named(&tagged.value, at),
            _ => self.tells(&expressions(value)),
        }
    }

    /// `&&`, `||` and brackets are joints from the top down alone. Under
    /// anything else a part can mean its opposite.
    fn is_quiet(&self, tokens: &[Token], deep: usize) -> bool {
        if !self.tells(tokens) {
            return true;
        }
        if deep > DEEP {
            return false;
        }
        let mut depth = 0;
        let mut is_one = true;
        let mut parts = vec![0];
        for (at, token) in tokens.iter().enumerate() {
            match token {
                Sign("(" | "[") => depth += 1,
                Sign(")" | "]") => depth -= 1,
                Sign("&&" | "||") if depth == 0 => parts.push(at + 1),
                _ => {}
            }
            is_one &= depth > 0 || at + 1 == tokens.len();
        }
        if parts.len() > 1 {
            let ends = parts[1..].iter().map(|at| at - 1).chain([tokens.len()]);
            let mut parts = parts.iter().zip(ends);
            return parts.all(|(from, to)| self.is_quiet(&tokens[*from..to], deep + 1));
        }
        match tokens {
            [Sign("("), inside @ .., Sign(")")] if is_one => self.is_quiet(inside, deep + 1),
            _ => self.is_known(tokens),
        }
    }

    /// The forms that say nothing about this push.
    fn is_known(&self, tokens: &[Token]) -> bool {
        let is_branch = |name: &String| BRANCHES.contains(&name.as_str());
        match tokens {
            [Name(name), Sign(sign @ ("==" | "!=")), Text(text)]
            | [Text(text), Sign(sign @ ("==" | "!=")), Name(name)] => {
                // Every branch but one is ordinary CI.
                let is_other = *sign == "!="
                    || (are_plain(text, &self.branch)
                        && *text != self.branch
                        && *text != self.full);
                (is_branch(name) && is_other) || (name == MESSAGE && self.lacks(text))
            }
            // Nothing is pushed to that one here.
            [Name(name), Sign("==" | "!="), other @ ..]
            | [other @ .., Sign("==" | "!="), Name(name)]
                if is_branch(name) =>
            {
                is_default(other)
            }
            [Sign("!"), call @ ..] => self.is_known_call(call, true),
            call => self.is_known_call(call, false),
        }
    }

    fn is_known_call(&self, call: &[Token], is_not: bool) -> bool {
        let [
            Name(function),
            Sign("("),
            Name(name),
            Sign(","),
            Text(text),
            Sign(")"),
        ] = call
        else {
            return false;
        };
        let is_every = name == "github.ref" && text == "refs/heads/";
        let begins = !are_plain(text, &self.branch)
            || self.full.starts_with(text)
            || self.branch.starts_with(text);
        match function.as_str() {
            "contains" | "startswith" if name == MESSAGE => self.lacks(text),
            "startswith" if BRANCHES.contains(&name.as_str()) => is_not || is_every || !begins,
            _ => false,
        }
    }

    fn lacks(&self, text: &str) -> bool {
        let message = self.message.as_ref();
        message.is_some_and(|m| are_plain(m, text) && !m.contains(text))
    }
}

/// Of other letters it is not known here which ones GitHub takes for the same.
fn are_plain(a: &str, b: &str) -> bool {
    a.is_ascii() && b.is_ascii()
}

fn is_default(tokens: &[Token]) -> bool {
    match tokens {
        [Name(name)] => name == DEFAULT,
        [
            Name(function),
            Sign("("),
            Text(text),
            Sign(","),
            Name(name),
            Sign(")"),
        ] => function == "format" && text == "refs/heads/{0}" && name == DEFAULT,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
