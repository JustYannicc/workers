use crate::Refusal::{AppNotInFront, NotAvailable, PermissionMissing};
use crate::{Ability, FunctionSpec, HARDWARE_LIST, NoArguments, schema};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de::Error};

pub(super) const LIST: FunctionSpec = FunctionSpec {
    id: HARDWARE_LIST,
    ability: Ability::Hardware,
    title: "List the hardware",
    description: "What is built in or attached and which functions use each part now.",
    private: false,
    observable: false,
    refusals: &[PermissionMissing, AppNotInFront, NotAvailable],
    request: schema::<NoArguments>,
    response: schema::<Hardware>,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hardware {
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Part {
    pub id: PartId,
    pub kind: PartKind,
    pub name: String,
    pub connected: bool,
    /// Registered functions that use this part now. Empty when switched off.
    pub functions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Camera,
    Microphone,
    Speaker,
    Display,
    Battery,
    Sensor,
    Network,
    Printer,
    Usb,
    Serial,
    Bluetooth,
    Other,
}

/// The same id in both lists. Never a serial number or hardware address.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PartId(
    #[serde(deserialize_with = "part_id")]
    #[schemars(length(min = 1))]
    pub String,
);

fn part_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let id = String::deserialize(deserializer)?;
    if id.is_empty() {
        return Err(D::Error::custom("give a part id"));
    }
    Ok(id)
}

/// Try in order until one works. Use only that one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Choice {
    One(PartId),
    Several(
        #[serde(deserialize_with = "choices")]
        #[schemars(length(min = 1))]
        Vec<PartId>,
    ),
}

fn choices<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<PartId>, D::Error> {
    let ids = Vec::deserialize(deserializer)?;
    if ids.is_empty() {
        return Err(D::Error::custom("give at least one part id"));
    }
    Ok(ids)
}

pub(crate) fn choice<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Choice>, D::Error> {
    Choice::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioDevice {
    pub id: PartId,
    pub name: String,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AudioMime {
    #[serde(rename = "audio/wav")]
    Wav,
    #[serde(rename = "audio/mpeg")]
    Mpeg,
    #[serde(rename = "audio/webm")]
    Webm,
    #[serde(rename = "audio/ogg")]
    Ogg,
    #[serde(rename = "audio/mp4")]
    Mp4,
}

pub(crate) fn length<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let ms = u32::deserialize(deserializer)?;
    if !(1..=60_000).contains(&ms) {
        return Err(D::Error::custom("audio must be 1 to 60000 ms long"));
    }
    Ok(ms)
}
