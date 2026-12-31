//! What a function is given: the call as it came, and what is read out of it.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use schemars::r#gen::{SchemaGenerator, SchemaSettings};
use schemars::schema::Schema;
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use serde_path_to_error::{Path, Segment};

use crate::asks::Asks;
use crate::canonical::arguments;

/// A call of a handler, and the same as it came: a person's yes is to that, not
/// to what a struct keeps of it. To the outside it is a `T`, which is read without
/// what the engine adds, so a `T` can refuse fields that it doesn't know. Nobody can
/// change one of the two without the other. Where a type words an error by itself, it
/// never repeats what it was given.
pub struct Whole<T> {
    call: T,
    given: Value,
}

impl<T> Whole<T> {
    pub fn call(&self) -> &T {
        &self.call
    }

    /// Only without a [`Yes`](crate::Yes) to it, which ends with this.
    pub fn into_call(self) -> T {
        self.call
    }

    pub(crate) fn given(&self) -> &Value {
        &self.given
    }
}

impl<'de, T: DeserializeOwned + JsonSchema> Deserialize<'de> for Whole<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let given = Value::deserialize(d)?;
        let call = read("", arguments(&given)).map_err(D::Error::custom)?;
        Ok(Self { call, given })
    }
}

impl<T: JsonSchema> JsonSchema for Whole<T> {
    fn is_referenceable() -> bool {
        T::is_referenceable()
    }
    fn schema_name() -> String {
        T::schema_name()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        T::json_schema(generator)
    }
}

/// What to do, and beside it what is so now. Both refuse a field they don't take
/// ([`loose_parts`](crate::loose_parts) finds one that doesn't).
#[derive(Debug, JsonSchema)]
#[schemars(rename = "{A}")]
pub struct Call<A, N> {
    #[serde(flatten)]
    pub act: A,
    /// What is so now, as it was read. Your person reads it, and it is read again
    /// after they said yes: where anything is otherwise by then, nothing is done.
    pub now: N,
}

/// The call of a function that asks.
pub type CallOf<F> = Call<<F as Asks>::Act, <F as Asks>::Now>;

impl<'de, A, N> Deserialize<'de> for Call<A, N>
where
    A: DeserializeOwned + JsonSchema,
    N: DeserializeOwned + JsonSchema,
{
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Taken apart here: serde lets a flattened struct take any field.
        let mut act = arguments(&Value::deserialize(d)?);
        let now = act.as_object_mut().and_then(|fields| fields.remove("now"));
        let missing = || D::Error::custom(format!("{UNREAD}the field `now` is missing"));
        Ok(Self {
            now: read("now", now.ok_or_else(missing)?).map_err(D::Error::custom)?,
            act: read("", act).map_err(D::Error::custom)?,
        })
    }
}

/// How each error of [`read`] begins.
const UNREAD: &str = "The call can't be read: ";

/// Reads a `T` out of what a call has at `place`. An error goes into the traces of
/// both workers, whatever they keep out of them. So it says where something is wrong
/// and what was expected there, and nothing of what was given.
fn read<T: DeserializeOwned + JsonSchema>(place: &str, given: Value) -> Result<T, String> {
    serde_path_to_error::deserialize(given).map_err(|error| {
        let said = error.inner().to_string();
        if said.starts_with(UNREAD) {
            return said;
        }
        let names = names_of::<T>();
        let what = what_is_wrong(&said, &names);
        match place_in(place, error.path(), &names).as_str() {
            "" => format!("{UNREAD}{what}"),
            place => format!("{UNREAD}{place}: {what}"),
        }
    })
}

/// Every field that a `T` has, also inside of its parts.
fn names_of<T: JsonSchema>() -> BTreeSet<String> {
    fn walk(schema: &Value, names: &mut BTreeSet<String>) {
        match schema {
            Value::Object(parts) => {
                let fields = parts.get("properties").and_then(Value::as_object);
                names.extend(fields.into_iter().flatten().map(|(name, _)| name.clone()));
                parts.values().for_each(|part| walk(part, names));
            }
            Value::Array(parts) => parts.iter().for_each(|part| walk(part, names)),
            _ => {}
        }
    }
    let schema = SchemaSettings::draft07().into_generator();
    let schema = serde_json::to_value(schema.into_root_schema_for::<T>());
    let mut names = BTreeSet::new();
    walk(&schema.unwrap_or_default(), &mut names);
    names
}

/// `now.keeps[].role`. A name that the type doesn't have is the caller's own and is
/// left out.
fn place_in(place: &str, path: &Path, names: &BTreeSet<String>) -> String {
    let mut place = place.to_string();
    for segment in path {
        match segment {
            Segment::Seq { .. } => place.push_str("[]"),
            Segment::Map { key } if names.contains(key) => {
                if !place.is_empty() {
                    place.push('.');
                }
                place.push_str(key);
            }
            _ => {}
        }
    }
    place
}

