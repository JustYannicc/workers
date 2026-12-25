//! What `shell::scm::next`, `publish` and `publish-status` take and answer.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::fs::FsScope;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct NextRequest {
    /// Any folder in the checkout.
    pub path: String,
    /// Internal harness filesystem scope; omitted from published schema.
    #[serde(default)]
    #[schemars(skip)]
    pub fs_scope: Option<FsScope>,
}

// Plain comments on the variants keep the published schema a flat `enum`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Next {
    CommitPushOpen,
    CommitPush,
    // There is nowhere to push to.
    Commit,
    PushOpen,
    Push,
    Open,
    Pull,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopCode {
    DefaultBranch,
    SensitiveFiles,
    NewAddress,
    OthersCommits,
    UnexpectedFiles,
    Diverged,
    Detached,
    NoRemote,
    NothingToDo,
    MergeRunning,
    BranchExists,
    ChangedMeanwhile,
    HookFailed,
    PushFailed,
    OpenFailed,
    CommitFailed,
}

/// The stops a person can say yes to. `diverged` is none of them: nothing is
/// ever pushed by force.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Allow {
    DefaultBranch,
    SensitiveFiles,
    NewAddress,
    OthersCommits,
    UnexpectedFiles,
}

/// Why it stops here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Stop {
    pub code: StopCode,
    /// One plain sentence that names what it is about.
    pub message: String,
    /// The files it is about, root-relative.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The address it is about, never with a sign-in in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The names of the people it is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    /// The last lines a hook printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

impl Stop {
    pub fn new(code: StopCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            files: Vec::new(),
            address: None,
            people: Vec::new(),
            output: None,
        }
    }
}

/// Where a push goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RemoteInfo {
    /// The remote's name in this clone, such as `origin`.
    pub name: String,
    /// Its push address, never with a user name, password or token in it.
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The repository on that host, such as `owner/name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// Where a pull request goes: for a fork, the original.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpensInto {
    /// The repository on its host, such as `owner/name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Left out when it isn't known here: the default branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Changes {
    /// How many files changed.
    pub count: usize,
    /// Their names, root-relative; the first 200.
    pub files: Vec<String>,
    pub added: u64,
    pub removed: u64,
    /// Names exactly this state: branch, commit and changed files. Pass it
    /// back as `seen.fingerprint`.
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PullRequest {
    pub number: u64,
    pub url: String,
    pub title: String,
    /// `open`, `draft`, `merged` or `closed`.
    pub state: String,
}

impl PullRequest {
    pub fn is_open(&self) -> bool {
        matches!(self.state.as_str(), "open" | "draft")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NextResponse {
    /// The checkout's top folder.
    pub root: String,
    /// Left out when no branch is checked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit that is checked out; left out before the first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_into: Option<OpensInto>,
    /// Where a new branch made from here would be pushed, when that is another
    /// address than `remote`'s: with `new_branch`, this is `seen.address`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_branch_address: Option<String>,
    /// Where a pull request of a new branch made from here would go, when that
    /// is elsewhere: with `new_branch`, this is `seen.opens_into`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_branch_opens_into: Option<OpensInto>,
    /// Commits the remote's branch doesn't have, as of the last fetch or push.
    pub ahead: u32,
    /// Commits only the remote's branch has, as of the last fetch or push.
    pub behind: u32,
    pub changes: Changes,
    /// What is left to do here.
    pub next: Next,
    /// The branch's own: an open one, or one that was merged with this commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequest>,
    /// What would stop `publish` when it is asked for everything.
    pub stops: Vec<Stop>,
}

/// What the person saw when they said yes.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct Seen {
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub head: Option<String>,
    /// `changes.fingerprint` of `shell::scm::next`.
    pub fingerprint: String,
    /// `remote.address` of `shell::scm::next`, or `new_branch_address` when
    /// there is one and `new_branch` is passed. Needed when something is
    /// pushed.
    #[serde(default)]
    pub address: Option<String>,
    /// `opens_into` of `shell::scm::next`, or `new_branch_opens_into` in the
    /// same way. Needed when a pull request can be opened.
    #[serde(default)]
    pub opens_into: Option<OpensInto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Commit,
    Push,
    Open,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct PublishRequest {
    /// Any folder in the checkout.
    pub path: String,
    /// What `shell::scm::next` said. Anything else checked out, committed or
    /// changed since stops it before it writes.
    #[serde(default)]
    pub seen: Option<Seen>,
    /// Only these steps. Left out: everything that is left to do.
    #[serde(default)]
    pub steps: Option<Vec<Step>>,
    /// Commit only these files, by their names in `shell::scm::next`. Left
    /// out: every changed file.
    #[serde(default)]
    pub files: Option<Vec<String>>,
    /// The commit message. Left out: it is written from the changes.
    #[serde(default)]
    pub message: Option<String>,
    /// The pull request's title.
    #[serde(default)]
    pub title: Option<String>,
    /// The pull request's text, Markdown.
    #[serde(default)]
    pub body: Option<String>,
    /// Make this branch from here and go on there. Empty: it is named after
    /// the changes.
    #[serde(default)]
    pub new_branch: Option<String>,
    /// The stops the person said yes to.
    #[serde(default)]
    pub allow: Vec<Allow>,
    /// The chat it is for, handed on in the status. It gives no right.
    #[serde(default)]
    pub session_id: Option<String>,
    /// `provider::model` that writes the commit message when no other is set:
    /// the chat's model.
    #[serde(default)]
    pub fallback_model: Option<String>,
    /// Internal harness filesystem scope; omitted from published schema.
    #[serde(default)]
    #[schemars(skip)]
    pub fs_scope: Option<FsScope>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct PublishResponse {
    /// For `shell::scm::publish-status`. The running one's when this checkout
    /// already has one.
    pub id: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct StatusRequest {
    /// The `id` of `shell::scm::publish`.
    #[serde(default)]
    pub id: Option<String>,
    /// Or any folder in the checkout: its last run.
    #[serde(default)]
    pub path: Option<String>,
    /// Internal harness filesystem scope; omitted from published schema.
    #[serde(default)]
    #[schemars(skip)]
    pub fs_scope: Option<FsScope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    Done,
    // A person has to decide.
    Stopped,
    // A step was tried and went wrong.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    Check,
    Write,
    Branch,
    Commit,
    Push,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Committed {
    pub id: String,
    /// The first line of its message.
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Pushed {
    pub remote: String,
    pub address: String,
    pub branch: String,
    pub commit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Opened {
    Created,
    // The branch had one already.
    Existing,
    // No worker here can open one on that host.
    Unsupported,
}

/// What `shell::scm::on-publish-changed` is called with: that a run got
/// further, and nothing of what it is about. An agent may observe it, and
/// `shell::scm::publish-status` checks who asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PublishChanged {
    pub id: String,
    /// The checkout's top folder.
    pub path: String,
    pub state: State,
    pub step: Doing,
}

impl From<&PublishStatus> for PublishChanged {
    fn from(status: &PublishStatus) -> Self {
        Self {
            id: status.id.clone(),
            path: status.path.clone(),
            state: status.state,
            step: status.step,
        }
    }
}

/// How far a run is, or how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PublishStatus {
    pub id: String,
    /// The checkout's top folder.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub state: State,
    /// What it does now, or did last.
    pub step: Doing,
    /// The steps that are done. They stay done whatever comes after.
    pub done: Vec<Doing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<Committed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pushed: Option<Pushed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<Opened>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequest>,
    /// With `open: "unsupported"`: the host's own page for a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Stop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub started_at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<u64>,
}
