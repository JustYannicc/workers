//! For a worker's tests: an approval gate that keeps one yes and signs its answer,
//! the parts of a call, and which of them the line leaves out.

use std::collections::BTreeSet;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{Ed25519KeyPair, KeyPair};
use schemars::r#gen::SchemaSettings;
use serde_json::{Value, json};

use crate::asks::{Asks, describe};
use crate::call::CallOf;
use crate::canonical::{arguments, canonical_json, digest};
use crate::key::pem;

/// The function that a worker calls here.
pub const CONSUME: &str = "approval::receipt::consume";
const NOW: i64 = 1_766_700_000_000;

/// How it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A person allowed the call that is kept, and saw all of it.
    Signs,
    /// The same, signed by somebody else.
    Forges,
    /// The same, not signed.
    SignsNothing,
    /// A person allowed it who was shown a part.
    ShowsPart,
    /// Nobody allowed it.
    SaysNo,
}

/// A gate with a key of its own, which is no secret.
pub struct Gate {
    how: How,
    kept: Option<(String, Value)>,
    /// What it was asked since the last yes.
    pub asked: Vec<Value>,
}

fn key(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("any 32 bytes are a seed")
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            how: How::SaysNo,
            kept: None,
            asked: Vec::new(),
        }
    }
}

impl Gate {
    /// Writes its public key where [`KEY_ENV`](crate::KEY_ENV) can name it.
    pub fn write_key(file: &Path) -> std::io::Result<()> {
        std::fs::write(file, pem(key(7).public_key().as_ref()))
    }

    /// A person decided on this call in `session`.
    pub fn decides(&mut self, how: How, session: &str, call: &Value) {
        self.how = how;
        self.asked.clear();
        self.kept = Some((session.to_string(), arguments(call)));
    }

    /// Whether the yes is still there.
    pub fn has_a_yes(&self) -> bool {
        self.kept.is_some()
    }

    /// The answer to a call of [`CONSUME`].
    pub fn answer(&mut self, asked: &Value) -> Value {
        self.asked.push(asked.clone());
        let no = |why: &str| json!({ "approved": false, "refused": why });
        let Some((session, call)) = self.kept.as_ref().filter(|_| self.how != How::SaysNo) else {
            return no("no_allow");
        };
        if asked["session_id"] != session.as_str() || asked["arguments"] != *call {
            return no("arguments_changed");
        }
        if self.how == How::ShowsPart {
            return no("not_shown_whole");
        }
        self.kept = None;
        let text = canonical_json(&json!({
            "v": 1, "approved": true, "consumed_at": NOW, "shown_whole": true,
            "nonce": asked["nonce"], "session_id": asked["session_id"],
            "function_id": asked["function_id"], "namespace": null,
            "arguments_digest": digest(&asked["arguments"]),
        }));
        let signer = key(if self.how == How::Forges { 8 } else { 7 });
        let mut answer = json!({
            "approved": true, "decided_at": NOW, "consumed_at": NOW, "shown_whole": true
        });
        if self.how != How::SignsNothing {
            answer["signature"] = json!(STANDARD.encode(signer.sign(text.as_bytes())));
        }
        answer
    }
}

/// Every part of what `schema`, the schema of a call, takes: `now.person.id`, a
/// list as `now.keeps`, and what each of its entries has as `now.keeps[].role`.
/// What can be left out is gone into like the rest.
pub fn parts(schema: &Value) -> BTreeSet<String> {
    fn walk(of: &Value, root: &Value, at: &str, found: &mut BTreeSet<String>) {
        if let Some(to) = of["$ref"].as_str() {
            let to = root.pointer(to.trim_start_matches('#'));
            return walk(to.expect("a definition"), root, at, found);
        }
        for group in ["allOf", "anyOf", "oneOf"] {
            for one in of[group].as_array().into_iter().flatten() {
                if one["type"] != "null" {
                    walk(one, root, at, found);
                }
            }
        }
        if let Some(fields) = of["properties"].as_object() {
            for (name, field) in fields {
                let dot = if at.is_empty() { "" } else { "." };
                walk(field, root, &format!("{at}{dot}{name}"), found);
            }
        } else if of["type"].is_string() || of["type"].is_array() || of["enum"].is_array() {
            found.insert(at.to_string());
        }
        if of["items"].is_object() {
            let mut inside = BTreeSet::new();
            walk(&of["items"], root, &format!("{at}[]"), &mut inside);
            // A list of plain values is one part.
            inside.remove(&format!("{at}[]"));
            found.extend(inside);
        }
    }
    let mut found = BTreeSet::new();
    walk(schema, schema, "", &mut found);
    found
}

/// The parts in which two calls are not the same, by the names of [`parts`].
fn between(one: &Value, other: &Value, at: &str, found: &mut BTreeSet<String>) {
    match (one, other) {
        (Value::Object(one), Value::Object(other)) => {
            let names: BTreeSet<&String> = one.keys().chain(other.keys()).collect();
            for name in names {
                let value = |all: &serde_json::Map<String, Value>| {
                    all.get(name).cloned().unwrap_or_default()
                };
                let dot = if at.is_empty() { "" } else { "." };
                between(
                    &value(one),
                    &value(other),
                    &format!("{at}{dot}{name}"),
                    found,
                );
            }
        }
        (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
            for (one, other) in one.iter().zip(other) {
                between(one, other, &format!("{at}[]"), found);
            }
        }
        _ if one != other => {
            found.insert(at.to_string());
        }
        _ => {}
    }
}

