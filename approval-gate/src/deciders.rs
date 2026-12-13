//! Who may record a decision. The engine stamps every call with the name of
//! the connection that made it (`caller.worker_name`): `iii call` arrives as
//! `iii-cli:call`, a page the console hosts as `browser:` and eight hex
//! characters that change with every connection, an agent's call as the
//! worker that runs the agent (`harness`, `mcp-server`, `mcp-apps`). The
//! functions that decide for a person (`approval::resolve` and those that
//! change a session's trust) accept only callers the configuration's
//! `deciders` names.
//!
//! A name is not a person. It says which connection made the call, and a
//! worker can connect under any name that is free. What binds a decision to
//! a person is whatever keeps others off the connections a list names: today
//! that is who can run `iii call` against the engine, unless `decider_keys`
//! is set: then each decision also needs a signature made on the decider's
//! own device (see [`crate::signed`]).

/// Never deciders, whatever the configuration says: the workers that run
/// agents (a decision an agent can make is no decision), and the engine,
/// whose name an observer's delivery carries, so a decision function an
/// observer targets would decide for whoever set the observer up.
pub const AGENT_WORKERS: &[&str] = &["harness", "mcp-server", "mcp-apps", "iii-engine"];

/// The default list: the CLI only.
pub fn default_deciders() -> Vec<String> {
    vec!["iii-cli:call".to_string()]
}

/// A list entry ending in `:` admits every caller whose name starts with it.
pub fn is_prefix(entry: &str) -> bool {
    entry.ends_with(':')
}

/// Why `deciders` cannot be used as written, if it cannot.
pub fn check(deciders: &[String]) -> Result<(), String> {
    for (index, entry) in deciders.iter().enumerate() {
        if entry.is_empty() || entry.chars().any(char::is_whitespace) {
            return Err(format!(
                "entry {index} must be a caller name without whitespace"
            ));
        }
        if entry == ":" {
            return Err(format!(
                "entry {index} is a prefix of nothing: write the part before the colon"
            ));
        }
        if AGENT_WORKERS.contains(&entry.as_str()) {
            return Err(format!(
                "entry {index} names `{entry}`, which never decides"
            ));
        }
    }
    Ok(())
}

/// The caller of the invocation the calling task runs for, as the engine
/// named it.
pub fn caller_name() -> Option<String> {
    iii_sdk::current_invocation()
        .and_then(|invocation| invocation.caller)
        .and_then(|caller| caller.worker_name)
        .filter(|name| !name.is_empty())
}

/// Whether `caller` may decide under `deciders`, and if not, why.
pub fn admits(deciders: &[String], caller: Option<&str>) -> Result<(), String> {
    let Some(name) = caller else {
        return Err(
            "the call arrived without a caller name, so the gate cannot tell who decides; call again"
                .to_string(),
        );
    };
    if AGENT_WORKERS.contains(&name) {
        return Err(format!(
            "`{name}` never decides: agents' workers and observer deliveries cannot"
        ));
    }
    let listed = deciders.iter().any(|entry| {
        if is_prefix(entry) {
            name.starts_with(entry.as_str())
        } else {
            name == entry
        }
    });
    if listed {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not in the gate's `deciders`; decide with `iii call` or add the caller to `deciders`"
        ))
    }
}

/// Log, once per load, that a prefix entry admits every connection under it.
pub fn warn_on_prefixes(deciders: &[String]) {
    for entry in deciders.iter().filter(|entry| is_prefix(entry)) {
        tracing::warn!(
            prefix = %entry,
            "approval-gate deciders admit every caller whose name starts with this prefix: for `browser:`, every page the console hosts, any worker's page among them"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|e| (*e).to_string()).collect()
    }

    #[test]
    fn the_default_admits_the_cli_and_nothing_else() {
        let deciders = default_deciders();
        assert!(admits(&deciders, Some("iii-cli:call")).is_ok());
        for refused in ["browser:93d38f18", "telegram-bot", "some-worker", "iii-cli"] {
            assert!(admits(&deciders, Some(refused)).is_err(), "{refused}");
        }
    }

    #[test]
    fn an_agent_never_decides_even_when_listed_by_prefix() {
        // `check` refuses the name itself; a prefix cannot reach it either,
        // and `admits` refuses it whatever the list.
        let deciders = list(&["harness", "mcp-"]);
        for agent in AGENT_WORKERS {
            assert!(admits(&deciders, Some(agent)).is_err(), "{agent}");
        }
        assert!(check(&list(&["harness"])).is_err());
        assert!(check(&list(&["mcp-apps"])).is_err());
    }

    #[test]
    fn the_engine_s_observer_deliveries_never_decide() {
        assert!(admits(&list(&["iii-"]), Some("iii-engine")).is_err());
        assert!(check(&list(&["iii-engine"])).is_err());
    }

    #[test]
    fn a_call_without_a_name_is_refused() {
        assert!(admits(&default_deciders(), None).is_err());
    }

    #[test]
    fn a_prefix_admits_only_names_under_it() {
        let deciders = list(&["browser:"]);
        assert!(admits(&deciders, Some("browser:31fd3973")).is_ok());
        assert!(admits(&deciders, Some("browser")).is_err());
        assert!(admits(&deciders, Some("iii-cli:call")).is_err());
        // Without the colon an entry is a whole name.
        assert!(admits(&list(&["browser"]), Some("browser:31fd3973")).is_err());
    }

    #[test]
    fn a_list_is_checked_entry_by_entry() {
        assert!(check(&default_deciders()).is_ok());
        assert!(check(&list(&["iii-cli:call", "browser:"])).is_ok());
        assert!(check(&list(&[""])).is_err());
        assert!(check(&list(&[" iii-cli:call"])).is_err());
        assert!(check(&list(&[":"])).is_err());
        assert!(check(&[]).is_ok());
    }
}
