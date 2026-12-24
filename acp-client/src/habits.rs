//! Where a known agent does something else than ACP, or than what it says.
//! An agent with no row here gets nothing of this.

use std::path::Path;

use crate::cache::OptionKind;
use crate::config::AgentEntry;

#[derive(Debug, PartialEq)]
pub(crate) struct Habits {
    /// The options written once per opened session, also where the agent
    /// already reports the value.
    writes: &'static [OptionKind],
}

const NONE: Habits = Habits { writes: &[] };

/// It reports a model before one is set, and the first prompt then fails.
const ANTIGRAVITY: Habits = Habits {
    writes: &[OptionKind::Model],
};

/// Until a client writes the mode, the one saved in fx's own settings
/// counts, whatever it reports (0.0.13).
const FX: Habits = Habits {
    writes: &[OptionKind::Mode],
};

impl Habits {
    /// Told by the program, so an entry of the person's that runs the same
    /// one counts too, under any key.
    pub(crate) fn of(entry: &AgentEntry) -> &'static Habits {
        let program = Path::new(&entry.command).file_name();
        let program = program.and_then(|name| name.to_str()).unwrap_or_default();
        match program.strip_suffix(".exe").unwrap_or(program) {
            "agy" => &ANTIGRAVITY,
            "fx" => &FX,
            _ => &NONE,
        }
    }

    pub(crate) fn writes(&self, kind: OptionKind) -> bool {
        self.writes.contains(&kind)
    }
}
