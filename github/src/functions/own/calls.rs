//! What each write of the table says to the person, what the look has to find
//! out for it, and how it is carried out.

use std::future::Future;

use iii_sdk::errors::Error;
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::super::attention::{REPLY_ID, ReplyRequest, reply_args};
use super::super::commits::{self, BranchRequest, BranchResponse, CommitRequest, CommitResponse};
use super::super::line::{Said, may_name, may_name_in_commit, short, whole};
use super::super::writes::{
    self, DISABLE_AUTO_ID, DisableAutoRequest, ReadyRequest, ReadyResponse, disable_auto_args,
    whole_commit,
};
use super::super::{OK, TextResponse, actions, expect_ok, issue, pr, send_review};
use super::merging::closing;
use super::workflows::{Acts, Also, Event};
use crate::config::{Config, Landing};
use crate::events::summarize_args;
use crate::gh;
use crate::repo::{Branch, Repo};

/// What one call needs besides its row of the table.
#[derive(Debug, Default)]
pub(super) struct Needs<'a> {
    /// The pull request or issue it is about.
    pub number: Option<u64>,
    pub run: Option<u64>,
    /// It runs that one again.
    pub again: bool,
    /// What a workflow can start with.
    pub acts: Acts<'a>,
    /// The commit a branch starts at, when the call names one.
    pub start: Option<&'a str>,
    /// The branch it commits to.
    pub branch: Option<&'a str>,
    /// It can be the last thing the pull request's auto-merge waits for.
    pub merges: bool,
    /// What a bot that lands pull requests could take for its sign.
    pub bot: Option<ForBot<'a>>,
    /// The new title and the new text of a pull request, by which its merge may
    /// close an issue.
    pub words: Option<[Option<&'a str>; 2]>,
    /// Why a person is asked, wherever it is.
    pub asks: Option<&'static str>,
    /// Why neither of the two takes it: the code, and the words.
    pub refused: Option<(&'static str, &'static str)>,
}

/// The labels in one list of a call.
#[derive(Debug, Clone, Copy)]
pub(super) struct Names<'a>(&'a Option<Vec<String>>);

impl Names<'_> {
    /// gh reads each text as a row of a table: `bug,land` is two labels. To it
    /// letters are the same when any of their forms are, as `ſ` and `s`.
    pub(super) fn has(&self, bot: &Landing) -> bool {
        let label = fold(&bot.label);
        let texts = self.0.iter().flatten();
        let mut names = texts.flat_map(|text| text.split([',', '"', '\n', '\r']));
        names.any(|name| fold(name) == label)
    }
}

fn fold(name: &str) -> String {
    name.trim().to_uppercase().to_lowercase()
}

