use std::collections::BTreeSet;

use super::*;

const CALL_TIMEOUT: Duration = Duration::from_millis(CATALOG_TIMEOUT_MS);
/// Longer than one read of all contracts in doubt.
const AN_HOUR: Duration = Duration::from_secs(3600);

/// An engine that says which worker hosts a function, and since when that is
/// connected.
#[derive(Clone)]
struct Engine {
    state: Arc<std::sync::Mutex<EngineState>>,
    refresh: &'static CatalogRefresh,
    cell: CatalogCell,
}

#[derive(Default)]
struct EngineState {
    /// By namespace and id: the row of the list, and the name of a parameter,
    /// which only the contract has.
    functions: BTreeMap<(String, String), (Value, String)>,
    /// The rows of the list of workers; `None` = it is refused.
    workers: Option<Vec<Value>>,
    connections: u64,
    /// A batch with one of these ids times out.
    silent: Vec<String>,
    /// Every batch after this many times out.
    stalls_after: Option<usize>,
    lists: usize,
    /// When each info batch was asked for, its namespace and ids.
    batches: Vec<(Instant, String, Vec<String>)>,
}

fn id(worker: &str, n: usize) -> String {
    format!("{worker}::f{n:04}")
}

fn ids(worker: &str, range: std::ops::Range<usize>) -> BTreeSet<String> {
    range.map(|n| id(worker, n)).collect()
}

impl Engine {
    /// Every worker with so many functions, in `default`.
    fn new(workers: &[(&str, usize)]) -> Self {
        let engine = Self {
            state: Arc::default(),
            refresh: Box::leak(Box::new(CatalogRefresh::new())),
            cell: CatalogCell::default(),
        };
        engine.state().workers = Some(Vec::new());
        for (worker, functions) in workers {
            engine.connect("default", worker);
            for n in 0..*functions {
                engine.set("default", worker, &id(worker, n), "first");
            }
        }
        engine
    }

    fn state(&self) -> std::sync::MutexGuard<'_, EngineState> {
        self.state.lock().unwrap()
    }

    /// A new connection of a worker, in place of the one it had.
    fn connect(&self, namespace: &str, worker: &str) {
        let mut state = self.state();
        state.connections += 1;
        let row = json!({ "name": worker, "namespace": namespace,
            "id": format!("connection-{}", state.connections), "connected_at_ms": 1_000 });
        let workers = state.workers.as_mut().unwrap();
        workers
            .retain(|row| (&row["name"], &row["namespace"]) != (&json!(worker), &json!(namespace)));
        workers.push(row);
    }

    /// Register a function whose contract has this parameter.
    fn set(&self, namespace: &str, worker: &str, id: &str, parameter: &str) {
        let row = json!({ "function_id": id, "namespace": namespace, "worker_name": worker,
            "description": "Does it.", "observer_count": 0 });
        let pair = (namespace.to_string(), id.to_string());
        self.state().functions.insert(pair, (row, parameter.into()));
    }

    /// Another value in the list's row of a function in `default`.
    fn row(&self, id: &str, field: &str, value: Value) {
        let mut state = self.state();
        state
            .functions
            .get_mut(&("default".into(), id.into()))
            .unwrap()
            .0[field] = value;
    }

    fn remove(&self, id: &str) {
        self.state()
            .functions
            .remove(&("default".into(), id.into()));
    }

    async fn change(&self) -> Result<bool, String> {
        let state = self.state.clone();
        let call = move |function_id: &'static str, payload: Value| {
            let state = state.clone();
            async move {
                let (namespace, ids) = {
                    let mut state = state.lock().unwrap();
                    match function_id {
                        "engine::functions::list" => {
                            state.lists += 1;
                            let rows = state.functions.values().map(|(row, _)| row);
                            return Ok(json!({ "functions": rows.collect::<Vec<_>>() }));
                        }
                        "engine::workers::list" => {
                            return match &state.workers {
                                Some(workers) => Ok(json!({ "workers": workers })),
                                None => Err(Error::Remote {
                                    code: "NOT_FOUND".into(),
                                    message: "no such function".into(),
                                    stacktrace: None,
                                }),
                            };
                        }
                        _ => assert_eq!(function_id, "engine::functions::info"),
                    }
                    let namespace = payload["namespace"].as_str().unwrap().to_string();
                    let ids: Vec<String> =
                        serde_json::from_value(payload["function_ids"].clone()).unwrap();
                    let batch = (Instant::now(), namespace.clone(), ids.clone());
                    state.batches.push(batch);
                    (namespace, ids)
                };
                let silent = {
                    let state = state.lock().unwrap();
                    state.stalls_after.is_some_and(|n| state.batches.len() > n)
                        || ids.iter().any(|id| state.silent.contains(id))
                };
                if silent {
                    tokio::time::sleep(CALL_TIMEOUT).await;
                    return Err(Error::Timeout);
                }
                let state = state.lock().unwrap();
                let entry =
                    |id: &String| match state.functions.get(&(namespace.clone(), id.clone())) {
                        Some((row, parameter)) => {
                            let mut entry = row.clone();
                            entry["request_schema"] =
                                json!({ "type": "object", "properties": { parameter: {} } });
                            entry
                        }
                        None => json!({ "function_id": id, "error": "not_found" }),
                    };
                Ok(json!({ "functions": ids.iter().map(entry).collect::<Vec<_>>() }))
            }
        };
        self.refresh
            .refresh(call, self.cell.clone(), SemanticSearch::default())
            .await
    }

    /// The ids asked for since the last call.
    fn asked(&self) -> BTreeSet<String> {
        let batches = std::mem::take(&mut self.state().batches);
        batches.into_iter().flat_map(|(_, _, ids)| ids).collect()
    }

    /// The parameter the catalog has for a function in a namespace.
    async fn parameter_in(&self, namespace: &str, id: &str) -> Option<String> {
        let catalog = self.cell.read().await.clone();
        let here = |row: &&ToolSchema| row.name == id && row.namespaces.contains(&namespace.into());
        let properties = catalog.iter().find(here)?.parameters["properties"].as_object()?;
        properties.keys().next().cloned()
    }

    async fn parameter(&self, id: &str) -> Option<String> {
        self.parameter_in("default", id).await
    }
}

