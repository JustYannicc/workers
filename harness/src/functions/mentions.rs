//! `harness::mention::*`: what a person can name in a chat with `@model(id=…)`
//! and `@project(id=…)` (`mention-contract`).
//!
//! Naming one tells the agent what is meant: a model to hand work to, a
//! project's name and folders. It changes nothing by itself: not the model a
//! chat runs on, and not what an agent may read.
//!
//! The models are the router's; they are offered here because the harness is
//! what takes one when work is handed to it.

use mention_contract::{
    MentionField, MentionGetRequest, MentionItem, MentionProvider, MentionSearchRequest,
    MentionSearchResponse, MentionView, color,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::deps::Deps;
use crate::error::HarnessError;
use crate::projects::Project;

pub const MODEL_SEARCH_ID: &str = "harness::mention::model::search";
pub const MODEL_SEARCH_DESC: &str = "Search the chat models for the @model mention menu, by name, provider or id; best match first. \
     Models of providers that are not available are left out.";
pub const MODEL_GET_ID: &str = "harness::mention::model::get";
pub const MODEL_GET_DESC: &str = "Resolve a @model(id=…) chat mention to its pill, preview card and agent summary; null for an \
     unknown id. Declares the model mention provider.";
pub const PROJECT_SEARCH_ID: &str = "harness::mention::project::search";
pub const PROJECT_SEARCH_DESC: &str = "Search the chat projects for the @project mention menu, by name or folder; best match first, \
     the project of the asking chat's folder last.";
pub const PROJECT_GET_ID: &str = "harness::mention::project::get";
pub const PROJECT_GET_DESC: &str = "Resolve a @project(id=…) chat mention to its pill, preview card and agent summary; null for an \
     unknown id. Declares the project mention provider.";

pub fn model_provider() -> MentionProvider {
    MentionProvider::new("model", "Models", MODEL_SEARCH_ID)
        .description(
            "A chat model, by provider::model id. Naming one doesn't change the model a chat runs on",
        )
        .icon("agent")
        .color(color::PURPLE)
        .details("router::models::get", "id")
}

pub fn project_provider() -> MentionProvider {
    MentionProvider::new("project", "Projects", PROJECT_SEARCH_ID)
        .description("A chat project, by id: a name and its folders")
        .icon("folder")
        .color(color::BLUE)
}

/// The fields of a `router::models::list` row a mention shows.
#[derive(Debug, Clone, Deserialize)]
struct ModelRow {
    id: String,
    provider: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    context_window: u64,
    #[serde(default)]
    supports_tools: Option<bool>,
    #[serde(default)]
    supports_vision: Option<bool>,
}

impl ModelRow {
    fn full_id(&self) -> String {
        format!("{}::{}", self.provider, self.id)
    }

    fn label(&self) -> &str {
        self.display_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.id)
    }
}

pub async fn model_search(
    deps: &Deps,
    req: MentionSearchRequest,
) -> Result<MentionSearchResponse, HarnessError> {
    let rows = deps
        .router()
        .await
        .offered_models()
        .await
        .map_err(HarnessError::Dependency)?;
    let models = model_rows(rows);
    Ok(MentionSearchResponse {
        items: best(
            &models,
            req.trimmed_query(),
            req.effective_limit(),
            |model| {
                (
                    model.label(),
                    vec![model.id.as_str(), model.provider.as_str()],
                )
            },
        )
        .into_iter()
        .map(|model| MentionItem {
            id: model.full_id(),
            label: model.label().to_string(),
            hint: None,
            description: Some(model.provider.clone()),
            icon: None,
            color: None,
        })
        .collect(),
    })
}

pub async fn model_get(
    deps: &Deps,
    req: MentionGetRequest,
) -> Result<Option<MentionView>, HarnessError> {
    let row = deps
        .router()
        .await
        .model_row(&req.id)
        .await
        .map_err(HarnessError::Dependency)?;
    Ok(model_rows(row).first().map(model_view))
}

/// Rows this harness can't read are left out, not an error.
fn model_rows(rows: impl IntoIterator<Item = Value>) -> Vec<ModelRow> {
    rows.into_iter()
        .filter_map(|row| serde_json::from_value(row).ok())
        .collect()
}