impl ForBot<'_> {
    /// Whether one of `bots`, which land there, takes it for its sign. `on`: the
    /// labels of the pull request. Without the two it may not be known.
    pub(super) fn tells(&self, bots: Option<&[Landing]>, on: Option<&[String]>) -> Option<bool> {
        if matches!(self, Self::Words) && on.is_some_and(<[String]>::is_empty) {
            return Some(false);
        }
        let bots = bots?;
        match self {
            _ if bots.is_empty() => Some(false),
            Self::Text => Some(true),
            Self::Labels(names) => {
                let has = |bot: &Landing| names.iter().any(|name| name.has(bot));
                Some(bots.iter().any(has))
            }
            Self::Words => on.map(|on| {
                let is_on = |bot: &Landing| on.iter().any(|name| fold(name) == fold(&bot.label));
                bots.iter().any(is_on)
            }),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ForBot<'a> {
    /// A text on the pull request, or where it goes.
    Text,
    /// Labels that are put on, and those that are taken off.
    Labels([Names<'a>; 2]),
    /// A new title or a new text. While its label is on, the bot merges with what
    /// they say by then, and nobody looks at that again.
    Words,
}

pub(super) trait Write: DeserializeOwned + JsonSchema + Send + Sync + 'static {
    const ID: &'static str;
    type Done: Serialize + JsonSchema + Send + 'static;

    fn repo(&mut self) -> &mut Repo;
    fn says(&self) -> Said;
    fn needs(&self) -> Needs<'_>;
    /// Whether a text of it may tell somebody by their name.
    fn may_name(&self) -> bool {
        self.says().texts.iter().any(|(_, text)| may_name(text))
    }
    /// A new branch starts at the commit that was looked at, and not at what its
    /// name means by then.
    fn start_at(&mut self, _commit: &str) {}
    /// What `github::on-called` hears of it.
    fn about(&self) -> String;
    fn carry_out(
        &self,
        id: &'static str,
        cfg: &Config,
    ) -> impl Future<Output = Result<Self::Done, Error>> + Send;
}

/// Those that are one run of gh.
macro_rules! by_gh {
    ($($request:ty, $id:expr, $args:path, $says:expr, $needs:expr;)*) => {$(
        impl Write for $request {
            const ID: &'static str = $id;
            type Done = TextResponse;

            fn repo(&mut self) -> &mut Repo {
                &mut self.repo
            }
            fn says(&self) -> Said {
                let says: fn(&$request) -> Said = $says;
                says(self)
            }
            fn needs(&self) -> Needs<'_> {
                let needs: fn(&$request) -> Needs<'_> = $needs;
                needs(self)
            }
            fn about(&self) -> String {
                summarize_args(&$args(self))
            }
            async fn carry_out(&self, id: &'static str, cfg: &Config) -> Result<TextResponse, Error> {
                let out = gh::run(cfg, &$args(self), None, None).await.map_err(Error::from)?;
                expect_ok(id, out, OK).map(|out| TextResponse::of(&out))
            }
        }
    )*};
}

fn inside(repo: &Repo) -> String {
    format!(" in {}", whole(repo.as_str()))
}

/// `events`: what GitHub tells the workflows of it.
fn about(number: u64, events: &'static [Event]) -> Needs<'static> {
    Needs {
        number: Some(number),
        acts: acts(events),
        ..Needs::default()
    }
}

fn acts(events: &'static [Event]) -> Acts<'static> {
    Acts {
        events,
        ..Acts::default()
    }
}

/// GitHub takes the workflows for some of them from the pull request itself.
/// `onto`: the branch it is to go into.
fn about_pull<'a>(number: u64, events: &'static [Event], onto: Option<&'a str>) -> Needs<'a> {
    let mut needs: Needs<'a> = about(number, events);
    needs.acts.also = Some(Also::Pull(onto));
    needs
}
const COMMENT: &[Event] = &[("issue_comment", &[])];
const ISSUE: &[Event] = &[("issues", &[])];
const ISSUE_AND_COMMENT: &[Event] = &[("issues", &[]), ("issue_comment", &[])];
const REVIEW: &[Event] = &[("pull_request_review", &[])];
/// On a line, which GitHub makes a review of its own.
const REVIEW_AND_REMARKS: &[Event] = &[
    ("pull_request_review", &[]),
    ("pull_request_review_comment", &[]),
];
const EDIT: &[Event] = &[
    ("pull_request", &["edited"]),
    ("pull_request_target", &["edited"]),
];
const PEOPLE_AND_ALL: &[&str] = &[
    "edited",
    "assigned",
    "unassigned",
    "milestoned",
    "demilestoned",
];
/// Of an issue, or of a pull request.
const EDIT_OF_EITHER: &[Event] = &[
    ("issues", &[]),
    ("pull_request", PEOPLE_AND_ALL),
    ("pull_request_target", PEOPLE_AND_ALL),
];
const AUTO_MERGE_OFF: &[Event] = &[
    ("pull_request", &["auto_merge_disabled"]),
    ("pull_request_target", &["auto_merge_disabled"]),
];
const RUN_ENDS: &[Event] = &[("workflow_run", &[])];

const PR_LABELS: (&str, &str) = (
    "labels_apart",
    "Labels have a function of their own here: github::pr::label.",
);
const ISSUE_LABELS: (&str, &str) = (
    "labels_apart",
    "Labels have a function of their own here: github::issue::label.",
);
const NO_WHOLE_COMMIT: (&str, &str) = (
    "invalid_commit",
    "`head_sha` takes the whole id of a commit, 40 or 64 hexadecimal characters.",
);
const NO_COMMIT: (&str, &str) = (
    "no_commit",
    "An approval has to name the commit that was read, as commit_sha.",
);

fn some(list: &Option<Vec<String>>) -> bool {
    list.as_ref().is_some_and(|list| !list.is_empty())
}

/// `, adding the label "bug", "p1"`: nothing for an empty list.
fn list(what: &str, names: &Option<Vec<String>>) -> String {
    match names.as_deref().unwrap_or_default() {
        [] => String::new(),
        names => {
            let names: Vec<String> = names.iter().map(|name| whole(name)).collect();
            format!(", {what} {}", names.join(", "))
        }
    }
}

fn text(text: &str) -> Vec<(&'static str, String)> {
    vec![("", text.to_string())]
}

fn optional(given: &Option<String>) -> Vec<(&'static str, String)> {
    given.as_deref().map(text).unwrap_or_default()
}

/// The new title and the new text of an edit.
fn changed(title: &Option<String>, body: &Option<String>) -> Vec<(&'static str, String)> {
    let new = [("new title ", title), ("new text ", body)];
    let new = new
        .into_iter()
        .filter_map(|(what, text)| Some((what, text.clone()?)));
    new.collect()
}

fn words<'a>(title: &'a Option<String>, body: &'a Option<String>) -> [Option<&'a str>; 2] {
    [title.as_deref(), body.as_deref()]
}

fn for_words(title: &Option<String>, body: &Option<String>) -> Option<ForBot<'static>> {
    (title.is_some() || body.is_some()).then_some(ForBot::Words)
}

/// An empty text is not seen on the line, and takes away the one there is.
fn emptied(body: &Option<String>) -> &'static str {
    match body {
        Some(body) if body.trim().is_empty() => ", and takes its text away",
        _ => "",
    }
}