/// Everything is read once, and nothing is left to ask for.
async fn loaded(workers: &[(&str, usize)]) -> Engine {
    let engine = Engine::new(workers);
    assert_eq!(engine.change().await, Ok(true));
    let all: usize = workers.iter().map(|(_, functions)| functions).sum();
    assert_eq!(engine.asked().len(), all);
    // Paused time: what comes now is later than the reads.
    tokio::time::sleep(Duration::from_secs(1)).await;
    engine
}

#[tokio::test(start_paused = true)]
async fn a_change_no_search_can_find_asks_for_no_contract() {
    let engine = loaded(&[("mail", 100), ("files", 100)]).await;
    let before = engine.cell.read().await.clone();

    // A page connects: it has no process id, so the engine does not list it.
    for n in 0..5 {
        engine.set("default", "browser:1", &id("page", n), "first");
        engine.row(&id("page", n), "private", json!(true));
    }
    assert_eq!(engine.change().await, Ok(false));
    for n in 0..5 {
        engine.remove(&id("page", n));
    }
    assert_eq!(engine.change().await, Ok(false));

    engine.set("default", "mail", "mail::on-start", "first");
    engine.row("mail::on-start", "metadata", json!({ "internal": true }));
    assert_eq!(engine.change().await, Ok(false));
    engine.row(&id("mail", 3), "observer_count", json!(7));
    assert_eq!(engine.change().await, Ok(false));
    // Left out of every search by its id.
    engine.set("default", "mail", "mail::on-config-change", "first");
    assert_eq!(engine.change().await, Ok(false));

    assert_eq!(engine.asked(), BTreeSet::new());
    assert_eq!(engine.state().lists, 6);
    assert_eq!(*engine.cell.read().await, before);
    assert_eq!(engine.cell.state(), CatalogState::default());
}

