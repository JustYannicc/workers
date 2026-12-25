//! The words nobody typed: the commit message, the pull request's title and
//! text, and a branch's name.
//!
//! The shared `writing` worker writes them where it runs. Without it
//! `shell::scm::commit-message` writes the commit message, and a pull request
//! gets the subjects of its commits.

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use iii_sdk::errors::Error;
use serde_json::{Value, json};

use super::address::clean;
use super::changes::File;
use super::checkout::{Checkout, Place};
use super::git::git;
use super::scratch::Scratch;
use super::workers::{Workers, is_missing, words};
use crate::config::CommitMessagesConfig;
use crate::functions::scm::{
    CommitMessageRequest, Router, cap_changes, clean_message, commit_message, user_text,
};

const DRAFT_FN_ID: &str = "writing::draft";
/// `writing` ends by itself within 105 seconds.
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_TEMPLATE: u64 = 32 * 1024;

const COMMIT_RULES: &str = "Write a git commit message for the change.
First line: an imperative summary of at most 72 characters.
If the change needs explaining, add a blank line and a short body wrapped at 72 characters that says what changed and why.
Match the style of the repository's recent subjects when they are given.";
const PULL_REQUEST_RULES: &str = "Write the title and the description of a pull request for the commits and the change.
First line: the title alone, at most 72 characters, without Markdown. Match the style of the commits' subjects.
Then a blank line and the description in Markdown: what changes for the people who use it and why, and how it was tested as far as the material says so. Claim nothing that the material doesn't say.
When the repository's template is given, keep its headings and fill it in.";

/// What is being published, as text for a writer.
pub(super) struct Material {
    /// The change that is about to be committed.
    pub change: String,
    /// Everything the pull request would bring.
    pub whole: String,
    pub recent_subjects: Vec<String>,
    /// The messages of the commits it already has, oldest first.
    pub commits: Vec<String>,
    template: Option<String>,
}

impl Material {
    /// `files` are the ones to commit. What one of them holds that looks like
    /// a secret goes to no model, whatever the person allowed.
    pub async fn read(
        checkout: &Checkout,
        place: &Place,
        files: &[&File],
        whole: bool,
    ) -> Result<Self, String> {
        let shown: Vec<&File> = files
            .iter()
            .copied()
            .filter(|file| file.is_plain())
            .collect();
        let index = Scratch::new(&checkout.git_dir, "index");
        let git_with = |args: &[&str]| git(args).env("GIT_INDEX_FILE", index.path());
        let since = match &place.head {
            Some(head) => {
                checkout.git.read(git_with(&["read-tree", head])).await?;
                head.clone()
            }
            None => checkout.empty_tree().await?,
        };
        if !shown.is_empty() {
            let add = git_with(&["add", "--all"]).files(shown.iter().map(|file| &file.raw[..]));
            checkout.git.read(add).await?;
        }
        let diff = |since: String| {
            git_with(&[
                "diff",
                "--cached",
                "--stat=100",
                "--patch",
                "--find-renames",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                &since,
                "--",
            ])
            .only_start()
        };
        let mut change = checkout.git.read(diff(since.clone())).await?.text();
        let kept_back: Vec<&str> = files
            .iter()
            .filter(|file| !file.is_plain())
            .map(|file| file.name.as_str())
            .collect();
        let kept_back = match kept_back.as_slice() {
            [] => String::new(),
            names => format!("\nAlso changed, not shown here: {}\n", names.join(", ")),
        };
        change.push_str(&kept_back);
        let recent_subjects = match &place.head {
            Some(head) => log(checkout, &["--max-count=10", "--format=%s", head, "--"]).await?,
            None => Vec::new(),
        };
        let mut material = Self {
            change,
            whole: String::new(),
            recent_subjects,
            commits: Vec::new(),
            template: None,
        };
        if let (true, Some(head), Some(base)) = (whole, &place.head, place.base_commit()) {
            let start = checkout
                .git
                .value(&["merge-base", base, head])
                .await?
                .unwrap_or(since);
            material.whole = checkout.git.read(diff(start.clone())).await?.text();
            material.whole.push_str(&kept_back);
            let not = format!("^{start}");
            material.commits = log(
                checkout,
                &[
                    "--reverse",
                    "--max-count=50",
                    "--format=%B",
                    head,
                    &not,
                    "--",
                ],
            )
            .await?;
            let top = checkout.top.clone();
            material.template = tokio::task::spawn_blocking(move || template(&top))
                .await
                .unwrap_or_default();
        }
        Ok(material)
    }
}