/// What serde said, without the part that repeats what was given. What was expected
/// is always the last of it. Of an error that a type words by itself nobody can tell
/// what is in it.
fn what_is_wrong(said: &str, names: &BTreeSet<String>) -> String {
    let missing = said.strip_prefix("missing field `");
    if let Some(name) = missing.and_then(|rest| rest.strip_suffix('`'))
        && names.contains(name)
    {
        return format!("the field `{name}` is missing");
    }
    let what = match said {
        _ if said.starts_with("unknown field `") => "a field that is not taken",
        _ if said.starts_with("unknown variant `") => "a value that is not taken",
        _ if said.starts_with("invalid value: ") => "a value that is not taken",
        _ if said.starts_with("invalid type: ") => "a value of another kind",
        _ if said.starts_with("invalid length ") => "another number of values",
        _ => return "it is not what this function takes there".into(),
    };
    match said.rsplit_once(", ") {
        Some((_, end)) if end.starts_with("there are no ") => what.into(),
        _ => match said.rsplit_once(", expected ") {
            Some((_, expected)) => format!("{what}, expected {expected}"),
            None => what.into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Order {
        item: String,
    }

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Shop {
        price: u64,
    }

    fn read(given: Value) -> Result<Call<Order, Shop>, String> {
        serde_json::from_value(given).map_err(|error| error.to_string())
    }

    #[test]
    fn a_call_takes_what_it_says_and_nothing_else() {
        let call = read(json!({
            "item": "tea", "now": { "price": 3 }, "_caller_worker_id": "w_1"
        }));
        let call = call.unwrap();
        assert_eq!((call.act.item.as_str(), call.now.price), ("tea", 3));
        for wrong in [
            json!({ "item": "tea", "SECRET": 1, "now": { "price": 3 } }),
            json!({ "item": "tea", "now": { "price": 3, "SECRET": 1 } }),
            json!({ "item": "tea", "now": { "price": 3, "_caller_worker_id": "SECRET" } }),
        ] {
            let said = read(wrong).unwrap_err();
            assert!(
                said.contains("not taken") && !said.contains("SECRET"),
                "{said}"
            );
        }
        assert!(
            read(json!({ "item": "tea" }))
                .unwrap_err()
                .contains("`now`")
        );
        assert!(
            read(json!({ "now": { "price": 3 } }))
                .unwrap_err()
                .contains("`item`")
        );
        assert!(read(json!(["tea"])).is_err());
    }

    #[test]
    fn a_struct_that_refuses_other_fields_takes_what_the_engine_delivers() {
        let given = json!({ "item": "tea", "_caller_worker_id": "w_1" });
        let whole: Whole<Order> = serde_json::from_value(given.clone()).unwrap();
        assert_eq!((whole.call().item.as_str(), &whole.given), ("tea", &given));
        let misspelt = json!({ "itm": "tea", "_caller_worker_id": "w_1" });
        assert!(serde_json::from_value::<Whole<Order>>(misspelt).is_err());
        // Only the outermost one is the engine's.
        let inside = json!({ "price": 1, "in": { "_caller_worker_id": "w_1" } });
        assert!(serde_json::from_value::<Whole<Shop>>(inside).is_err());
    }

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(rename_all = "lowercase")]
    #[allow(dead_code)]
    enum Kind {
        Tea,
        Milk,
    }

    /// Words its error by itself, with what it was given.
    #[derive(Debug, Default, JsonSchema)]
    struct Own(#[allow(dead_code)] String);

    impl<'de> Deserialize<'de> for Own {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let given = String::deserialize(d)?;
            Err(D::Error::custom(format!("{given} is wrong, expected more")))
        }
    }

    #[derive(Debug, Default, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields, default)]
    #[allow(dead_code)]
    struct Parts {
        kind: Option<Kind>,
        list: Vec<Shop>,
        map: std::collections::BTreeMap<String, u64>,
        own: Own,
    }

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Nothing {}

    #[test]
    fn an_error_says_where_and_what_was_expected_and_never_what_was_given() {
        for (given, wants) in [
            (
                json!({ "kind": "SECRET" }),
                "kind: a value that is not taken, expected `tea` or `milk`",
            ),
            (
                json!({ "list": [{ "price": "SECRET, expected SECRET" }] }),
                "list[].price: a value of another kind, expected u64",
            ),
            (
                json!({ "list": [{ "price": -77 }] }),
                "list[].price: a value that is not taken, expected u64",
            ),
            (
                json!({ "list": [{}] }),
                "list[]: the field `price` is missing",
            ),
            (
                json!({ "map": { "SECRET": "SECRET" } }),
                "map: a value of another kind, expected u64",
            ),
            (
                json!({ "own": "SECRET" }),
                "own: it is not what this function takes there",
            ),
            (
                json!({ "SECRET": 1 }),
                "a field that is not taken, expected one of `kind`, `list`, `map`, `own`",
            ),
            (
                json!({ "list": [{ "SECRET, expected SECRET": 1 }] }),
                "list[]: a field that is not taken, expected `price`",
            ),
        ] {
            let error = serde_json::from_value::<Whole<Parts>>(given).map(|_| ());
            let said = error.unwrap_err().to_string();
            assert_eq!(said, format!("{UNREAD}{wants}"));
        }
        let odd = json!({ "SECRET, expected SECRET": 1 });
        let error = serde_json::from_value::<Whole<Nothing>>(odd).map(|_| ());
        let said = error.unwrap_err().to_string();
        assert_eq!(said, format!("{UNREAD}a field that is not taken"));
        // Through the parts of a call, where it stands in the whole of it.
        for (given, wants) in [
            (
                json!({ "item": "tea", "now": { "price": "SECRET" } }),
                "now.price: a value of another kind, expected u64",
            ),
            (
                json!({ "item": ["SECRET"], "now": { "price": 3 } }),
                "item: a value of another kind, expected a string",
            ),
            (
                json!({ "item": "tea", "now": {} }),
                "now: the field `price` is missing",
            ),
        ] {
            let error = serde_json::from_value::<Whole<Call<Order, Shop>>>(given).map(|_| ());
            let said = error.unwrap_err().to_string();
            assert_eq!(said, format!("{UNREAD}{wants}"));
        }
    }

    #[test]
    fn the_call_is_kept_as_it_came() {
        let given = json!({ "item": "tea", "now": { "price": 3 }, "_caller_worker_id": "w_1" });
        let whole: Whole<Call<Order, Shop>> = serde_json::from_value(given.clone()).unwrap();
        assert_eq!(whole.given, given);
        assert_eq!(whole.call.act.item, "tea");
    }
}