fn labelled(what: &str, number: u64, repo: &Repo, lists: [&Option<Vec<String>>; 2]) -> Said {
    Said {
        does: format!("change the labels of {what} #{number}"),
        how: inside(repo) + &list("adding", lists[0]) + &list("removing", lists[1]),
        ..Said::default()
    }
}

const ASSIGNS: &str = "it assigns somebody, or takes them off, and they are told";
const TELLS: &str = "it asks somebody for a review, and they are told";
/// GitHub also asks the owners of the code for a review once it is out of draft.
const TURNED: &[&str] = &["ready_for_review", "converted_to_draft", "review_requested"];
const READY: &[Event] = &[("pull_request", TURNED), ("pull_request_target", TURNED)];

by_gh! {
    pr::EditRequest, pr::EDIT_ID, pr::edit_args,
    |r| Said {
        does: format!("change pull request #{}", r.number),
        how: inside(&r.repo)
            + &r.base.iter().map(|b| format!(", to go into {}", whole(b))).collect::<String>()
            + emptied(&r.body)
            + closing::says(&r.repo, words(&r.title, &r.body)),
        texts: changed(&r.title, &r.body),
        ..Said::default()
    },
    |r| Needs {
        refused: (some(&r.add_labels) || some(&r.remove_labels)).then_some(PR_LABELS),
        words: (r.title.is_some() || r.body.is_some()).then(|| words(&r.title, &r.body)),
        merges: true,
        // One that waits for the bot would be landed there, with the same commit.
        bot: match r.base {
            Some(_) => Some(ForBot::Text),
            None => for_words(&r.title, &r.body),
        },
        ..about_pull(r.number, EDIT, r.base.as_deref())
    };

    pr::LabelRequest, pr::LABEL_ID, pr::label_args,
    |r| labelled("pull request", r.number, &r.repo, [&r.add_labels, &r.remove_labels]),
    |r| Needs {
        acts: Acts { labels: true, also: Some(Also::Pull(None)), ..Acts::default() },
        merges: true,
        bot: Some(ForBot::Labels([Names(&r.add_labels), Names(&r.remove_labels)])),
        ..about(r.number, &[])
    };

    pr::CommentRequest, pr::COMMENT_ID, pr::comment_args,
    |r| Said {
        does: format!("comment on pull request #{}", r.number),
        how: inside(&r.repo),
        texts: text(&r.body),
        ..Said::default()
    },
    |r| Needs { bot: Some(ForBot::Text), ..about(r.number, COMMENT) };

    ReplyRequest, REPLY_ID, reply_args,
    |r| Said {
        does: format!("answer comment {} on pull request #{}", r.comment_id, r.number),
        how: inside(&r.repo),
        texts: text(&r.body),
        ..Said::default()
    },
    |r| Needs { bot: Some(ForBot::Text), ..about_pull(r.number, REVIEW_AND_REMARKS, None) };

    DisableAutoRequest, DISABLE_AUTO_ID, disable_auto_args,
    |r| Said {
        does: format!("stop the auto-merge of pull request #{}", r.number),
        how: inside(&r.repo),
        ..Said::default()
    },
    |r| about_pull(r.number, AUTO_MERGE_OFF, None);

    issue::CreateRequest, issue::CREATE_ID, issue::create_args,
    |r| Said {
        does: "create an issue".into(),
        how: inside(&r.repo) + &list("labelled", &r.labels) + &list("assigning", &r.assignees),
        texts: vec![("", r.title.clone()), ("", r.body.clone())],
        ..Said::default()
    },
    |r| Needs {
        acts: Acts { labels: some(&r.labels), ..acts(ISSUE) },
        asks: some(&r.assignees).then_some(ASSIGNS),
        ..Needs::default()
    };

    issue::EditRequest, issue::EDIT_ID, issue::edit_args,
    |r| Said {
        // gh takes both here, and has no other way to a pull request's people.
        does: format!("change issue or pull request #{}", r.number),
        how: inside(&r.repo)
            + &list("assigning", &r.add_assignees)
            + &list("no longer assigning", &r.remove_assignees)
            + &r.milestone.iter().map(|m| format!(", into milestone {}", whole(m))).collect::<String>()
            + if r.remove_milestone == Some(true) { ", out of its milestone" } else { "" }
            + emptied(&r.body)
            + closing::says(&r.repo, words(&r.title, &r.body)),
        texts: changed(&r.title, &r.body),
        ..Said::default()
    },
    |r| Needs {
        refused: (some(&r.add_labels) || some(&r.remove_labels)).then_some(ISSUE_LABELS),
        words: (r.title.is_some() || r.body.is_some()).then(|| words(&r.title, &r.body)),
        merges: true,
        asks: (some(&r.add_assignees) || some(&r.remove_assignees)).then_some(ASSIGNS),
        bot: for_words(&r.title, &r.body),
        ..about_pull(r.number, EDIT_OF_EITHER, None)
    };

    issue::LabelRequest, issue::LABEL_ID, issue::label_args,
    |r| labelled("issue", r.number, &r.repo, [&r.add_labels, &r.remove_labels]),
    |r| Needs {
        acts: Acts { labels: true, ..Acts::default() },
        ..about(r.number, &[])
    };

    issue::CommentRequest, issue::COMMENT_ID, issue::comment_args,
    |r| Said {
        does: format!("comment on issue #{}", r.number),
        how: inside(&r.repo),
        texts: text(&r.body),
        ..Said::default()
    },
    |r| about(r.number, COMMENT);

    issue::CloseRequest, issue::CLOSE_ID, issue::close_args,
    |r| Said {
        does: format!("close issue #{}", r.number),
        how: inside(&r.repo) + match r.reason {
            Some(issue::CloseReason::Completed) => " as completed",
            Some(issue::CloseReason::NotPlanned) => " as not planned",
            None => "",
        },
        texts: optional(&r.comment),
        ..Said::default()
    },
    |r| about(r.number, if r.comment.is_some() { ISSUE_AND_COMMENT } else { ISSUE });

    issue::ReopenRequest, issue::REOPEN_ID, issue::reopen_args,
    |r| Said {
        does: format!("reopen issue #{}", r.number),
        how: inside(&r.repo),
        texts: optional(&r.comment),
        ..Said::default()
    },
    |r| about(r.number, if r.comment.is_some() { ISSUE_AND_COMMENT } else { ISSUE });

    actions::RunRerunRequest, actions::RUN_RERUN_ID, actions::run_rerun_args,
    |r| Said {
        does: format!("rerun workflow run {}", r.run_id),
        how: inside(&r.repo)
            + if r.failed == Some(true) { ", its failed jobs only" } else { "" },
        ..Said::default()
    },
    |r| Needs {
        run: Some(r.run_id),
        again: true,
        // A label may have started it.
        acts: Acts { labels: true, also: Some(Also::Run), ..acts(RUN_ENDS) },
        ..Needs::default()
    };

    actions::RunCancelRequest, actions::RUN_CANCEL_ID, actions::run_cancel_args,
    |r| Said {
        does: format!("cancel workflow run {}", r.run_id),
        how: inside(&r.repo),
        ..Said::default()
    },
    |r| Needs { run: Some(r.run_id), acts: acts(RUN_ENDS), ..Needs::default() };
}

