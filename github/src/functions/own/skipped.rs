//! Whether a workflow never runs in a repository, by the `if:` of its jobs. A copy
//! of somebody's project brings their workflows along, and those mostly ask for the
//! name of the original. Only what is false whatever else holds counts: what this
//! does not read could be true.

use serde_yaml_ng::Value as Yaml;

use super::conditions::{Token, read};
use Token::{Name, Sign, Text};

/// More brackets in each other than anybody writes.
const DEEP: usize = 32;
/// With one of these a job can run though one that it needs did not.
const AFTER_ALL: [&str; 4] = ["always", "failure", "cancelled", "success"];

struct Here<'a> {
    /// `owner/name`, in small letters, and the owner.
    repository: String,
    /// The jobs that are known not to run.
    off: Vec<&'a str>,
}

/// `repository`: `owner/name`, as GitHub has it now.
pub(super) fn never_runs(workflow: &Yaml, repository: &str) -> bool {
    let Some(jobs) = workflow.get("jobs").and_then(Yaml::as_mapping) else {
        return false;
    };
    let mut here = Here {
        repository: repository.to_ascii_lowercase(),
        off: Vec::new(),
    };
    // Each round finds those that need one of the last.
    loop {
        let known = here.off.len();
        for (id, job) in jobs {
            let Some(id) = id.as_str() else { return false };
            if !here.off.contains(&id) && here.is_off(job) {
                here.off.push(id);
            }
        }
        if here.off.len() == known {
            return known > 0 && known == jobs.len();
        }
    }
}

impl Here<'_> {
    fn is_off(&self, job: &Yaml) -> bool {
        let condition = match job.get("if") {
            Some(Yaml::Bool(is)) => return !is,
            Some(Yaml::String(text)) => tokens(text),
            None => Vec::new(),
            Some(_) => return false,
        };
        if self.value(&condition, 0) == Some(false) {
            return true;
        }
        let needs = match job.get("needs") {
            Some(Yaml::String(one)) => vec![one.as_str()],
            Some(Yaml::Sequence(all)) => all.iter().filter_map(Yaml::as_str).collect(),
            _ => Vec::new(),
        };
        let runs_after_all = condition.windows(2).any(
            |pair| matches!(pair, [Name(name), Sign("(")] if AFTER_ALL.contains(&name.as_str())),
        );
        !runs_after_all && needs.iter().any(|one| self.off.contains(one))
    }

    /// None when nobody can tell.
    fn value(&self, tokens: &[Token], deep: usize) -> Option<bool> {
        if deep > DEEP {
            return None;
        }
        // The one that binds less comes first.
        for (joint, decides) in [("||", true), ("&&", false)] {
            let parts = parts(tokens, joint);
            if parts.len() > 1 {
                let values: Vec<_> = parts
                    .iter()
                    .map(|part| self.value(part, deep + 1))
                    .collect();
                let is_open = values.contains(&None);
                return if values.contains(&Some(decides)) {
                    Some(decides)
                } else {
                    (!is_open).then_some(!decides)
                };
            }
        }
        match tokens {
            [Name(name)] if name == "true" || name == "false" => Some(name == "true"),
            [Sign("("), inside @ .., Sign(")")] if is_one(tokens) => self.value(inside, deep + 1),
            [Sign("!"), rest @ ..] if rest.len() == 1 || is_one(rest) => {
                self.value(rest, deep + 1).map(|is| !is)
            }
            [one, Sign(sign @ ("==" | "!=")), other] => {
                let is_same = self.text(one)? == self.text(other)?;
                Some(is_same == (*sign == "=="))
            }
            _ => None,
        }
    }

    fn text(&self, token: &Token) -> Option<String> {
        let name = match token {
            Text(text) => return Some(text.clone()),
            Name(name) => name,
            Sign(_) => return None,
        };
        match name.as_str() {
            "github.repository" => return Some(self.repository.clone()),
            "github.repository_owner" => {
                return Some(self.repository.split('/').next()?.to_string());
            }
            _ => {}
        }
        let (job, what) = name.strip_prefix("needs.")?.split_once('.')?;
        let is_off = self.off.iter().any(|off| off.eq_ignore_ascii_case(job));
        match what {
            "result" if is_off => Some("skipped".into()),
            _ if is_off && what.starts_with("outputs.") => Some(String::new()),
            _ => None,
        }
    }
}