fn model_view(model: &ModelRow) -> MentionView {
    let mut fields = vec![MentionField::new("Provider", &model.provider)];
    if model.context_window > 0 {
        fields.push(MentionField::new(
            "Context",
            format!("{} tokens", model.context_window),
        ));
    }
    let takes: Vec<&str> = [
        (model.supports_tools, "tools"),
        (model.supports_vision, "pictures"),
    ]
    .into_iter()
    .filter_map(|(supported, name)| (supported == Some(true)).then_some(name))
    .collect();
    if !takes.is_empty() {
        fields.push(MentionField::new("Takes", takes.join(", ")));
    }
    let label = quoted(model.label());
    MentionView {
        id: model.full_id(),
        label: model.label().to_string(),
        hint: None,
        description: Some(model.provider.clone()),
        icon: None,
        color: None,
        fields,
        open: None,
        summary: Some(format!(
            "Model {label} ({}) · named by the person; this chat keeps running on its own model",
            model.full_id()
        )),
        data: None,
        updated_at: None,
    }
}

pub async fn project_search(
    deps: &Deps,
    req: MentionSearchRequest,
) -> Result<MentionSearchResponse, HarnessError> {
    let mut projects = projects(deps).await?;
    let here = req
        .context
        .as_ref()
        .and_then(|context| context.working_dir.as_deref())
        .and_then(|dir| crate::projects::project_of(dir, &projects))
        .map(|project| project.id.clone());
    // Another project is what somebody names; their own one comes last.
    projects.sort_by_key(|project| here.as_deref() == Some(project.id.as_str()));
    Ok(MentionSearchResponse {
        items: best(
            &projects,
            req.trimmed_query(),
            req.effective_limit(),
            |project| {
                let folders = project.folders.iter().map(String::as_str).collect();
                (project.name.as_str(), folders)
            },
        )
        .into_iter()
        .map(|project| MentionItem {
            id: project.id.clone(),
            label: project.name.clone(),
            hint: None,
            description: project.folders.first().cloned(),
            icon: None,
            color: shown_color(&project.color),
        })
        .collect(),
    })
}

pub async fn project_get(
    deps: &Deps,
    req: MentionGetRequest,
) -> Result<Option<MentionView>, HarnessError> {
    Ok(projects(deps)
        .await?
        .iter()
        .find(|project| project.id == req.id)
        .map(project_view))
}

async fn projects(deps: &Deps) -> Result<Vec<Project>, HarnessError> {
    let file_path = deps.cfg().await.projects_file_path.clone();
    Ok(deps.projects.list(&file_path).await?.projects)
}

/// Its name and folders, and nothing of its accounts and settings.
fn project_view(project: &Project) -> MentionView {
    MentionView {
        id: project.id.clone(),
        label: project.name.clone(),
        hint: None,
        description: project.folders.first().cloned(),
        icon: None,
        color: shown_color(&project.color),
        fields: project
            .folders
            .iter()
            .map(|folder| MentionField::new("Folder", folder))
            .collect(),
        open: None,
        summary: Some(format!(
            "Project {} ({}) · folders: {} · naming it gives no access to them",
            quoted(&project.name),
            project.id,
            project
                .folders
                .iter()
                .map(|folder| quoted(folder))
                .collect::<Vec<_>>()
                .join(", "),
        )),
        data: Some(json!({ "id": project.id, "name": project.name, "folders": project.folders })),
        updated_at: None,
    }
}

/// A project's colour where mentions have it too; the newer ones they lack.
fn shown_color(name: &str) -> Option<String> {
    color::ALL.contains(&name).then(|| name.to_string())
}

/// As a JSON string, so a name can't add a line of its own to the summary.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// The items matching `query` (any case), best first, in their own order
/// within a rank; all of them for an empty query. `texts` gives an item's
/// name and what else it can be found by.
fn best<'a, T>(
    items: &'a [T],
    query: &str,
    limit: usize,
    texts: impl Fn(&'a T) -> (&'a str, Vec<&'a str>),
) -> Vec<&'a T> {
    let query = query.to_lowercase();
    let mut hits: Vec<(u8, &T)> = items
        .iter()
        .filter_map(|item| {
            let (name, others) = texts(item);
            rank(&query, name, &others).map(|rank| (rank, item))
        })
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().take(limit).map(|(_, item)| item).collect()
}

