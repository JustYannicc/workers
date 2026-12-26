//! What a function is given: the call as it came, and what is read out of it.

use schemars::JsonSchema;
use schemars::r#gen::SchemaGenerator;
use schemars::schema::Schema;
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::asks::Asks;
use crate::canonical::arguments;

/// A call of a handler, and the same as it came: a person's yes is to that, not
/// to what a struct keeps of it. To the outside it is a `T`. Nobody can change one
/// of the two without the other.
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

impl<'de, T: DeserializeOwned> Deserialize<'de> for Whole<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let given = Value::deserialize(d)?;
        let call = serde_json::from_value(given.clone()).map_err(D::Error::custom)?;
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

impl<'de, A: DeserializeOwned, N: DeserializeOwned> Deserialize<'de> for Call<A, N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Taken apart here: serde lets a flattened struct take any field.
        let mut act = arguments(&Value::deserialize(d)?);
        let now = act.as_object_mut().and_then(|fields| fields.remove("now"));
        let now = now.ok_or_else(|| D::Error::custom("missing field `now`"))?;
        let unread = |error: serde_json::Error| D::Error::custom(unnamed(&error.to_string()));
        Ok(Self {
            act: serde_json::from_value(act).map_err(unread)?,
            now: serde_json::from_value(now).map_err(unread)?,
        })
    }
}

/// A field that isn't taken is not repeated: errors go into the traces.
fn unnamed(said: &str) -> String {
    match said.split_once("`, expected ") {
        Some((field, expected)) if field.starts_with("unknown field `") => {
            format!("a field is in the call that is not taken; expected {expected}")
        }
        _ => said.to_string(),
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
    fn the_call_is_kept_as_it_came() {
        let given = json!({ "item": "tea", "now": { "price": 3 }, "_caller_worker_id": "w_1" });
        let whole: Whole<Call<Order, Shop>> = serde_json::from_value(given.clone()).unwrap();
        assert_eq!(whole.given, given);
        assert_eq!(whole.call.act.item, "tea");
    }
}
