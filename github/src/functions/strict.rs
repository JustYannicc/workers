//! A call that says nothing the function does not take. Without this, a field
//! that is written wrong is left out in silence: the call does something else
//! than it says, and the line for the person is about something else too.

use schemars::JsonSchema;
use schemars::r#gen::SchemaGenerator;
use schemars::schema::Schema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::schema_of;

/// What the engine adds to every call.
const OF_THE_ENGINE: &str = "_caller_worker_id";

pub(crate) struct Strict<W>(pub W);

impl<'de, W: DeserializeOwned + JsonSchema> Deserialize<'de> for Strict<W> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut given = Value::deserialize(d)?;
        if let Some(fields) = given.as_object_mut() {
            fields.remove(OF_THE_ENGINE);
        }
        let schema = serde_json::to_value(schema_of::<W>()).map_err(D::Error::custom)?;
        if !takes(&schema, &schema, &given) {
            // The field itself is not repeated: errors go into the traces.
            let fields = schema["properties"].as_object();
            let names: Vec<&str> = fields.into_iter().flatten().map(|(k, _)| &**k).collect();
            return Err(D::Error::custom(format!(
                "a field is in the call that is not taken; there are: {}",
                names.join(", ")
            )));
        }
        serde_json::from_value(given)
            .map(Self)
            .map_err(D::Error::custom)
    }
}

/// The schema is the one of the call.
impl<W: JsonSchema> JsonSchema for Strict<W> {
    fn is_referenceable() -> bool {
        W::is_referenceable()
    }
    fn schema_name() -> String {
        W::schema_name()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        W::json_schema(generator)
    }
}

/// Whether every field in `given`, at any depth, is one of the schema. Whether
/// its value fits is for serde to say.
fn takes(root: &Value, schema: &Value, given: &Value) -> bool {
    if let Some(place) = schema["$ref"].as_str() {
        let name = place.rsplit('/').next().unwrap_or_default();
        return takes(root, &root["definitions"][name], given);
    }
    for list in ["anyOf", "allOf"] {
        if let Some(schemas) = schema[list].as_array() {
            let mut schemas = schemas.iter().filter(|s| s["type"] != "null");
            return schemas.any(|schema| takes(root, schema, given));
        }
    }
    match given {
        Value::Object(fields) => schema["properties"].as_object().is_none_or(|known| {
            fields.iter().all(|(name, value)| {
                known
                    .get(name)
                    .is_some_and(|schema| takes(root, schema, value))
            })
        }),
        Value::Array(all) => all.iter().all(|one| takes(root, &schema["items"], one)),
        _ => true,
    }
}
