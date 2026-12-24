//! Where a known agent does something else than ACP, or than what it says.
//! An agent with no row here gets nothing of this.

use std::path::Path;

use crate::cache::{AgentCache, OptionKind};
use crate::config::AgentEntry;
use crate::options::{AgentOption, ChatMode, Kind, OptionValue};

#[derive(Debug, PartialEq)]
pub(crate) struct Habits {
    /// The options written once per opened session, also where the agent
    /// already reports the value.
    writes: &'static [OptionKind],
    /// A new session lists its models only a moment later, and a model set
    /// before that is in force once the agent lists it as the current one.
    pub(crate) models_come_late: bool,
    pub(crate) modes: Modes,
}

/// Which of an agent's modes a chat's permission mode gives it.
#[derive(Debug, PartialEq)]
pub(crate) struct Modes {
    /// The option that holds them; none for the agent's mode.
    option: Option<&'static str>,
    /// The modes known to differ in what they ask, the strictest first. A
    /// switch is `off` or `on`.
    steps: &'static [&'static str],
    /// The step a chat on Auto gives.
    auto: usize,
}

/// `workspace-write` asks the person before it leaves the workspace, `agent`
/// asks a second model.
const CODEX: Modes = Modes {
    option: None,
    steps: &["workspace-write", "agent", "agent-full-access"],
    auto: 1,
};

/// An agent with Codex's modes follows the chat under any program's name.
const NONE: Habits = Habits {
    writes: &[],
    models_come_late: false,
    modes: CODEX,
};

/// It reports a model before one is set, and the first prompt then fails.
const ANTIGRAVITY: Habits = Habits {
    writes: &[OptionKind::Model],
    ..NONE
};

/// Until a client writes the mode, the one saved in fx's own settings
/// counts, whatever it reports. That is fx 0.0.13, which has `code`. Later
/// ones have `auto`, report the truth, and save each mode a client writes as
/// the person's own for every new session, their terminal's included: those
/// get only what the person picks.
const FX: Habits = Habits {
    writes: &[OptionKind::Mode],
    // `code` has fx review its own calls.
    modes: Modes {
        option: None,
        steps: &["ask", "code"],
        auto: 1,
    },
};

/// Kiro's `mode` is its list of agents. What it asks is up to a switch, on in
/// every new session: with it on, Kiro asks for nothing.
const KIRO: Habits = Habits {
    models_come_late: true,
    modes: Modes {
        option: Some("autopilot"),
        steps: &["off", "on"],
        auto: 0,
    },
    ..NONE
};

impl Habits {
    /// Told by the program, so an entry of the person's that runs the same
    /// one counts too, under any key.
    pub(crate) fn of(entry: &AgentEntry) -> &'static Habits {
        let program = Path::new(&entry.command).file_name();
        let program = program.and_then(|name| name.to_str()).unwrap_or_default();
        // On Windows a program from npm is a `.cmd`.
        let bare = [".exe", ".cmd"]
            .iter()
            .find_map(|end| program.strip_suffix(end));
        match bare.unwrap_or(program) {
            "agy" => &ANTIGRAVITY,
            "fx" => &FX,
            "kiro-cli" => &KIRO,
            _ => &NONE,
        }
    }

    pub(crate) fn writes(&self, kind: OptionKind) -> bool {
        self.writes.contains(&kind)
    }
}

impl Modes {
    /// The mode a chat on `chat` gives an agent whose session started in
    /// `start`. It only ever makes an agent ask more, so it takes the place
    /// of a start mode known to ask less and of no other, such as Codex's
    /// `read-only` or a permission profile of the person's.
    pub(crate) fn given(
        &self,
        chat: ChatMode,
        option: &AgentOption,
        start: Option<&OptionValue>,
    ) -> Option<OptionValue> {
        let step = match chat {
            ChatMode::Manual => 0,
            ChatMode::Auto => self.auto,
            // iii allows every request there, so the agent keeps its own.
            ChatMode::Full => return None,
        };
        let replaces = start.is_none_or(|start| self.steps[step..].contains(&word(start)));
        self.step(option, step)
            .filter(|_| replaces && self.fit(option))
    }

    /// True for an option that has these modes: at least the first two steps.
    pub(crate) fn fit(&self, option: &AgentOption) -> bool {
        self.step(option, 0).is_some() && self.step(option, 1).is_some()
    }

    fn step(&self, option: &AgentOption, step: usize) -> Option<OptionValue> {
        offered(option, self.steps[step])
    }

    /// The id of the option that holds them.
    pub(crate) fn id(&self, values: &AgentCache) -> Option<String> {
        match self.option {
            Some(id) => values.listed(id).map(|_| id.to_string()),
            None => values.mode_id(),
        }
    }

    /// The mode a session is in, as its row keeps the one it started in.
    pub(crate) fn current(&self, values: &AgentCache) -> Option<String> {
        match self.option {
            Some(id) => Some(word(&values.listed(id)?.1?).to_string()),
            None => values.mode()?.current,
        }
    }