#[tokio::test(start_paused = true)]
async fn a_page_that_opens_and_closes_costs_no_contract_of_thousands() {
    let page = async |engine: &Engine| {
        engine.change().await.unwrap();
        engine.state().batches.clear();
        engine.set("default", "browser:1", "page::on-event", "first");
        engine.row("page::on-event", "private", json!(true));
        engine.change().await.unwrap();
        engine.remove("page::on-event");
        engine.change().await.unwrap();
        engine.state().batches.len()
    };
    let engine = Engine::new(&[("mail", 2_000), ("files", 2_300)]);
    assert_eq!(page(&engine).await, 0);
    // What every change costs without the list of workers.
    let engine = Engine::new(&[("mail", 2_000), ("files", 2_300)]);
    engine.state().workers = None;
    assert_eq!(
        page(&engine).await,
        2 * 4_300usize.div_ceil(CATALOG_INFO_BATCH)
    );
}

#[tokio::test(start_paused = true)]
async fn only_a_new_renamed_or_described_function_is_read() {
    let engine = loaded(&[("mail", 100), ("files", 100)]).await;
    let one = |id: &str| BTreeSet::from([id.to_string()]);

    engine.set("default", "mail", "mail::new", "first");
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), one("mail::new"));

    engine.remove("mail::new");
    engine.set("default", "mail", "mail::renamed", "first");
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), one("mail::renamed"));
    assert_eq!(engine.parameter("mail::new").await, None);

    engine.remove("mail::renamed");
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), BTreeSet::new());
    assert_eq!(engine.cell.read().await.len(), 200);

    let described = id("files", 7);
    engine.row(&described, "description", json!("Does something else."));
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), one(&described));
    let catalog = engine.cell.read().await.clone();
    let row = catalog.iter().find(|row| row.name == described).unwrap();
    assert_eq!(row.description, "Does something else.");
    assert_eq!(catalog.len(), 200);
}

#[tokio::test(start_paused = true)]
async fn a_worker_with_a_new_connection_has_its_functions_read_again() {
    let engine = loaded(&[("mail", 100), ("files", 100)]).await;
    // No list without its functions was seen, and their rows are the same.
    engine.connect("default", "mail");
    engine.set("default", "mail", &id("mail", 40), "second");
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), ids("mail", 0..100));
    assert_eq!(engine.parameter(&id("mail", 40)).await.unwrap(), "second");

    // A worker inside the engine keeps its id, but not the time.
    engine.set("default", "files", &id("files", 40), "second");
    for row in engine.state().workers.as_mut().unwrap() {
        if row["name"] == "files" {
            row["connected_at_ms"] = json!(2_000);
        }
    }
    assert_eq!(engine.change().await, Ok(true));
    assert_eq!(engine.asked(), ids("files", 0..100));
    assert_eq!(engine.parameter(&id("files", 40)).await.unwrap(), "second");
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_restarted_has_everything_read_once() {
    let engine = loaded(&[("mail", 100), ("files", 100)]).await;
    engine.connect("default", "mail");
    engine.connect("default", "files");
    engine.change().await.unwrap();
    assert_eq!(engine.asked().len(), 200);
    engine.change().await.unwrap();
    assert_eq!(engine.asked(), BTreeSet::new());
}

