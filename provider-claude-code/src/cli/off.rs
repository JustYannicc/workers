//! The skills and MCP servers a person switched off for a chat, as Claude Code
//! takes them: in the conversation's own settings file (`settings.rs`), never
//! in one of the person's or the repository's.
//!
//! Tried with 2.1.358:
//!
//! - Every name counts to the letter, and a skill's is its folder's, whatever
//!   `name` its file has. So names are written as they are on the disk.
//! - `skillOverrides` hides a skill and refuses it, one in a subfolder
//!   (`apps/web:deploy`) by its bare name, too. It does nothing to a plugin's
//!   (`plugin:name`): a deny rule refuses that one, but Claude still sees it. A
//!   rule for a bare name would add nothing.
//! - What stands here adds to the person's lists, and wins over their settings
//!   and the project's.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cli::catalog::skill_names;
use crate::cli::link::servers;

/// What the harness sends with a turn: names, whose capitals don't count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolsOff {
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub servers: Vec<String>,
}

/// Where Claude Code finds a conversation's skills and servers.
pub(crate) struct Places {
    pub folder: PathBuf,
    /// The account's folder, and its `.claude.json`.
    pub account: PathBuf,
    pub state: PathBuf,
    /// The servers there, when the start has read them already.
    pub servers: Option<BTreeSet<String>>,
    /// Where the skills of the person's other agents are (`more_skills.rs`).
    pub agents: Option<PathBuf>,
}

/// As the harness compares names.
fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

fn keys(names: &[String]) -> BTreeSet<String> {
    let keys = names.iter().map(|name| key(name));
    keys.filter(|key| !key.is_empty()).collect()
}

/// What a turn says is off; `None` from an older harness, which says nothing.
/// One that can't be read is an error: the turn would run with what is off.
pub(crate) fn from_turn(payload: &Value) -> Result<Option<ToolsOff>, String> {
    let off = payload.get("tools_off").unwrap_or(&Value::Null);
    serde_json::from_value(off.clone())
        .map_err(|error| format!("what is off for this chat can't be read ({error})"))
}

/// Whether a Claude Code that started with `runs` off does for a turn that
/// wants `want`. It reads its settings only when it starts.
pub(crate) fn fits(want: Option<&ToolsOff>, runs: &ToolsOff) -> bool {
    want.is_none_or(|want| want.same_as(runs))
}

impl ToolsOff {
    pub fn is_empty(&self) -> bool {
        self.skills.is_empty() && self.servers.is_empty()
    }

    /// The same names, in whatever order.
    fn same_as(&self, other: &ToolsOff) -> bool {
        keys(&self.skills) == keys(&other.skills) && keys(&self.servers) == keys(&other.servers)
    }

    /// Turns them off in the conversation's `settings`, beside what is.
    pub(crate) fn turn_off(&self, settings: &mut Value, places: &Places) {
        for name in spelled(&self.skills, || skills(places)) {
            if name.contains(':') {
                let rule = json!(format!("Skill({name})"));
                add(&mut settings["permissions"]["deny"], rule);
            }
            settings["skillOverrides"][&name] = json!("off");
        }
        let known = || {
            let read = || servers::named(&places.folder, &places.state);
            let names = places.servers.clone().unwrap_or_else(read).into_iter();
            names.map(|name| (name.clone(), name)).collect()
        };
        let servers: Vec<String> = spelled(&self.servers, known).into_iter().collect();
        servers::turn_off(settings, &servers);
        for name in servers {
            add(
                &mut settings["deniedMcpServers"],
                json!({ "serverName": name }),
            );
        }
    }
}

/// Adds to `settings` what `file`, the one of a deleted conversation, turns
/// off: nothing else says it any more.
pub(crate) fn keep(settings: &mut Value, file: &Path) {
    let before = std::fs::read(file).ok();
    let before = before.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
    let Some(before) = before else { return };
    for (skill, off) in before["skillOverrides"].as_object().into_iter().flatten() {
        settings["skillOverrides"][skill] = off.clone();
    }
    for list in ["deniedMcpServers", servers::OFF] {
        for off in before[list].as_array().into_iter().flatten() {
            add(&mut settings[list], off.clone());
        }
    }
    for rule in before["permissions"]["deny"]
        .as_array()
        .into_iter()
        .flatten()
    {
        add(&mut settings["permissions"]["deny"], rule.clone());
    }
}