fn tokens(text: &str) -> Vec<Token> {
    let inside = text.trim().strip_prefix("${{");
    read(inside.and_then(|t| t.strip_suffix("}}")).unwrap_or(text))
}

/// What stands between a joint, outside of every bracket.
fn parts<'a>(tokens: &'a [Token], joint: &str) -> Vec<&'a [Token]> {
    let (mut depth, mut from) = (0, 0);
    let mut all = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Sign("(" | "[") => depth += 1,
            Sign(")" | "]") => depth -= 1,
            Sign(sign) if depth == 0 && *sign == joint => {
                all.push(&tokens[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    all.push(&tokens[from..]);
    all
}

/// Whether the first bracket closes with the last one.
fn is_one(tokens: &[Token]) -> bool {
    let mut depth = 0;
    let last = tokens.len().saturating_sub(1);
    tokens.first() == Some(&Sign("("))
        && tokens.iter().enumerate().all(|(at, token)| {
            match token {
                Sign("(") => depth += 1,
                Sign(")") => depth -= 1,
                _ => {}
            }
            (depth > 0) == (at < last)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never(jobs: &str) -> bool {
        let flow = serde_yaml_ng::from_str(&format!("on: push\njobs:\n{jobs}")).unwrap();
        never_runs(&flow, "Acme/Shop")
    }

    #[test]
    fn what_wants_another_repository_never_runs() {
        for (condition, wants) in [
            ("github.repository == 'mira/shop'", true),
            ("github.repository == 'acme/shop'", false),
            ("github.repository != 'acme/shop'", true),
            ("'mira/shop' == github.repository", true),
            ("github.repository_owner == 'mira'", true),
            ("github.repository_owner == 'ACME'", false),
            ("${{ github.repository == 'mira/shop' }}", true),
            // False whatever else holds.
            (
                "github.repository == 'mira/shop' && github.ref == 'refs/heads/main'",
                true,
            ),
            ("always() && (github.repository == 'mira/shop')", true),
            (
                "github.repository == 'mira/shop' || github.ref == 'refs/heads/main'",
                false,
            ),
            (
                "github.repository == 'mira/a' || github.repository == 'mira/b'",
                true,
            ),
            ("!(github.repository == 'acme/shop')", true),
            ("!(github.repository == 'mira/shop')", false),
            // What a merge can make true is never left out.
            (
                "startsWith(github.event.head_commit.message, 'Release')",
                false,
            ),
            ("github.ref == 'refs/heads/next'", false),
            ("contains(github.repository, 'mira')", false),
            ("!github.repository == 'acme/shop'", false),
            ("github.repository == vars.HOME", false),
            ("(github.repository == 'mira/shop') == false", false),
            ("github.repository == 'mira/shop", false),
            ("false", true),
            ("true", false),
        ] {
            let jobs = format!("  a: {{ if: \"{condition}\" }}");
            assert_eq!(never(&jobs), wants, "{condition}");
        }
        assert!(!never("  a: { runs-on: x }"));
        assert!(!never_runs(&Yaml::Null, "acme/shop"));
        let deep = "(".repeat(40) + "github.repository == 'mira/shop'" + &")".repeat(40);
        assert!(!never(&format!("  a: {{ if: \"{deep}\" }}")));
    }

    #[test]
    fn what_needs_one_that_is_off_is_off_too() {
        let first = "  Plan: { if: \"github.repository == 'mira/shop'\" }\n";
        for (second, wants) in [
            ("  b: { needs: Plan }", true),
            ("  b: { needs: [Plan] }", true),
            ("  b: { needs: [Plan], if: \"github.ref == 'x'\" }", true),
            ("  b: { needs: [Plan], if: \"always()\" }", false),
            (
                "  b: { needs: [Plan], if: \"!cancelled() && needs.plan.result == 'success'\" }",
                true,
            ),
            (
                "  b: { needs: [Plan], if: \"always() && needs.plan.outputs.ok == 'true'\" }",
                true,
            ),
            (
                "  b: { needs: [Plan], if: \"always() && needs.plan.result != 'success'\" }",
                false,
            ),
            (
                "  b: { needs: [Plan], if: \"always() && needs.other.result == 'success'\" }",
                false,
            ),
            // One that runs by itself is enough.
            ("  b: { runs-on: x }", false),
        ] {
            assert_eq!(never(&format!("{first}{second}")), wants, "{second}");
        }
    }
}