#[tokio::test(start_paused = true)]
async fn another_schema_on_the_same_connection_is_found_in_half_an_hour() {
    let engine = loaded(&[("mail", 2_000), ("files", 2_300)]).await;
    let start = Instant::now();
    tokio::time::sleep(AN_HOUR).await;
    assert_eq!(engine.asked(), BTreeSet::new(), "read without a change");

    for worker in ["files", "mail"] {
        engine.set("default", worker, &id(worker, 1_999), "second");
    }
    assert_eq!(engine.change().await, Ok(false));
    assert_eq!(engine.asked(), BTreeSet::new());
    // Pages keep coming and going.
    for n in 0..30 {
        tokio::time::sleep(DOUBT_PAUSE).await;
        engine.row(&id("mail", 0), "observer_count", json!(n));
        engine.change().await.unwrap();
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    for worker in ["files", "mail"] {
        let parameter = engine.parameter(&id(worker, 1_999)).await;
        assert_eq!(parameter.unwrap(), "second");
    }

    // Spread out: at most five batches a minute.
    let mut minutes: BTreeMap<u64, usize> = BTreeMap::new();
    for (at, _, ids) in &engine.state().batches {
        assert!(ids.len() <= CATALOG_INFO_BATCH);
        *minutes.entry((*at - start).as_secs() / 60).or_default() += 1;
    }
    assert!(minutes.values().all(|batches| *batches <= 5), "{minutes:?}");

    // Without another change each is read once more at most, then none.
    engine.asked();
    tokio::time::sleep(AN_HOUR).await;
    let batches = engine.state().batches.len();
    assert!(batches <= 5 * 30, "{batches}");
    engine.asked();
    tokio::time::sleep(AN_HOUR).await;
    assert_eq!(engine.asked(), BTreeSet::new());
}

#[tokio::test(start_paused = true)]
async fn a_contract_in_doubt_that_gets_no_answer_stays_and_does_not_hold_up_others() {
    let engine = loaded(&[("mail", 400)]).await;
    let (silent, other) = (id("mail", 0), id("mail", 399));
    engine.state().silent = vec![silent.clone()];
    for id in [&silent, &other] {
        engine.set("default", "mail", id, "second");
    }
    // Every minute something changes, so all of them stay in doubt.
    let minutes = async |minutes: usize| {
        for n in 0..minutes {
            engine.row(&id("mail", 5), "observer_count", json!(n));
            engine.change().await.unwrap();
            tokio::time::sleep(DOUBT_PAUSE).await;
        }
    };
    minutes(31).await;
    assert_eq!(engine.parameter(&silent).await.unwrap(), "first");
    assert_eq!(engine.parameter(&other).await.unwrap(), "second");
    assert_eq!(engine.cell.state(), CatalogState::default());
    engine.state().silent.clear();
    minutes(31).await;
    assert_eq!(engine.parameter(&silent).await.unwrap(), "second");
}

#[tokio::test(start_paused = true)]
async fn contracts_in_doubt_are_read_while_a_retry_waits() {
    let engine = loaded(&[("mail", 100)]).await;
    // A new function never gets an answer. Meanwhile another schema.
    engine.set("default", "mail", "mail::new", "first");
    engine.state().silent = vec!["mail::new".into()];
    engine.set("default", "mail", &id("mail", 40), "second");
    engine.change().await.unwrap();
    // The pass of 320 s waits.
    tokio::time::sleep(Duration::from_secs(400)).await;
    assert_eq!(engine.parameter(&id("mail", 40)).await.unwrap(), "second");
    let state = engine.cell.state();
    assert_eq!((state.missing, state.retried), (1, true));
    // The passes after it keep what was read since.
    engine.state().silent.clear();
    tokio::time::sleep(AN_HOUR).await;
    assert_eq!(engine.parameter("mail::new").await.unwrap(), "first");
    assert_eq!(engine.parameter(&id("mail", 40)).await.unwrap(), "second");
    assert_eq!(engine.cell.state(), CatalogState::default());
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_change_keeps_its_contract_and_is_the_only_one_retried() {
    let engine = loaded(&[("mail", 100), ("files", 100)]).await;
    engine.connect("default", "mail");
    engine.set("default", "mail", &id("mail", 40), "second");
    engine.set("default", "mail", "mail::new", "first");
    engine.state().silent = vec![id("mail", 40), "mail::new".into()];
    // The contracts that were read are the same as before.
    assert_eq!(engine.change().await, Ok(false));
    assert_eq!(engine.parameter(&id("mail", 40)).await.unwrap(), "first");
    assert_eq!(engine.cell.state().missing, 1);

    // The change of a page does not make it forget them.
    engine.asked();
    engine.row(&id("files", 0), "observer_count", json!(1));
    engine.change().await.unwrap();
    let asked = engine.asked();
    assert!(asked.contains("mail::new") && asked.contains(&id("mail", 40)));
    assert!(asked.iter().all(|id| id.starts_with("mail::")), "{asked:?}");

    engine.state().silent.clear();
    tokio::time::sleep(RETRY_PAUSE + Duration::from_secs(1)).await;
    assert_eq!(engine.parameter(&id("mail", 40)).await.unwrap(), "second");
    assert_eq!(engine.parameter("mail::new").await.unwrap(), "first");
    assert_eq!(engine.cell.state(), CatalogState::default());
    engine.asked();
    engine.change().await.unwrap();
    assert_eq!(engine.asked(), BTreeSet::new());
}

#[tokio::test(start_paused = true)]
async fn a_first_load_that_breaks_off_goes_on_with_what_is_missing() {
    let engine = Engine::new(&[("mail", 600)]);
    engine.state().stalls_after = Some(1);
    engine.change().await.unwrap();
    assert_eq!(engine.cell.state().missing, 600 - CATALOG_INFO_BATCH);
    engine.asked();
    engine.state().stalls_after = None;
    engine.change().await.unwrap();
    assert_eq!(engine.asked(), ids("mail", CATALOG_INFO_BATCH..600));
    assert_eq!(engine.cell.read().await.len(), 600);
}

#[tokio::test(start_paused = true)]
async fn a_function_that_was_not_found_is_read_at_the_next_change() {
    let engine = loaded(&[("mail", 100)]).await;
    let gone = id("mail", 40);
    // In doubt, and gone when it is read; the change that says so comes later.
    engine.change().await.unwrap();
    let (row, parameter) = engine.state().functions[&("default".into(), gone.clone())].clone();
    engine.remove(&gone);
    tokio::time::sleep(AN_HOUR).await;
    assert_eq!(engine.parameter(&gone).await, None);
    engine.asked();
    let pair = ("default".to_string(), gone.clone());
    engine.state().functions.insert(pair, (row, parameter));
    engine.change().await.unwrap();
    assert_eq!(engine.asked(), BTreeSet::from([gone.clone()]));
    assert_eq!(engine.parameter(&gone).await.unwrap(), "first");
}

#[tokio::test(start_paused = true)]
async fn everything_is_read_when_the_engine_does_not_tell_connections_apart() {
    let all = |engine: &Engine| engine.asked().len();
    // No list of workers.
    let engine = Engine::new(&[("mail", 100), ("files", 100)]);
    engine.state().workers = None;
    for _ in 0..2 {
        engine.change().await.unwrap();
        assert_eq!(all(&engine), 200);
    }
    // Another change after that needs no reads in between.
    tokio::time::sleep(AN_HOUR).await;
    assert_eq!(all(&engine), 0);

    // One without ids, and one without times.
    for field in ["id", "connected_at_ms"] {
        let engine = Engine::new(&[("mail", 100), ("files", 100)]);
        for row in engine.state().workers.as_mut().unwrap() {
            row.as_object_mut().unwrap().remove(field);
        }
        for _ in 0..2 {
            engine.change().await.unwrap();
            assert_eq!(all(&engine), 200, "{field}");
        }
    }

    // Two workers of one name, and one that is not listed: only theirs.
    let engine = loaded(&[("mail", 100), ("files", 100), ("web", 100)]).await;
    {
        let mut state = engine.state();
        let workers = state.workers.as_mut().unwrap();
        workers.retain(|row| row["name"] != "web");
        let mut twin = workers[0].clone();
        assert_eq!(twin["name"], "mail");
        twin["id"] = json!("another");
        workers.push(twin);
    }
    for _ in 0..2 {
        engine.change().await.unwrap();
        let asked = engine.asked();
        assert_eq!(asked.len(), 200);
        assert!(!asked.contains(&id("files", 0)));
    }
}

#[tokio::test(start_paused = true)]
async fn the_same_id_in_two_namespaces_is_told_apart() {
    let engine = Engine::new(&[]);
    for (namespace, parameter) in [("alpha", "one"), ("proj", "two")] {
        engine.connect(namespace, "ops");
        engine.set(namespace, "ops", "ops::run", parameter);
    }
    engine.change().await.unwrap();
    engine.asked();

    // The worker of one of them connects again, with another contract.
    engine.connect("proj", "ops");
    engine.set("proj", "ops", "ops::run", "three");
    assert_eq!(engine.change().await, Ok(true));
    let batches = std::mem::take(&mut engine.state().batches);
    let namespaces: Vec<&str> = batches.iter().map(|(_, ns, _)| ns.as_str()).collect();
    assert_eq!(namespaces, ["proj"]);
    assert_eq!(
        engine.parameter_in("alpha", "ops::run").await.unwrap(),
        "one"
    );
    assert_eq!(
        engine.parameter_in("proj", "ops::run").await.unwrap(),
        "three"
    );
}
