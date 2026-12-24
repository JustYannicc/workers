//! Tells which functions may have another contract than the one that was read,
//! so that a refresh asks `functions::info` only for those.
//!
//! `functions::list` has no schemas. What it says of a function, together with
//! the connection of the worker that hosts it, stands in for them: a worker
//! that restarts has a new connection, even if no list without its functions
//! was ever seen. An engine or a worker that does not say enough for that has
//! its functions read at every change.
//!
//! What this cannot see is a worker that registers a function again on the same
//! connection with nothing but another schema. The engine reports that as a
//! change without saying of what, so after a change every contract that was not
//! read again is in doubt. Those are read little by little: see
//! [`ContractReads::next_doubtful`].

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;
use tokio::time::Instant;

/// `(namespace, id)`
type Pair = (String, String);

/// Pause between two reads of contracts in doubt.
pub(super) const DOUBT_PAUSE: Duration = Duration::from_secs(60);
/// So many of them read every contract once: with the pause, a contract is out
/// of date for about half an hour at most while the engine answers.
const DOUBT_READS: usize = 30;

/// What the engine says of one function without its schemas.
#[derive(PartialEq)]
pub(super) struct Registration {
    /// Its row in `functions::list`, without the count of its observers.
    row: Value,
    /// Id and time of its worker's connection. A worker inside the engine keeps
    /// its id when it is started again, but not the time.
    connection: (String, u64),
}

struct Contract {
    registration: Registration,
    /// When the engine was asked for the contract it then answered with;
    /// `None` = not since the function is registered like this.
    asked: Option<Instant>,
    /// When it was last asked for it, with an answer or without.
    tried: Option<Instant>,
}

#[derive(Default)]
pub(super) struct ContractReads {
    /// The functions of the last list, in its order.
    listed: Vec<Pair>,
    /// Shortly before the engine made that list.
    listed_at: Option<Instant>,
    /// Those of them that have a [`Registration`].
    contracts: HashMap<Pair, Contract>,
}

impl ContractReads {
    /// Take over a new list, asked for at `at`.
    pub fn list(
        &mut self,
        listed: &[Pair],
        mut registrations: HashMap<Pair, Registration>,
        at: Instant,
    ) {
        let mut before = std::mem::take(&mut self.contracts);
        for pair in listed {
            let Some(registration) = registrations.remove(pair) else {
                continue;
            };
            let contract = before
                .remove(pair)
                .filter(|contract| contract.registration == registration)
                .unwrap_or(Contract {
                    registration,
                    asked: None,
                    tried: None,
                });
            self.contracts.insert(pair.clone(), contract);
        }
        self.listed = listed.to_vec();
        self.listed_at = Some(at);
    }

    pub fn listed(&self) -> &[Pair] {
        &self.listed
    }

    pub fn may_have_changed(&self, pair: &Pair) -> bool {
        self.contracts
            .get(pair)
            .is_none_or(|contract| contract.asked.is_none())
    }

    /// The engine is asked for the contract now.
    pub fn tried(&mut self, pair: &Pair) {
        if let Some(contract) = self.contracts.get_mut(pair) {
            contract.tried = Some(Instant::now());
        }
    }

    /// The engine was asked at `asked` or later and has answered: with the contract, or
    /// with an error, which the next change asks about again.
    pub fn answered(&mut self, pair: &Pair, entry: &Value, asked: Instant) {
        if let Some(contract) = self.contracts.get_mut(pair) {
            contract.asked = entry.get("error").is_none().then_some(asked);
        }
    }

    /// The next contracts to read of those last read before the last change, at
    /// least `at_least` if there are so many. Empty when none is in doubt: without
    /// changes nothing is read. First what was asked for the longest ago, with an
    /// answer or without: neither changes that keep coming nor functions that get
    /// no answer hold up the others.
    pub fn next_doubtful(&self, at_least: usize) -> Vec<Pair> {
        let mut doubtful: Vec<_> = self
            .contracts
            .iter()
            .filter(|(_, contract)| contract.asked.is_some() && contract.asked < self.listed_at)
            .map(|(pair, contract)| (contract.tried, pair))
            .collect();
        doubtful.sort_unstable();
        let share = self.contracts.len().div_ceil(DOUBT_READS).max(at_least);
        doubtful.truncate(share);
        doubtful.into_iter().map(|(_, pair)| pair.clone()).collect()
    }
}

/// Whether `list` names the workers of its functions, without which
/// `engine::workers::list` is of no use.
pub(super) fn names_workers(list: &Value) -> bool {
    let rows = list["functions"].as_array();
    rows.is_some_and(|rows| rows.iter().any(|row| row["worker_name"].is_string()))
}

/// The registrations `engine::functions::list` and `engine::workers::list` tell
/// of. A function is left out if its worker is not listed (one without a process
/// id is not), or if two workers of its namespace have that name.
pub(super) fn registrations(list: &Value, workers: &Value) -> HashMap<Pair, Registration> {
    fn rows<'a>(answer: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
        answer[key].as_array().into_iter().flatten()
    }
    fn namespace(row: &Value) -> &str {
        row["namespace"].as_str().unwrap_or("default")
    }
    let mut connections: HashMap<(&str, &str), Option<(&str, u64)>> = HashMap::new();
    for worker in rows(workers, "workers") {
        let Some(name) = worker["name"].as_str() else {
            continue;
        };
        let id = worker["id"].as_str();
        let connection = id.zip(worker["connected_at_ms"].as_u64());
        connections
            .entry((namespace(worker), name))
            .and_modify(|connection| *connection = None)
            .or_insert(connection);
    }
    rows(list, "functions")
        .filter_map(|row| {
            let id = row["function_id"].as_str()?;
            let worker = (namespace(row), row["worker_name"].as_str()?);
            let (connection, since) = (*connections.get(&worker)?)?;
            let pair = (worker.0.to_string(), id.to_string());
            let mut row = row.clone();
            row.as_object_mut()?.remove("observer_count");
            let connection = (connection.to_string(), since);
            Some((pair, Registration { row, connection }))
        })
        .collect()
}
