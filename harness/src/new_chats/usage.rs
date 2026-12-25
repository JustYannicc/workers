//! The fallback's reason: the account a default runs on has used up its plan.
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Source;
use super::decide::Place;
use super::setting::Selection;
use crate::accounts::{GLOBAL, PROVIDER, pinned_in, session_choice};
use crate::accounts_facade::wire::{Family, UsageWindow};
use crate::deps::Deps;
use crate::functions::harnesses::III;

/// How long a send that starts a chat waits for the accounts' figures. Without
/// them the default runs.
const FIGURES_MS: u64 = 3_000;
/// Older figures say nothing: the plan can have been raised or refilled since.
const FRESH_MS: u64 = 60 * 60 * 1_000;

/// The default the fallback stands in for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutOfUsage {
    pub selection: Selection,
    pub source: Source,
    /// The default's name on screen.
    pub name: String,
    /// The fallback's.
    pub using: String,
    /// Whose usage is up, by the name of the accounts: "Claude Code".
    pub provider: String,
    /// When it is back, in unix milliseconds.
    pub resets_at_ms: u64,
}

#[derive(Debug, PartialEq)]
pub(super) struct Limit {
    pub provider: String,
    pub resets_at_ms: u64,
}

/// Every account with its figures, as `harness::accounts::list` has them;
/// none when they cannot be read in time.
pub(super) async fn families(deps: &Deps) -> Vec<Family> {
    let limit = Duration::from_millis(FIGURES_MS);
    let listed = tokio::time::timeout(limit, crate::accounts_facade::families(deps)).await;
    match listed {
        Ok(Ok(families)) => families,
        Ok(Err(error)) => {
            tracing::warn!(%error, "the usage of the default model could not be read");
            Vec::new()
        }
        Err(_) => Vec::new(),
    }
}

/// The limit `selection` would meet now: a full window of the account a chat
/// at `at` runs on, with its reset ahead. `None` too where nobody knows.
/// Usage beyond the plan counts as none, as it costs extra.
pub(super) fn used_up(
    families: &[Family],
    selection: &Selection,
    at: &Place<'_>,
    now: u64,
) -> Option<Limit> {
    let (provider, model) = selection.route();
    let own_loop = selection.harness == III;
    let runs_on: &str = if own_loop {
        provider
    } else {
        &selection.harness
    };
    let family = families
        .iter()
        .find(|family| family.id == runs_on || family.runs.iter().any(|id| id == runs_on))?;
    // iii's own loop follows pins only for Claude Code.
    let pins = !own_loop || family.id == PROVIDER;
    let id = pins.then(|| pin(&family.id, at)).flatten();
    let id = id.or(family.default.as_deref())?;
    let account = family.accounts.iter().find(|account| account.id == id)?;
    let usage = account.usage.as_ref()?;
    if now.saturating_sub(usage.as_of_ms) > FRESH_MS {
        return None;
    }
    let full = usage.windows.iter().filter(|window| {
        window.used_percent >= 100.0
            && window.reset_since_read != Some(true)
            && counts_for(window, model)
    });
    // Every full window has to be back first.
    let resets = full.filter_map(|window| window.resets_at_ms.filter(|at| *at > now));
    Some(Limit {
        provider: family.name.clone(),
        resets_at_ms: resets.max()?,
    })
}

/// The account the chat or its project is pinned to.
fn pin<'a>(family: &str, at: &Place<'a>) -> Option<&'a str> {
    match session_choice(at.metadata, family) {
        Some(GLOBAL) => None,
        Some(id) => Some(id),
        None => pinned_in(at.project?, family),
    }
}

/// Whether a window limits `model`: one of a single model names it (`Opus`),
/// one of a group names some makers (`Claude and GPT models`).
fn counts_for(window: &UsageWindow, model: &str) -> bool {
    let own: Vec<String> = words(model).collect();
    if let Some(name) = &window.model {
        return words(name).all(|word| own.contains(&word));
    }
    match &window.group {
        Some(group) => words(&group.name).any(|word| own.contains(&word)),
        None => true,
    }
}

/// The words of a name, without numbers and short ones.
fn words(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|word| word.len() > 2)
        .map(str::to_ascii_lowercase)
}

/// Says in the chat which model answers, and why. Best effort, as the turn
/// itself is right without it.
pub(crate) async fn tell(deps: &Deps, session_id: &str, turn_id: &str, out: &OutOfUsage) {
    let message = format!(
        "{} is out of usage, so this chat started on {} instead of {}.",
        out.provider, out.using, out.name
    );
    let data = json!({ "reason": "fallback_model", "message": message, "tone": "warn", "out_of_usage": out });
    crate::functions::carried_effort::note(deps, session_id, turn_id, "fallback", data).await;
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
