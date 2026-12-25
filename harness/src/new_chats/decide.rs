//! Which default a new chat starts with: the first that can run, or the
//! fallback while that one is out of usage.
use serde_json::{Map, Value};

use super::fit::{Fitted, fit};
use super::level::{self, Level};
use super::setting::{NewChats, Selection, own_default};
use super::usage::{self, OutOfUsage};
use super::{NewChatModelResponse, Skipped, Source, Why};
use crate::deps::Deps;
use crate::functions::harnesses::{self, HarnessModelsRequest, HarnessState, III};
use crate::projects::Project;

/// [`fit`], with what the engine says now. What cannot be read is no reason to
/// pass a default over: the send tells what is wrong.
async fn runs(deps: &Deps, selection: &Selection) -> Result<Fitted, Why> {
    let mut follows = true;
    let list = if selection.harness == III {
        harnesses::models(deps, HarnessModelsRequest::default()).await
    } else {
        let (snapshot, described) = harnesses::describe_all(deps).await;
        // For the send, which looks its route up next.
        let routes = harnesses::targets(&described);
        deps.routes.remember(&snapshot, routes);
        let found = harnesses::find_described(&selection.harness, described);
        let (function_id, entry) = found.ok_or(Why::NoHarness)?;
        match entry.state {
            HarnessState::SignIn => return Err(Why::SignedOut),
            HarnessState::Install | HarnessState::Soon => return Err(Why::NoHarness),
            HarnessState::Ready => {}
        }
        follows = entry.capabilities.mode_follows;
        harnesses::described_models(deps, &function_id, entry).await
    };
    let mut fitted = match list {
        Ok(list) => fit(selection, &list)?,
        Err(error) => {
            tracing::warn!(%error, model = %selection.model, "the default model could not be checked");
            Fitted::unread(selection)
        }
    };
    fitted.follows = follows;
    Ok(fitted)
}

/// Where a new chat starts.
pub(super) struct Place<'a> {
    pub project: Option<&'a Project>,
    /// The chat's metadata, which can name its account.
    pub metadata: &'a Map<String, Value>,
    /// Only a default on this harness.
    pub only: Option<&'a str>,
    /// The chat's id, which its permission level goes by.
    pub session_id: Option<&'a str>,
}

/// The first default that can run: the project's, else the global one, with
/// the ids of its modes.
async fn choose(
    deps: &Deps,
    global: &NewChats,
    at: &Place<'_>,
) -> (NewChatModelResponse, Vec<String>) {
    let own = at
        .project
        .and_then(own_default)
        .map(|own| (own, Source::Project));
    let global = global.default.clone().map(|own| (own, Source::Global));
    let mut skipped = Vec::new();
    for (selection, source) in own.into_iter().chain(global) {
        let other = at.only.is_some_and(|only| only != selection.harness);
        let judged = match other {
            true => Err(Why::OtherHarness),
            false => runs(deps, &selection).await,
        };
        match judged {
            Ok(fitted) => {
                let answer = NewChatModelResponse {
                    selection: Some(fitted.selection),
                    source: Some(source),
                    name: fitted.name,
                    person_only: fitted.person_only,
                    skipped,
                    ..Default::default()
                };
                return (answer, fitted.modes);
            }
            Err(why) => skipped.push(Skipped {
                selection,
                source,
                why,
            }),
        }
    }
    let none = NewChatModelResponse {
        skipped,
        ..Default::default()
    };
    (none, Vec::new())
}

/// [`choose`], or the fallback while the chosen default is out of usage and
/// the fallback is not. Once, before a chat's first turn: at a limit it meets
/// later, a chat stays on its model.
pub(super) async fn decide(
    deps: &Deps,
    global: &NewChats,
    at: &Place<'_>,
) -> (NewChatModelResponse, Vec<String>) {
    let (mut answer, modes) = choose(deps, global, at).await;
    match stand_in(deps, global.fallback.as_ref(), &answer, &modes, at).await {
        Ok(fallback) => fallback,
        Err(skipped) => {
            answer.skipped.extend(skipped);
            (answer, modes)
        }
    }
}

/// The fallback in place of `answer`, whose modes are `modes`. An error is why
/// not, where that is worth saying.
///
/// The chat keeps the permissions it would have had: the fallback brings no
/// mode of its own, only the default's go on in the same harness, and another
/// harness has to go by the chat's level, unless that asks for nothing.
async fn stand_in(
    deps: &Deps,
    fallback: Option<&Selection>,
    answer: &NewChatModelResponse,
    modes: &[String],
    at: &Place<'_>,
) -> Result<(NewChatModelResponse, Vec<String>), Option<Skipped>> {
    let (Some(fallback), Some(selection), Some(source)) =
        (fallback, &answer.selection, answer.source)
    else {
        return Err(None);
    };
    if at.only.is_some_and(|only| only != fallback.harness) {
        return Err(None);
    }
    let families = usage::families(deps).await;
    let now = crate::accounts_facade::now_ms();
    let used_up = |own: &Selection| usage::used_up(&families, own, at, now);
    let Some(limit) = used_up(selection) else {
        return Err(None);
    };
    if used_up(fallback).is_some() {
        return Err(None);
    }
    let not = |why| {
        Some(Skipped {
            selection: fallback.clone(),
            source: Source::Fallback,
            why,
        })
    };
    let mut fitted = runs(deps, fallback).await.map_err(not)?;
    let same_harness = fallback.harness == selection.harness;
    if !same_harness {
        // Without the gate a level sets nothing, in no harness.
        let safe = match level::of(deps, at.session_id).await {
            Some(Level::Full) => true,
            Some(Level::Asks) => fitted.follows,
            None => false,
        };
        if !safe {
            return Err(not(Why::Permissions));
        }
    }
    let options = &mut fitted.selection.options;
    options.retain(|pick| !fitted.modes.contains(&pick.id));
    let mut person_only = fitted.person_only;
    person_only.retain(|id| !fitted.modes.contains(id));
    let mut kept = Vec::new();
    if same_harness {
        let own = selection.options.iter();
        options.extend(own.filter(|pick| modes.contains(&pick.id)).cloned());
        person_only.extend(modes.iter().cloned());
        kept = modes.to_vec();
    }
    let out_of_usage = OutOfUsage {
        selection: selection.clone(),
        source,
        name: answer.name.clone(),
        using: fitted.name.clone(),
        provider: limit.provider,
        resets_at_ms: limit.resets_at_ms,
    };
    let answer = NewChatModelResponse {
        selection: Some(fitted.selection),
        source: Some(Source::Fallback),
        name: fitted.name,
        out_of_usage: Some(out_of_usage),
        person_only,
        skipped: answer.skipped.clone(),
    };
    Ok((answer, kept))
}