async fn log(checkout: &Checkout, args: &[&str]) -> Result<Vec<String>, String> {
    let mut all = vec!["log", "-z"];
    all.extend(args);
    let list = checkout.git.read(git(&all)).await?.text();
    Ok(list
        .split('\0')
        .map(|entry| entry.trim().to_string())
        .filter(|entry| !entry.is_empty())
        .collect())
}

/// The repository's template for a pull request, where the hosts look for it.
fn template(top: &Path) -> Option<String> {
    [".github", "", "docs", ".gitlab/merge_request_templates"]
        .iter()
        .find_map(|folder| {
            // Not through a link, which could lead out of the checkout.
            let folder_at = top.join(folder);
            let entry = std::fs::symlink_metadata(&folder_at)
                .is_ok_and(|meta| meta.is_dir())
                .then(|| std::fs::read_dir(&folder_at))?
                .ok()?
                .flatten()
                .find(|entry| {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    let wanted = if folder.starts_with(".gitlab") {
                        "default.md"
                    } else {
                        "pull_request_template.md"
                    };
                    name == wanted
                        && entry
                            .metadata()
                            .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_TEMPLATE)
                })?;
            let text = std::fs::read_to_string(entry.path()).ok()?;
            (!text.trim().is_empty()).then_some(text)
        })
}

pub(super) struct Writer<'a> {
    pub workers: &'a dyn Workers,
    pub settings: &'a CommitMessagesConfig,
    pub fallback_model: Option<String>,
    /// The repository, such as `owner/name`: a person can have rules for it.
    pub repository: Option<String>,
}

impl Writer<'_> {
    pub async fn commit_message(&self, material: &Material) -> Result<String, String> {
        // A model set for commit messages is the person's choice.
        if self.settings.model_id().is_none() {
            let text = user_text(&material.recent_subjects, &material.change);
            if let Some(message) = self.draft("commit", COMMIT_RULES, text).await? {
                return Ok(message);
            }
        }
        let request = CommitMessageRequest {
            changes: material.change.clone(),
            recent_subjects: Some(material.recent_subjects.clone()),
            fallback_model: self.fallback_model.clone(),
        };
        let router = AsRouter(self.workers);
        commit_message(self.settings, &router, request, crate::jobs::now_ms())
            .await
            .map(|written| written.message)
            .map_err(|error| clean(&words(&error)))
    }

    /// The title and the text. `message` is the commit that is about to come.
    pub async fn pull_request(
        &self,
        material: &Material,
        message: Option<&str>,
    ) -> Result<(String, String), String> {
        let commits: Vec<&str> = material
            .commits
            .iter()
            .map(String::as_str)
            .chain(message)
            .collect();
        let mut text = String::from("The commits, oldest first:\n");
        for commit in &commits {
            text.push_str(&format!("\n{commit}\n"));
        }
        if let Some(template) = &material.template {
            text.push_str(&format!("\nThe repository's template:\n{template}\n"));
        }
        text.push_str(&format!("\nThe change:\n{}", material.whole));
        let written = self
            .draft("pull-request", PULL_REQUEST_RULES, cap_changes(&text))
            .await?;
        match written {
            Some(written) => match title_and_text(&written) {
                (title, _) if title.is_empty() => {
                    Err("the writing worker gave no title".to_string())
                }
                both => Ok(both),
            },
            None => Ok(from_commits(&commits, material.template.as_deref())),
        }
    }

    /// `None` when no `writing` worker runs.
    async fn draft(&self, kind: &str, rules: &str, text: String) -> Result<Option<String>, String> {
        let own = match kind {
            "commit" => self.settings.instructions.trim(),
            _ => "",
        };
        let mut payload = json!({
            "kind": kind,
            "text": text,
            "instructions": format!("{rules}\n{own}").trim(),
        });
        if let Some(repository) = &self.repository {
            payload["scope"] = json!([format!("repo:{repository}")]);
        }
        let answer = match self.workers.call(DRAFT_FN_ID, payload, WRITE_TIMEOUT).await {
            Ok(answer) => answer,
            Err(error) if is_missing(&error) => return Ok(None),
            // Never its message, which can quote the change.
            Err(Error::Remote { code, .. }) => {
                return Err(format!("the writing worker couldn't write it ({code})"));
            }
            Err(Error::Timeout) => return Err("the writing worker took too long".to_string()),
            Err(_) => return Err("the writing worker couldn't be reached".to_string()),
        };
        match clean_message(answer["text"].as_str().unwrap_or_default()) {
            text if text.is_empty() => Err("the writing worker gave no text".to_string()),
            text => Ok(Some(text)),
        }
    }
}

