//! The chat an agent of another harness calls for: its running turn, what it
//! may call, and what no such agent may.

use serde_json::{Value, json};

use crate::deps::Deps;
use crate::error::HarnessError;
use crate::filesystem_scope::FilesystemBoundary;
use crate::functions::ext_turn::{self, ExtTurnRecord};
use crate::functions::{ASK_ID, SEND_ID, SPAWN_ID, observe};
use crate::policy::CompiledPolicy;
use crate::types::turn::{
    FS_SCOPE_BOUNDARY_KEY, FS_SCOPE_KEY, FS_SCOPE_ROOT_KEY, FunctionPolicy, TurnRecord,
};

/// The harness's own functions that are open to agents of other harnesses.
/// Every other `harness::*` is closed, a new one too until it is named here.
const OPEN: &[&str] = &[
    "harness::accounts::list",
    "harness::accounts::pins",
    "harness::accounts::usage::read",
    crate::ask_store::LIST_ID,
    "harness::harnesses::list",
    "harness::harnesses::models",
    crate::functions::link_card::ID,
    crate::functions::METRICS_ID,
    observe::OBSERVE_ID,
    crate::functions::observers_list::OBSERVERS_LIST_ID,
    "harness::projects::list",
    SEND_ID,
    crate::functions::SESSION_TREE_ID,
    crate::description::SET_DESCRIPTION_ID,
    crate::functions::STATUS_ID,
    observe::UNOBSERVE_ID,
];

/// A chat's running turn, as the call pipeline reads one.
pub(super) struct Chat {
    /// The hooks, the filesystem scope and the dispatch read an iii turn. A
    /// foreign one is shown to them as that; it is never stored.
    /// An iii chat's own record can stand here once those get a key too.
    record: TurnRecord,
    policy: CompiledPolicy,
    /// The harness's name, for what the agent reads.
    harness: String,
    /// It is another agent's sub-agent.
    delegated: bool,
}

impl Chat {
    /// The chat of `turn`, or `None` when that turn no longer runs.
    pub async fn running(
        deps: &Deps,
        session_id: &str,
        turn_id: &str,
    ) -> Result<Option<Self>, HarnessError> {
        let turn = ext_turn::get_record(deps, session_id)
            .await?
            .filter(|turn| turn.takes_calls_of(turn_id));
        match turn {
            Some(turn) => Self::of(deps, &turn).await.map(Some),
            None => Ok(None),
        }
    }

    pub async fn of(deps: &Deps, turn: &ExtTurnRecord) -> Result<Self, HarnessError> {
        let stored = deps.session().await.stored(&turn.session_id).await?;
        let metadata = stored
            .ok_or_else(|| HarnessError::InvalidRequest("this chat does not exist".into()))?
            .metadata;
        let functions = functions_of(turn, deps.cfg().await.default_functions.as_ref());
        let mut fs_scope = json!({});
        if let Some(root) = &turn.cwd {
            fs_scope[FS_SCOPE_ROOT_KEY] = json!(root);
        }
        if turn.held {
            fs_scope[FS_SCOPE_BOUNDARY_KEY] = json!(FilesystemBoundary::Workspace.as_str());
        }
        let linked = turn.parent_session_id.as_ref().and_then(|parent| {
            Some(json!({
                "session_id": parent,
                "turn_id": metadata.get("parent_turn_id")?.as_str()?,
                "function_call_id": metadata.get("function_call_id")?.as_str()?,
            }))
        });
        let depth = metadata.get("depth").and_then(Value::as_u64);
        let record = json!({
            "session_id": turn.session_id,
            "turn_id": turn.turn_id,
            "status": "running",
            "step": 0,
            "turn_count": 0,
            // A sub-agent is never shown as a chat of its own.
            "depth": depth.unwrap_or(turn.parent_session_id.is_some() as u64),
            "parent": linked,
            "options": {
                "model": turn.model.clone().unwrap_or_default(),
                "provider": turn.provider,
                "max_turns": 0,
                "functions": functions,
                "metadata": { FS_SCOPE_KEY: fs_scope },
            },
            "created_at": turn.started_at,
            "updated_at": turn.started_at,
        });
        let record: TurnRecord = serde_json::from_value(record)
            .map_err(|e| HarnessError::Internal(format!("a foreign turn as an iii one: {e}")))?;
        Ok(Self {
            policy: CompiledPolicy::from(record.options.functions.as_ref()),
            record,
            harness: turn.name.clone(),
            delegated: turn.parent_session_id.is_some(),
        })
    }

