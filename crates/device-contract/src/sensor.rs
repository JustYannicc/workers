use crate::Refusal::{AppNotInFront, NotAvailable, PermissionMissing};
use crate::hardware::choice;
use crate::{Ability, FunctionSpec, NoArguments, SENSOR_CHANGED, SENSOR_LIST, SENSOR_READ, schema};
use crate::{Choice, PartId};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use serde_json::{Value, json};

pub(super) const LIST: FunctionSpec = FunctionSpec {
    id: SENSOR_LIST,
    ability: Ability::Sensors,
    title: "List the sensors",
    description: "The sensors in the order set on this device and what they measure.",
    private: false,
    observable: false,
    refusals: &[PermissionMissing, AppNotInFront, NotAvailable],
    request: schema::<NoArguments>,
    response: schema::<Sensors>,
};

pub(super) const READ: FunctionSpec = FunctionSpec {
    id: SENSOR_READ,
    ability: Ability::Sensors,
    title: "Read a sensor",
    description: "Take one reading from the first available sensor in order.",
    private: false,
    observable: false,
    refusals: &[PermissionMissing, AppNotInFront, NotAvailable],
    request: schema::<ReadRequest>,
    response: schema::<Reading>,
};

pub(super) const CHANGED: FunctionSpec = FunctionSpec {
    id: SENSOR_CHANGED,
    ability: Ability::SensorEvents,
    title: "A reading changed",
    description: "Called by the app at most once a second per sensor when the reading changes.",
    private: true,
    observable: true,
    refusals: &[],
    request: schema::<Reading>,
    response: schema::<Reading>,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sensors {
    pub sensors: Vec<SensorInfo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SensorInfo {
    pub id: PartId,
    pub name: String,
    pub connected: bool,
    pub kind: SensorKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReadRequest {
    #[serde(
        default,
        deserialize_with = "choice",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Choice")]
    pub sensor: Option<Choice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SensorKind {
    Battery,
    Charging,
    Temperature,
    Humidity,
    Pressure,
    Light,
    Acceleration,
    Rotation,
    MagneticField,
    Steps,
    Proximity,
}

use SensorKind::*;

enum Scale {
    Percent,
    Switch,
    Degrees,
    Nonnegative,
    Count,
    Axes,
}

impl SensorKind {
    fn scale(self) -> (&'static str, Scale) {
        match self {
            Battery | Humidity => ("percent", Scale::Percent),
            Charging => ("0 or 1", Scale::Switch),
            Temperature => ("celsius", Scale::Degrees),
            Pressure => ("hectopascal", Scale::Nonnegative),
            Light => ("lux", Scale::Nonnegative),
            Acceleration => ("m/s2", Scale::Axes),
            Rotation => ("deg/s", Scale::Axes),
            MagneticField => ("microtesla", Scale::Axes),
            Steps => ("count", Scale::Count),
            Proximity => ("cm", Scale::Nonnegative),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reading {
    pub sensor_id: PartId,
    pub kind: SensorKind,
    pub unit: String,
    pub measured_at_ms: i64,
    #[serde(flatten)]
    pub measurement: Measurement,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Measurement {
    Scalar { value: f64 },
    Integer { value: u64 },
    Axes { values: [f64; 3] },
}

impl<'de> Deserialize<'de> for Reading {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Fields {
            sensor_id: PartId,
            kind: SensorKind,
            unit: String,
            measured_at_ms: i64,
            #[serde(default, deserialize_with = "present")]
            value: Option<Value>,
            #[serde(default, deserialize_with = "present")]
            values: Option<Value>,
        }
        fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
            Value::deserialize(d).map(Some)
        }
        let fields = Fields::deserialize(deserializer)?;
        let (unit, scale) = fields.kind.scale();
        if fields.unit != unit {
            return Err(D::Error::custom(format!("expected {unit}")));
        }
        let measurement = match (scale, fields.value, fields.values) {
            (Scale::Axes, None, Some(values)) => Measurement::Axes {
                values: serde_json::from_value(values).map_err(D::Error::custom)?,
            },
            (scale @ (Scale::Switch | Scale::Count), Some(n), None) => {
                let value = n
                    .as_u64()
                    .ok_or_else(|| D::Error::custom("expected a count"))?;
                if matches!(scale, Scale::Switch) && value > 1 {
                    return Err(D::Error::custom("expected 0 or 1"));
                }
                Measurement::Integer { value }
            }
            (scale, Some(n), None) => {
                let value = n
                    .as_f64()
                    .ok_or_else(|| D::Error::custom("expected a number"))?;
                let valid = match scale {
                    Scale::Percent => (0.0..=100.0).contains(&value),
                    Scale::Degrees => true,
                    Scale::Nonnegative => value >= 0.0,
                    _ => false,
                };
                if !valid {
                    return Err(D::Error::custom("wrong value for this sensor"));
                }
                Measurement::Scalar { value }
            }
            _ => return Err(D::Error::custom("give one value or three axes")),
        };
        Ok(Self {
            sensor_id: fields.sensor_id,
            kind: fields.kind,
            unit: fields.unit,
            measured_at_ms: fields.measured_at_ms,
            measurement,
        })
    }
}

impl JsonSchema for Reading {
    fn schema_name() -> String {
        "Reading".into()
    }

    fn json_schema(generator: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        let kinds = [
            Battery,
            Charging,
            Temperature,
            Humidity,
            Pressure,
            Light,
            Acceleration,
            Rotation,
            MagneticField,
            Steps,
            Proximity,
        ];
        let variants = kinds.map(|kind| {
            let (unit, scale) = kind.scale();
            let (field, other) = if matches!(scale, Scale::Axes) {
                ("values", "value")
            } else {
                ("value", "values")
            };
            let shape = match scale {
                Scale::Percent => json!({"type":"number", "minimum":0, "maximum":100}),
                Scale::Switch => json!({"type":"integer", "minimum":0, "maximum":1}),
                Scale::Degrees => json!({"type":"number"}),
                Scale::Nonnegative => json!({"type":"number", "minimum":0}),
                Scale::Count => json!({"type":"integer", "minimum":0}),
                Scale::Axes => json!({
                    "type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3
                }),
            };
            json!({
                "properties": {"kind":{"enum":[kind]}, "unit":{"enum":[unit]}, (field):shape},
                "required": [field], "not": {"required":[other]}
            })
        });
        serde_json::from_value(json!({
            "type": "object",
            "properties": {
                "sensor_id": generator.subschema_for::<PartId>(),
                "measured_at_ms": generator.subschema_for::<i64>(),
            },
            "required": ["kind", "measured_at_ms", "sensor_id", "unit"],
            "oneOf": variants,
        }))
        .expect("sensor schema")
    }
}