impl Write for pr::ReviewRequest {
    const ID: &'static str = pr::REVIEW_ID;
    type Done = TextResponse;

    fn repo(&mut self) -> &mut Repo {
        &mut self.repo
    }
    fn says(&self) -> Said {
        let what = match self.event {
            pr::ReviewEvent::Approve => "approve",
            pr::ReviewEvent::RequestChanges => "request changes on",
            pr::ReviewEvent::Comment => "review, without a verdict,",
        };
        let comments = self.comments.as_deref().unwrap_or_default();
        let at = self.commit_sha.iter();
        let mut how = inside(&self.repo);
        how.extend(at.map(|sha| format!(", at {}", short(sha))));
        if !comments.is_empty() {
            let many = if comments.len() == 1 { "" } else { "s" };
            how.push_str(&format!(", {} comment{many}", comments.len()));
        }
        let mut texts = optional(&self.body);
        texts.extend(comments.iter().map(|c| ("", c.body.clone())));
        Said {
            does: format!("{what} pull request #{}", self.number),
            how,
            texts,
            ..Said::default()
        }
    }
    fn needs(&self) -> Needs<'_> {
        let is_yes = matches!(self.event, pr::ReviewEvent::Approve);
        let events = match self.comments.as_deref() {
            None | Some([]) => REVIEW,
            Some(_) => REVIEW_AND_REMARKS,
        };
        Needs {
            merges: is_yes,
            // Or it approves whatever is newest once a person said yes.
            refused: (is_yes && self.commit_sha.is_none()).then_some(NO_COMMIT),
            bot: Some(ForBot::Text),
            ..about_pull(self.number, events, None)
        }
    }
    fn about(&self) -> String {
        super::super::review_summary(self)
    }
    async fn carry_out(&self, id: &'static str, cfg: &Config) -> Result<TextResponse, Error> {
        send_review(id, cfg, self).await
    }
}