    /// Whether the agent may see and call `function_id` in `namespace`.
    pub fn permits(&self, namespace: &str, function_id: &str) -> bool {
        self.policy.allows_in(namespace, function_id)
            && self.refusal(function_id, &Value::Null).is_none()
    }

    pub fn policy(&self) -> &CompiledPolicy {
        &self.policy
    }

    pub fn turn(&self) -> &TurnRecord {
        &self.record
    }

    pub fn caller(&self) -> observe::CallerModel<'_> {
        observe::CallerModel {
            delegated: self.delegated,
            ..observe::CallerModel::from_options(&self.record.options)
        }
    }

    /// Why no agent of another harness calls this function, whatever its
    /// policy and the gate say.
    pub fn refusal(&self, function_id: &str, arguments: &Value) -> Option<String> {
        let harness = &self.harness;
        if function_id.starts_with("approval::") || observe::closed_to_agents(function_id) {
            return Some(format!("{function_id} is not open to agents."));
        }
        if calls_for_others(function_id) {
            return Some(format!(
                "{function_id} makes calls of its own, which neither this chat's policy nor the \
                 approval gate would see. Call each function itself, one call at a time."
            ));
        }
        let names = |field: &str, id: &str| arguments[field].as_str() == Some(id);
        Some(match function_id {
            SPAWN_ID => format!(
                "{SPAWN_ID} starts sub-agents of iii's own agent. In this chat, use the \
                 sub-agents of {harness}."
            ),
            ASK_ID => format!(
                "{ASK_ID} is the question card of iii's own agent. Ask with the question tool of \
                 {harness}, or write the question in your reply and end your turn."
            ),
            crate::todo::TODO_ID => format!(
                "{} is the task list of iii's own agent. Keep yours with {harness}.",
                crate::todo::TODO_ID
            ),
            crate::agent_extend::EXTEND_ID => format!(
                "{} changes the prompt of iii's own agent. Read the profile with \
                 directory::agents::get and follow it.",
                crate::agent_extend::EXTEND_ID
            ),
            crate::ask_store::WITHDRAW_ID => {
                format!(
                    "The question cards of this chat are {harness}'s: it withdraws them itself."
                )
            }
            SEND_ID if names("session_id", &self.record.session_id) => {
                "A chat cannot send to itself: go on in this turn, or observe what you wait for \
                 with harness::observe."
                    .into()
            }
            observe::OBSERVE_ID if names("function_id", crate::hooks::ON_POST_TURN_FN) => format!(
                "Only turns of iii's own agent run a post-turn validator: check your work \
                 yourself before you end the turn. {harness} runs none."
            ),
            // What an observer calls for the chat is a call of the chat.
            observe::OBSERVE_ID => {
                let conditions = arguments["conditions"].as_array().into_iter().flatten();
                return std::iter::once(&arguments["target"])
                    .chain(conditions)
                    .filter_map(|called| called["function_id"].as_str())
                    .find_map(|id| self.refusal(id, &Value::Null));
            }
            _ if function_id.starts_with("harness::") && !OPEN.contains(&function_id) => {
                format!("{function_id} is not open to agents of other harnesses.")
            }
            _ => return None,
        })
    }
}

/// `fp::pipe` and `fp::batch`, also with a machine's name in front.
fn calls_for_others(function_id: &str) -> bool {
    let mut parts = function_id.rsplitn(3, "::");
    let last = (parts.next(), parts.next());
    matches!(last, (Some("pipe" | "batch"), Some("fp")))
}

/// The last turn of a chat that another harness runs, as an iii one: for its
/// folder and functions, also between turns.
pub(crate) async fn as_iii_turn(
    deps: &Deps,
    session_id: &str,
) -> Result<Option<TurnRecord>, HarnessError> {
    match ext_turn::get_record(deps, session_id).await? {
        Some(turn) => Ok(Some(Chat::of(deps, &turn).await?.record)),
        None => Ok(None),
    }
}

/// What the chat may call. A sub-agent has what its parent gave it, and
/// without a record of that, nothing.
fn functions_of(
    turn: &ExtTurnRecord,
    default_functions: Option<&FunctionPolicy>,
) -> Option<FunctionPolicy> {
    match (&turn.functions, &turn.parent_session_id) {
        (Some(functions), _) => Some(functions.clone()),
        (None, None) => default_functions.cloned(),
        (None, Some(_)) => None,
    }
}