fn add(list: &mut Value, entry: Value) {
    if !list.is_array() {
        *list = json!([]);
    }
    if let Some(list) = list.as_array_mut().filter(|list| !list.contains(&entry)) {
        list.push(entry);
    }
}

/// `names` as Claude Code has them. `known` is what it finds on the disk: what
/// each is called, and the name that counts. One that isn't there goes as it
/// was sent and in small letters; a name that fits nothing does no harm.
fn spelled(names: &[String], known: impl FnOnce() -> Vec<(String, String)>) -> BTreeSet<String> {
    let off = keys(names);
    if off.is_empty() {
        return BTreeSet::new();
    }
    let (mut spelled, mut found) = (BTreeSet::new(), BTreeSet::new());
    for (called, counts) in known() {
        let both = [key(&called), key(&counts)];
        if both.iter().any(|name| off.contains(name)) {
            found.extend(both);
            spelled.insert(counts);
        }
    }
    for name in names {
        let small = key(name);
        if !small.is_empty() && !found.contains(&small) {
            spelled.extend([name.trim().to_string(), small]);
        }
    }
    spelled
}

/// The account's skills, those of the person's other agents, and the project's:
/// from the chat's folder up to the top of its repository, as Claude Code looks
/// for them.
fn skills(places: &Places) -> Vec<(String, String)> {
    let mut skills = skill_names(&places.account);
    skills.extend(places.agents.iter().flat_map(|agents| skill_names(agents)));
    for dir in places.folder.ancestors() {
        skills.extend(skill_names(&dir.join(".claude")));
        if dir.join(".git").exists() {
            break;
        }
    }
    skills
}

#[cfg(test)]
mod tests {
    use super::*;

    fn off(skills: &[&str], servers: &[&str]) -> ToolsOff {
        serde_json::from_value(json!({ "skills": skills, "servers": servers })).unwrap()
    }

    fn write(root: &Path, file: &str, text: &str) {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn places(root: &Path) -> Places {
        Places {
            folder: root.join("app/src"),
            account: root.join("slot"),
            state: root.join("slot/.claude.json"),
            servers: None,
            agents: Some(root.join(".agents")),
        }
    }

    /// What is off, written into `settings`, with nothing on the disk.
    fn written(off: &ToolsOff, mut settings: Value) -> Value {
        let root = tempfile::tempdir().unwrap();
        off.turn_off(&mut settings, &places(root.path()));
        settings
    }

    // Prevents: a skill that stays on because Claude Code spells it in other
    // letters, or goes by its folder where the switch has the name in its file.
    #[test]
    fn a_skill_goes_off_by_the_name_of_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let named = |name: &str| format!("---\nname: {name}\ndescription: d\n---\nDo it.\n");
        write(root, "slot/skills/Review/SKILL.md", &named("Review"));
        write(root, "slot/skills/bread/SKILL.md", &named("bake"));
        write(root, "slot/skills/reviewer/SKILL.md", &named("reviewer"));
        write(root, ".agents/skills/Tidy/SKILL.md", &named("clean-up"));
        write(root, "app/.git/HEAD", "");
        write(root, "app/.claude/skills/Ship/SKILL.md", "Ship it.");
        // Not a skill, and one above the repository, which nobody loads.
        write(root, "app/.claude/skills/SHIP/notes.md", "");
        write(root, ".claude/skills/SHIP/SKILL.md", "");
        let mut settings = json!({});
        off(&[" REVIEW", "Bake", "ship", "Clean-Up"], &[]).turn_off(&mut settings, &places(root));
        assert_eq!(
            settings,
            json!({ "skillOverrides": { "Review": "off", "bread": "off", "Ship": "off", "Tidy": "off" } })
        );
    }

    // Prevents: a skill the worker doesn't find left on, and a plugin's, which
    // `skillOverrides` does nothing to.
    #[test]
    fn a_skill_that_is_not_found_goes_off_as_it_was_sent() {
        let sent = off(&["Later", "plug:Hello", " "], &[]);
        assert_eq!(
            written(&sent, json!({ "permissions": { "deny": ["Bash"] } })),
            json!({
                "permissions": { "deny": ["Bash", "Skill(plug:Hello)", "Skill(plug:hello)"] },
                "skillOverrides": {
                    "Later": "off", "later": "off", "plug:Hello": "off", "plug:hello": "off",
                },
            })
        );
    }