impl BranchRequest {
    /// As the write reads it: a commit, or else a branch.
    fn starts_at(&self) -> Option<&str> {
        let from = self.from.as_ref().map(Branch::as_str);
        from.filter(|from| whole_commit("from", Some(from)).is_ok())
    }
}

impl Write for BranchRequest {
    const ID: &'static str = commits::BRANCH_ID;
    type Done = BranchResponse;

    fn repo(&mut self) -> &mut Repo {
        &mut self.repo
    }
    fn says(&self) -> Said {
        let from = match &self.from {
            Some(from) => format!(" from {}", whole(from.as_str())),
            None => " from its default branch".into(),
        };
        Said {
            does: format!("create branch {}", whole(self.branch.as_str())),
            how: inside(&self.repo) + &from,
            stranger: self.starts_at().is_some(),
            ..Said::default()
        }
    }
    fn needs(&self) -> Needs<'_> {
        let from = self.from.as_ref().map(Branch::as_str);
        let start = self.starts_at();
        Needs {
            start,
            acts: Acts {
                pushes: Some(self.branch.as_str()),
                also: from.map(|from| match start {
                    Some(commit) => Also::Start(commit),
                    None => Also::StartOf(from),
                }),
                ..acts(&[("create", &[])])
            },
            ..Needs::default()
        }
    }
    fn start_at(&mut self, commit: &str) {
        if let Ok(commit) = commit.parse() {
            self.from = Some(commit);
        }
    }
    fn about(&self) -> String {
        BranchRequest::about(self)
    }
    async fn carry_out(&self, _: &'static str, cfg: &Config) -> Result<BranchResponse, Error> {
        commits::branch(cfg, self).await
    }
}

impl Write for ReadyRequest {
    const ID: &'static str = writes::READY_ID;
    type Done = ReadyResponse;

    fn repo(&mut self) -> &mut Repo {
        &mut self.repo
    }
    fn says(&self) -> Said {
        let does = if self.undo == Some(true) {
            "make a draft again of"
        } else {
            "end the draft of"
        };
        Said {
            does: format!("{does} pull request #{}", self.number),
            how: inside(&self.repo) + &list("asking for a review:", &self.reviewers),
            ..Said::default()
        }
    }
    fn needs(&self) -> Needs<'_> {
        Needs {
            merges: true,
            bot: Some(ForBot::Text),
            asks: some(&self.reviewers).then_some(TELLS),
            ..about_pull(self.number, READY, None)
        }
    }
    fn about(&self) -> String {
        ReadyRequest::about(self)
    }
    async fn carry_out(&self, _: &'static str, cfg: &Config) -> Result<ReadyResponse, Error> {
        writes::ready(cfg, self).await
    }
}