/// The other half of `shell::scm::commit-message`, over the same seam.
struct AsRouter<'a>(&'a dyn Workers);

#[async_trait]
impl Router for AsRouter<'_> {
    async fn complete(&self, payload: Value) -> Result<Value, Error> {
        self.0
            .call("router::complete", payload, WRITE_TIMEOUT)
            .await
    }
}

fn title_and_text(written: &str) -> (String, String) {
    let (title, text) = written.split_once('\n').unwrap_or((written, ""));
    let title = title.trim().trim_start_matches('#').trim();
    (title.to_string(), text.trim().to_string())
}

/// Without a writer: the newest commit's subject, what the commits say, and
/// the repository's template for the person to fill in.
pub(super) fn from_commits(commits: &[&str], template: Option<&str>) -> (String, String) {
    let title = commits
        .last()
        .map(|commit| subject(commit))
        .unwrap_or_default();
    let said = match commits {
        [one] => one
            .split_once('\n')
            .map_or("", |(_, body)| body)
            .trim()
            .to_string(),
        many => {
            let subjects: Vec<String> = many
                .iter()
                .map(|commit| format!("- {}", subject(commit)))
                .collect();
            subjects.join("\n")
        }
    };
    let parts = [said.as_str(), template.unwrap_or_default().trim()];
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    (title, parts.join("\n\n"))
}

pub(super) fn subject(message: &str) -> String {
    let first = message.trim().lines().next().unwrap_or_default();
    first.trim().to_string()
}

/// A branch's name from a commit's subject, such as `fix/the-cart-is-empty`
/// from `fix(shop): the cart is empty`.
pub(super) fn branch_name(subject: &str) -> String {
    const LONGEST: usize = 48;
    let (kind, rest) = match subject.split_once(':') {
        Some((kind, rest)) if !kind.contains(' ') && !rest.trim().is_empty() => {
            (dashed(kind.split(['(', '!']).next().unwrap_or(kind)), rest)
        }
        _ => (String::new(), subject),
    };
    let mut name = dashed(rest);
    if name.len() > LONGEST {
        name.truncate(LONGEST);
        // Not in the middle of a word.
        name.truncate(name.rfind('-').unwrap_or(LONGEST));
    }
    match (kind.is_empty(), name.is_empty()) {
        (_, true) => "changes".to_string(),
        (true, false) => name,
        (false, false) => format!("{kind}/{name}"),
    }
}

/// Lower case ASCII letters and digits, everything between them one `-`.
fn dashed(text: &str) -> String {
    let parts: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    parts.join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_named_after_the_subject() {
        for (subject, name) in [
            ("fix(shop): the cart is empty", "fix/the-cart-is-empty"),
            ("feat!: Totals, with tax", "feat/totals-with-tax"),
            ("Update the README.md", "update-the-readme-md"),
            (
                "Note: this is no kind of commit",
                "note/this-is-no-kind-of-commit",
            ),
            ("--force", "force"),
            ("größe", "gr-e"),
            ("修正", "changes"),
            ("", "changes"),
        ] {
            assert_eq!(branch_name(subject), name);
        }
        let long = branch_name(&"word ".repeat(40));
        assert!(long.len() <= 48 && long.ends_with("word"), "{long}");
    }

    #[test]
    fn a_draft_is_read_as_title_and_text() {
        assert_eq!(
            title_and_text("# Totals with tax\n\n## Summary\nThey are right now."),
            (
                "Totals with tax".to_string(),
                "## Summary\nThey are right now.".to_string()
            )
        );
        assert_eq!(
            title_and_text("Only a title"),
            ("Only a title".into(), "".into())
        );
    }

    #[test]
    fn without_a_writer_the_commits_speak() {
        assert_eq!(
            from_commits(&["fix: a\n\nBecause b."], Some("## Tested\n")),
            ("fix: a".to_string(), "Because b.\n\n## Tested".to_string())
        );
        assert_eq!(
            from_commits(&["feat: a\n\nlong", "fix: b"], None),
            ("fix: b".to_string(), "- feat: a\n- fix: b".to_string())
        );
    }
}