    // Prevents: a server left on for its capitals, or because the settings
    // held only those of the project.
    #[test]
    fn a_server_goes_off_wherever_it_comes_from() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        write(&root, "app/src/x", "");
        let brought = json!({ "mcpServers": { "Notes": {}, "other": {} } });
        write(&root, "app/.mcp.json", &brought.to_string());
        let own = json!({
            "mcpServers": { "Linear": {} },
            "projects": {
                root.join("app").to_str().unwrap(): { "mcpServers": { "Local": {} } },
                "/elsewhere": { "mcpServers": { "LOCAL": {} } },
            },
        });
        write(&root, "slot/.claude.json", &own.to_string());
        let mut settings = json!({});
        let sent = off(&[], &["notes", "LINEAR", "local", "claude.ai Slack"]);
        sent.turn_off(&mut settings, &places(&root));
        let names = [
            "Linear",
            "Local",
            "Notes",
            "claude.ai Slack",
            "claude.ai slack",
        ];
        assert_eq!(settings["disabledMcpjsonServers"], json!(names));
        let denied: Vec<_> = names.map(|name| json!({ "serverName": name })).into();
        assert_eq!(settings["deniedMcpServers"], json!(denied));
    }

    // Prevents: what was off already back on.
    #[test]
    fn what_is_off_already_stays_off() {
        let before = json!({
            "disabledMcpjsonServers": ["new"], "deniedMcpServers": [{ "serverName": "a" }],
            "skillOverrides": { "x": "off" }, "permissions": { "deny": ["Skill(p:q)"] },
        });
        let after = written(&off(&["y", "p:q"], &["a", "b"]), before.clone());
        assert_eq!(after["disabledMcpjsonServers"], json!(["a", "b", "new"]));
        let denied = json!([{ "serverName": "a" }, { "serverName": "b" }]);
        assert_eq!(after["deniedMcpServers"], denied);
        let skills = json!({ "x": "off", "y": "off", "p:q": "off" });
        assert_eq!(after["skillOverrides"], skills);
        assert_eq!(after["permissions"], before["permissions"]);
        assert_eq!(written(&off(&[], &[]), before.clone()), before);
    }

    // Prevents: a rule the worker has added since lost for what a deleted
    // conversation left behind.
    #[test]
    fn a_deleted_conversations_file_adds_what_it_turned_off() {
        let root = tempfile::tempdir().unwrap();
        let before = json!({
            "skillOverrides": { "x": "off" }, "disabledMcpjsonServers": ["a"],
            "permissions": { "deny": ["Skill(p:q)"], "other": true },
        });
        write(root.path(), "before.json", &before.to_string());
        let mut settings = json!({ "permissions": { "deny": ["New"] } });
        keep(&mut settings, &root.path().join("before.json"));
        assert_eq!(
            settings,
            json!({
                "skillOverrides": { "x": "off" }, "disabledMcpjsonServers": ["a"],
                "permissions": { "deny": ["New", "Skill(p:q)"] },
            })
        );
        keep(&mut settings, &root.path().join("missing.json"));
        assert_eq!(
            settings["permissions"]["deny"],
            json!(["New", "Skill(p:q)"])
        );
    }

    // Prevents: a Claude Code ended for nothing, or kept with a skill that is
    // off by now.
    #[test]
    fn neither_order_nor_capitals_are_a_change() {
        let runs = off(&["a", "B"], &["s"]);
        assert!(fits(Some(&off(&["b", " A", "a", ""], &["S"])), &runs));
        assert!(!fits(Some(&off(&["a", "b"], &[])), &runs));
        assert!(!fits(Some(&off(&["a"], &["s"])), &runs));
        assert!(!fits(Some(&off(&[], &[])), &runs));
        // An older harness says nothing: nothing changes.
        assert!(fits(from_turn(&json!({})).unwrap().as_ref(), &runs));
        assert_eq!(from_turn(&json!({ "tools_off": null })), Ok(None));
        let none = from_turn(&json!({ "tools_off": { "skills": [], "servers": [] } }));
        assert_eq!(none, Ok(Some(ToolsOff::default())));
    }

    // Prevents: a chat that goes on with everything on when its list is odd.
    #[test]
    fn a_list_that_cannot_be_read_is_an_error() {
        for odd in [json!({ "skills": "rye" }), json!(["rye"]), json!(true)] {
            let said = from_turn(&json!({ "tools_off": odd }));
            assert!(said.unwrap_err().contains("can't be read"));
        }
    }
}