/// Which parts of a call of `F` a person doesn't read: a part that changes nothing
/// in the line and is not in `held`, with the reason why it needn't be there.
/// `samples` are calls that differ from `plain` in one part each, beside those in
/// `held`. A test asserts that there is nothing; a new part without a sample is
/// named too.
pub fn unshown<F: Asks>(plain: &Value, samples: &[Value], held: &[(&str, &str)]) -> Vec<String> {
    let schema = SchemaSettings::draft07().into_generator();
    let schema = serde_json::to_value(schema.into_root_schema_for::<CallOf<F>>());
    let all = parts(&schema.expect("a schema is JSON"));
    let line = |call: &Value| {
        let said = describe::<F>(call.clone());
        said["summary"].as_str().unwrap_or_default().to_string()
    };
    let no = format!("{}: refused", F::SERVICE);
    let mut problems = Vec::new();
    let mut shown = BTreeSet::new();
    let first = line(plain);
    if first.starts_with(&no) {
        problems.push(format!("the plain call is refused: {first}"));
    }
    let is_held = |part: &String| held.iter().any(|(name, _)| name == part);
    for sample in samples {
        let mut differs = BTreeSet::new();
        between(plain, sample, "", &mut differs);
        differs.retain(|part| !is_held(part));
        let said = line(sample);
        let names: Vec<_> = differs.iter().cloned().collect();
        let [part] = &names[..] else {
            problems.push(format!("a sample differs in {names:?} and not in one part"));
            continue;
        };
        if said.starts_with(&no) {
            problems.push(format!("the sample for {part} is refused: {said}"));
        } else if said == first {
            problems.push(format!("{part} changes nothing in the line"));
        } else {
            shown.insert(part.clone());
        }
    }
    for (name, why) in held {
        if !all.contains(*name) || why.is_empty() {
            problems.push(format!("{name} is held, and is no part or has no reason"));
        }
    }
    for part in all.iter().filter(|part| !is_held(part)) {
        if !shown.contains(part) {
            problems.push(format!("no sample shows {part}"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use iii_sdk::errors::Error;
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::asks::{Approved, Mark, Wrong};

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Act {
        item: String,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Now {
        price: u64,
        tags: Vec<String>,
        gifts: Vec<Gift>,
        from: Option<Gift>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Gift {
        name: String,
    }

    struct Order;

    impl Asks for Order {
        const ID: &'static str = "shop::order";
        const DESCRIBE: &'static str = "shop::order::describe";
        const MARK: Mark = Mark::Sends;
        const SERVICE: &'static str = "Shop";
        type With = ();
        type Act = Act;
        type Now = Now;
        type Done = ();

        fn wrong(act: &Act, _: &Now) -> Option<Wrong> {
            (act.item == "nothing").then(|| ("nothing", "That is nothing.".into()))
        }
        // It forgets the price.
        fn line(act: &Act, now: &Now) -> Option<String> {
            let gifts: Vec<&str> = now.gifts.iter().map(|gift| gift.name.as_str()).collect();
            Some(format!("Shop: {} with {gifts:?}", act.item))
        }
        async fn look(_: &(), _: &Act) -> Result<Now, Error> {
            unreachable!("nobody allowed anything here")
        }
        async fn act(_: &(), _: Approved<'_, Self>) -> Result<(), Error> {
            unreachable!("nobody allowed anything here")
        }
    }

    fn call(item: &str, price: u64, gifts: &[&str]) -> Value {
        let gifts: Vec<Value> = gifts.iter().map(|name| json!({ "name": name })).collect();
        json!({
            "item": item,
            "now": { "price": price, "tags": [], "gifts": gifts, "from": null }
        })
    }

    #[test]
    fn each_part_has_a_name_also_inside_a_list() {
        let schema = SchemaSettings::draft07().into_generator();
        let schema = schema.into_root_schema_for::<CallOf<Order>>();
        let found: Vec<String> = parts(&serde_json::to_value(schema).unwrap())
            .into_iter()
            .collect();
        assert_eq!(
            found,
            [
                "item",
                "now.from.name",
                "now.gifts",
                "now.gifts[].name",
                "now.price",
                "now.tags"
            ]
        );
    }

    #[test]
    fn what_a_person_does_not_read_is_named() {
        let plain = call("tea", 3, &["cup"]);
        let samples = [
            call("milk", 3, &["cup"]),
            call("tea", 4, &["cup"]),
            call("tea", 3, &["pot"]),
            call("tea", 3, &["cup", "pot"]),
            call("nothing", 3, &["cup"]),
            call("milk", 4, &["cup"]),
        ];
        let held = [("now.from.name", "compared"), ("now.odd", "")];
        assert_eq!(
            unshown::<Order>(&plain, &samples, &held),
            [
                "now.price changes nothing in the line",
                "the sample for item is refused: Shop: refused, whatever you say. That is nothing.",
                "a sample differs in [\"item\", \"now.price\"] and not in one part",
                "now.odd is held, and is no part or has no reason",
                "no sample shows now.price",
                "no sample shows now.tags",
            ]
        );
    }
}