/// Where GitHub keeps what it runs by itself.
fn is_github(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or_default();
    first.eq_ignore_ascii_case(".github")
}

impl CommitRequest {
    fn paths(&self) -> impl Iterator<Item = (&'static str, &String)> {
        let written = self.files.iter().map(|file| ("writing ", &file.path));
        written.chain(self.delete.iter().map(|path| ("deleting ", path)))
    }
}

impl Write for CommitRequest {
    const ID: &'static str = commits::COMMIT_ID;
    type Done = CommitResponse;

    fn repo(&mut self) -> &mut Repo {
        &mut self.repo
    }
    fn says(&self) -> Said {
        let (theirs, others): (Vec<_>, Vec<_>) =
            self.paths().partition(|(_, path)| is_github(path));
        let mut how = format!("{} after {}", inside(&self.repo), short(&self.head_sha));
        for (what, path) in &theirs {
            how.push_str(&format!(", {what}{}", whole(path)));
        }
        if !theirs.is_empty() {
            how.push_str(", which GitHub may run with the repository's secrets");
        }
        Said {
            does: format!("commit to branch {}", whole(self.branch.as_str())),
            how,
            texts: text(&self.message),
            more: others
                .into_iter()
                .map(|(what, p)| (what, p.clone()))
                .collect(),
            ..Said::default()
        }
    }
    fn needs(&self) -> Needs<'_> {
        let is_theirs = self.paths().any(|(_, path)| is_github(path));
        Needs {
            branch: Some(self.branch.as_str()),
            // What is under .github says so by itself.
            acts: Acts {
                pushes: (!is_theirs).then_some(self.branch.as_str()),
                message: Some(&self.message),
                also: Some(Also::Commit(&self.head_sha)),
                ..Acts::default()
            },
            // It is asked about by that id, so it has to be one.
            refused: whole_commit("head_sha", Some(&self.head_sha))
                .is_err()
                .then_some(NO_WHOLE_COMMIT),
            asks: is_theirs.then_some(
                "it changes .github, which GitHub may run with the repository's secrets",
            ),
            ..Needs::default()
        }
    }
    fn may_name(&self) -> bool {
        may_name_in_commit(&self.message)
    }
    fn about(&self) -> String {
        CommitRequest::about(self)
    }
    async fn carry_out(&self, _: &'static str, cfg: &Config) -> Result<CommitResponse, Error> {
        commits::commit(cfg, self).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_words_are_a_sign_while_the_label_is_on() {
        let bots = [Landing {
            repository: "acme/shop".into(),
            label: "Ship".into(),
            comment: "{head}".into(),
        }];
        let tells = |bots: Option<&[Landing]>, on: Option<&[&str]>| {
            let on = on.map(|on| on.iter().map(|name| name.to_string()).collect::<Vec<_>>());
            ForBot::Words.tells(bots, on.as_deref())
        };
        let there = Some(&bots[..]);
        assert_eq!(tells(there, Some(&["bug", "SHIP"])), Some(true));
        assert_eq!(tells(there, Some(&["shipped", "bug,ship"])), Some(false));
        assert_eq!(tells(there, Some(&[])), Some(false));
        assert_eq!(tells(there, None), None);
        assert_eq!(tells(Some(&[]), None), Some(false));
        // The lists can't be read: without any label it is no sign of anybody's.
        assert_eq!(tells(None, Some(&["bug"])), None);
        assert_eq!(tells(None, Some(&[])), Some(false));
        assert_eq!(ForBot::Text.tells(None, Some(&[])), None);
    }

    /// As gh compares them, which takes its label for any of these.
    #[test]
    fn a_label_is_the_same_in_other_letters() {
        let has = |label: &str, given: &str| {
            let bot = Landing {
                repository: "acme/shop".into(),
                label: label.into(),
                comment: "{head}".into(),
            };
            Names(&Some(vec![given.into()])).has(&bot)
        };
        for (label, given) in [
            ("ship", "ship"),
            ("ship", "SHIP"),
            ("ship", "\u{17f}hip"),
            ("\u{17f}hip", "ship"),
            ("ok", "o\u{212a}"),
            ("ship", "bug, ship"),
            ("ship", "\"ship\""),
        ] {
            assert!(has(label, given), "{label} {given}");
        }
        for (label, given) in [("ship", "shipped"), ("ship", "relationship"), ("ship", "")] {
            assert!(!has(label, given), "{label} {given}");
        }
    }
}