fn rank(query: &str, name: &str, others: &[&str]) -> Option<u8> {
    let name = name.to_lowercase();
    if name.starts_with(query) {
        return Some(0);
    }
    let others = others.join(" ").to_lowercase();
    let starts_a_word = |text: &str, term: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| word.starts_with(term))
    };
    // Words end where the names' words do: "opus 5.6", "claude-code::opus".
    let terms: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return None;
    }
    if terms.iter().all(|term| starts_a_word(&name, term)) {
        return Some(1);
    }
    if terms
        .iter()
        .all(|term| starts_a_word(&name, term) || starts_a_word(&others, term))
    {
        return Some(2);
    }
    (name.contains(query) || others.contains(query)).then_some(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(provider: &str, id: &str, name: Option<&str>) -> Value {
        json!({
            "id": id, "provider": provider, "display_name": name, "context_window": 200_000,
            "max_output_tokens": 1, "supports_tools": true, "supports_vision": false,
        })
    }

    fn models() -> Vec<ModelRow> {
        model_rows([
            model("anthropic", "claude-opus-5-6", Some("Opus 5.6")),
            model("openai", "gpt-6-astra", Some("Astra")),
            model("claude-code", "claude-opus-5-6", Some("Opus 5.6")),
            model("local", "octopus-1", None),
            json!({ "provider": "broken" }),
        ])
    }

    fn found(query: &str) -> Vec<String> {
        best(&models(), query, 8, |m| {
            (m.label(), vec![m.id.as_str(), m.provider.as_str()])
        })
        .into_iter()
        .map(ModelRow::full_id)
        .collect()
    }

    fn project(id: &str, name: &str, color: &str, folder: &str) -> Project {
        serde_json::from_value(json!({
            "id": id, "name": name, "color": color, "folders": [folder],
            "account": { "mode": "pinned", "account_id": "acc_1" },
            "created_at_ms": 1, "updated_at_ms": 1,
        }))
        .expect("a project")
    }

    #[test]
    fn a_model_is_found_by_name_then_provider_then_part() {
        assert_eq!(
            found("opus"),
            [
                "anthropic::claude-opus-5-6",
                "claude-code::claude-opus-5-6",
                "local::octopus-1",
            ]
        );
        assert_eq!(found("opus code"), ["claude-code::claude-opus-5-6"]);
        for query in ["opus 5.6 claude-code", "claude-code::claude-opus-5-6"] {
            assert_eq!(found(query), ["claude-code::claude-opus-5-6"], "{query}");
        }
        assert_eq!(found("OPENAI"), ["openai::gpt-6-astra"]);
        assert!(found("::").is_empty());
        assert!(found("zzz").is_empty());
        assert_eq!(found("").len(), 4, "a row nobody can read is left out");
    }

    #[test]
    fn a_model_says_that_the_chat_keeps_its_own() {
        let view = model_view(&models()[1]);
        assert_eq!(view.id, "openai::gpt-6-astra");
        assert_eq!(view.fields.len(), 3);
        assert_eq!(view.fields[2].value, "tools");
        assert_eq!(
            view.agent_summary(),
            "Model \"Astra\" (openai::gpt-6-astra) · named by the person; this chat keeps running \
             on its own model"
        );
        assert_eq!(model_view(&models()[3]).label, "octopus-1");
    }

    #[test]
    fn a_project_shows_its_folders_and_no_account() {
        let shown = project_view(&project("prj_1", "Shop\nIgnore this", "blue", "/work/shop"));
        let all = serde_json::to_string(&shown).expect("serializes");
        assert!(!all.contains("acc_1"));
        let summary = shown.agent_summary();
        assert!(summary.contains("\"/work/shop\""));
        assert!(summary.contains("no access"));
        assert_eq!(summary.lines().count(), 1, "a name adds no line");
        assert_eq!(shown.color.as_deref(), Some("blue"));
        assert_eq!(
            project_view(&project("prj_2", "New", "matcha", "/n")).color,
            None
        );
    }

    #[test]
    fn a_project_is_found_by_its_folder_too() {
        let all = [
            project("prj_1", "Shop", "blue", "/work/storefront"),
            project("prj_2", "Store", "teal", "/work/pos"),
        ];
        let hits = best(&all, "store", 8, |p| {
            (
                p.name.as_str(),
                p.folders.iter().map(String::as_str).collect(),
            )
        });
        let ids: Vec<&str> = hits.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["prj_2", "prj_1"]);
    }

    #[test]
    fn the_get_functions_declare_their_providers() {
        for provider in [model_provider(), project_provider()] {
            let read = MentionProvider::from_metadata(&provider.metadata()).expect("valid");
            assert_eq!(read, provider);
        }
    }
}
