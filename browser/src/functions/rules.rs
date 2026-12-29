//! What each function of this worker may do with a tab a person has control of.

use super::control::{HANDOFF_EXTEND_ID, SESSIONS_HOLD_ID};
use super::*;

/// What a function does with a tab that a person has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// It touches no tab, tells nothing a page shows, or decides by itself.
    Open,
    /// It is part of the live picture: other people may watch, agents and
    /// workers that call for others get none.
    Watch,
    /// It acts, and tells no more than what it did.
    Act,
    /// It tells what the page shows, whether it acts too or not: an answer that
    /// comes after the tab was taken is withheld.
    Read,
    /// It waits for a person: refused while one has the tab, and no step that
    /// has to end before one gets it.
    Ask,
}

/// The rule for every function of this worker. One without a rule is held to
/// [`Rule::Read`], the strictest, and fails the test below.
pub const RULES: &[(&str, Rule)] = &[
    // For an agent it is a step in the tab all the same (`opening`).
    (SESSIONS_START_ID, Rule::Open),
    // Only a person gets the address and title of a tab a person has.
    (SESSIONS_LIST_ID, Rule::Open),
    (SESSIONS_STOP_ID, Rule::Act),
    // For people: refuses everybody else itself.
    (SESSIONS_HOLD_ID, Rule::Open),
    // Neither leads to the page of a tab a person has: it can't be adopted, and
    // only a person gets its address.
    (SESSIONS_ATTACH_ID, Rule::Open),
    (TABS_LIST_ID, Rule::Open),
    (DOCTOR_ID, Rule::Open),
    (CHROMIUM_STATUS_ID, Rule::Open),
    (CHROMIUM_INSTALL_ID, Rule::Open),
    (OBSCURA_INSTALL_ID, Rule::Open),
    (NAVIGATE_ID, Rule::Read),
    (SNAPSHOT_ID, Rule::Read),
    (ELEMENTS_ID, Rule::Read),
    (SCREENSHOT_ID, Rule::Read),
    (ACT_ID, Rule::Act),
    // Reports completed steps on takeover and withholds the page itself.
    (STEPS_ID, Rule::Act),
    // Stops before its next step, and tells what it read before that.
    (RUN_ID, Rule::Act),
    (EVALUATE_ID, Rule::Read),
    (EXECUTE_ID, Rule::Read),
    (HANDOFF_ID, Rule::Ask),
    // The same, whoever has the tab.
    (HANDOFF_CONFIRM_ID, Rule::Open),
    // For people: refuses everybody else itself.
    (HANDOFF_EXTEND_ID, Rule::Open),
    (CONSOLE_READ_ID, Rule::Read),
    (NETWORK_READ_ID, Rule::Read),
    (HISTORY_ID, Rule::Read),
    (DOM_READ_ID, Rule::Read),
    (STYLES_READ_ID, Rule::Read),
    (STYLES_WRITE_ID, Rule::Read),
    (SCREENCAST_START_ID, Rule::Watch),
    (SCREENCAST_STOP_ID, Rule::Watch),
    (FRAME_ID, Rule::Watch),
    (STREAM_START_ID, Rule::Watch),
    (STREAM_ANSWER_ID, Rule::Watch),
    (STREAM_RENEW_ID, Rule::Watch),
    (STREAM_STOP_ID, Rule::Watch),
    (recording::RECORDING_START_ID, Rule::Act),
    (recording::RECORDING_STOP_ID, Rule::Act),
    // By the id of a recording, which outlives its tab: they hide what shows a
    // tab while a person had it.
    (recording::RECORDING_LIST_ID, Rule::Open),
    (recording::RECORDING_GET_ID, Rule::Open),
    (recording::RECORDING_READ_ID, Rule::Open),
    (recording::RECORDING_DELETE_ID, Rule::Open),
    (recording::RECORDING_KEEP_ID, Rule::Open),
    (PICK_HINT_ID, Rule::Read),
    (PICK_START_ID, Rule::Act),
    (PICK_RESOLVE_ID, Rule::Act),
    (PICK_STOP_ID, Rule::Act),
    (FIND_IN_PAGE_ID, Rule::Read),
    (ZOOM_ID, Rule::Read),
    (PDF_ID, Rule::Read),
    // Pages of their own, apart from every tab.
    (RENDER_PDF_PAGE_ID, Rule::Open),
    (RENDER_HTML_ID, Rule::Open),
    (HISTORY_LIST_ID, Rule::Read),
    (CLEAR_DATA_ID, Rule::Act),
    // Both close every tab of a profile: refused while somebody else has one.
    (CLEAR_BROWSER_DATA_ID, Rule::Open),
    (profiles::REMOVE_ID, Rule::Open),
    (profiles::LIST_ID, Rule::Open),
    (profiles::CREATE_ID, Rule::Open),
    (profiles::RENAME_ID, Rule::Open),
    (profiles::SET_AGENTS_ID, Rule::Open),
    (DOWNLOADS_LIST_ID, Rule::Read),
    (DOWNLOAD_ID, Rule::Read),
    (DOWNLOAD_REMOVE_ID, Rule::Act),
    (UPLOAD_ID, Rule::Act),
    (RESIZE_ID, Rule::Act),
    (COOKIES_LIST_ID, Rule::Read),
    (COOKIES_SET_ID, Rule::Act),
    (COOKIES_CLEAR_ID, Rule::Act),
    // Fetching and parsing have sessions of their own and know no tab.
    ("browser::fetch", Rule::Open),
    ("browser::stealthy-fetch", Rule::Open),
    ("browser::dynamic-fetch", Rule::Open),
    ("browser::auto-fetch", Rule::Open),
    ("browser::screenshot-url", Rule::Open),
    ("browser::extract", Rule::Open),
    ("browser::css", Rule::Open),
    ("browser::xpath", Rule::Open),
    ("browser::regex", Rule::Open),
    ("browser::find-similar", Rule::Open),
    ("browser::find", Rule::Open),
    ("browser::find-by-text", Rule::Open),
    ("browser::find-by-regex", Rule::Open),
    ("browser::describe", Rule::Open),
    ("browser::to-markdown", Rule::Open),
    ("browser::session-open", Rule::Open),
    ("browser::session-fetch", Rule::Open),
    ("browser::session-close", Rule::Open),
    ("browser::session-list", Rule::Open),
    ("browser::crawl", Rule::Open),
    ("browser::crawl::items", Rule::Open),
    ("browser::map", Rule::Open),
    ("browser::inject-guidance", Rule::Open),
];

pub fn rule(function_id: &str) -> Option<Rule> {
    RULES
        .iter()
        .find(|(id, _)| *id == function_id)
        .map(|(_, rule)| *rule)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// A function somebody adds has to say what it does with a tab a person
    /// has: put it into `RULES`, and register it with `gated` unless it is
    /// `Rule::Open`.
    #[test]
    fn every_function_has_a_rule() {
        let registered: BTreeSet<&str> = catalog()
            .iter()
            .map(|spec| spec.function_id)
            .chain(crate::scrapling::STATIC_IDS.iter().copied())
            .collect();
        let ruled: BTreeSet<&str> = RULES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ruled.len(), RULES.len(), "one rule per function");
        let without: Vec<_> = registered.difference(&ruled).collect();
        assert!(without.is_empty(), "no rule for {without:?}");
        let gone: Vec<_> = ruled.difference(&registered).collect();
        assert!(gone.is_empty(), "nobody registers {gone:?}");
    }
}