    /// The value `kept` stands for in `option`. A row from before this kept
    /// the agent's `mode`, which an option of another id doesn't know.
    pub(crate) fn value(&self, option: Option<&AgentOption>, kept: &str) -> Option<OptionValue> {
        match self.option {
            Some(_) => offered(option?, kept),
            None => Some(OptionValue::Text(kept.into())),
        }
    }

    /// True when picking `option` in a chat is picking what the agent asks.
    /// Where another option says that, the agent's `mode` doesn't.
    pub(crate) fn asks_by(&self, option: &AgentOption) -> bool {
        match self.option {
            Some(id) => option.id == id,
            None => option.permission,
        }
    }
}

/// A value in a word, a switch's as `on` or `off`.
fn word(value: &OptionValue) -> &str {
    match value {
        OptionValue::Bool(true) => "on",
        OptionValue::Bool(false) => "off",
        OptionValue::Text(text) => text,
    }
}

/// The value of `option` that `name` stands for, when it offers that.
fn offered(option: &AgentOption, name: &str) -> Option<OptionValue> {
    let value = match (&option.kind, name) {
        (Kind::Boolean, "on") => OptionValue::Bool(true),
        (Kind::Boolean, "off") => OptionValue::Bool(false),
        _ => OptionValue::Text(name.into()),
    };
    option.offers(&value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::Choice;

    fn option(id: &str, kind: Kind) -> AgentOption {
        AgentOption {
            id: id.into(),
            name: id.into(),
            description: None,
            kind,
            permission: false,
            current: None,
        }
    }

    fn select(values: &[&str]) -> Kind {
        let choice = |value: &&str| Choice {
            value: value.to_string(),
            name: value.to_string(),
            description: None,
        };
        Kind::Select(values.iter().map(choice).collect())
    }

    fn text(value: &str) -> OptionValue {
        OptionValue::Text(value.into())
    }

    fn habits(command: &str) -> &'static Habits {
        let raw = serde_json::json!({"agents": {"k": {"command": command}}});
        let settings = crate::config::parse(&crate::config::RawConfig::from_value(&raw));
        Habits::of(&settings.agents["k"])
    }

    #[test]
    fn an_agent_is_told_by_its_program() {
        assert_eq!(habits("fx"), &FX);
        assert_eq!(habits("/opt/kiro/bin/kiro-cli"), &KIRO);
        assert_eq!(habits("agy.exe"), &ANTIGRAVITY);
        assert_eq!(habits("fx.cmd"), &FX);
        for other in ["opencode", "fx-agent", "/opt/fx/run"] {
            assert_eq!(habits(other), &NONE);
        }
    }

    #[test]
    fn a_chat_never_gives_a_looser_mode_than_the_session_started_in() {
        let fx = option("mode", select(&["ask", "code", "mine"]));
        let given = |chat, start: &str| FX.modes.given(chat, &fx, Some(&text(start)));
        for start in ["ask", "code"] {
            assert_eq!(given(ChatMode::Manual, start), Some(text("ask")));
        }
        assert_eq!(given(ChatMode::Auto, "ask"), None);
        assert_eq!(given(ChatMode::Auto, "code"), Some(text("code")));
        for start in ["ask", "code"] {
            assert_eq!(given(ChatMode::Full, start), None);
        }
        // One it doesn't know stays.
        assert_eq!(given(ChatMode::Manual, "mine"), None);
        assert_eq!(given(ChatMode::Auto, "mine"), None);
        // A later fx would save what it is given as the person's own mode.
        let later = option("mode", select(&["auto", "ask", "full-access"]));
        assert!(!FX.modes.fit(&later));
        // Codex's third step is looser than its second.
        let codex = select(&["read-only", "workspace-write", "agent", "agent-full-access"]);
        let codex = option("mode", codex);
        let full = text("agent-full-access");
        assert_eq!(
            CODEX.given(ChatMode::Auto, &codex, Some(&full)),
            Some(text("agent"))
        );
        let strict = text("read-only");
        assert_eq!(CODEX.given(ChatMode::Manual, &codex, Some(&strict)), None);
        // Kilo's `ask` answers questions: not a mode like these.
        let kilo = option("mode", select(&["code", "ask", "architect"]));
        assert!(!habits("kilo").modes.fit(&kilo));
    }

    #[test]
    fn kiros_switch_is_off_in_a_chat_that_asks_whatever_its_form() {
        let on_off = option("autopilot", select(&["on", "off"]));
        let switch = option("autopilot", Kind::Boolean);
        for (option, on, off) in [
            (on_off, text("on"), text("off")),
            (switch, OptionValue::Bool(true), OptionValue::Bool(false)),
        ] {
            let modes = &KIRO.modes;
            for chat in [ChatMode::Manual, ChatMode::Auto] {
                assert_eq!(modes.given(chat, &option, Some(&on)), Some(off.clone()));
            }
            assert_eq!(modes.given(ChatMode::Full, &option, Some(&on)), None);
            assert_eq!(modes.value(Some(&option), "on"), Some(on));
            // What a row from before this kept: Kiro's agent.
            assert_eq!(modes.value(Some(&option), "kiro_default"), None);
            assert!(modes.asks_by(&option));
        }
    }
}
