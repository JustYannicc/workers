use crate::Refusal::{
    AppNotInFront, DeviceLocked, NotAllowedYet, NotAvailable, PermissionMissing, UploadNotAllowed,
};
use crate::camera::sha256;
use crate::hardware::{choice, length};
use crate::{Ability, FunctionSpec, MICROPHONE_LIST, MICROPHONE_RECORD, NoArguments, schema};
use crate::{AudioDevice, AudioMime, Choice, PartId, UploadHeaders};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use std::num::NonZeroU64;

pub(super) const LIST: FunctionSpec = FunctionSpec {
    id: MICROPHONE_LIST,
    ability: Ability::Microphone,
    title: "List the microphones",
    description: "The microphones in the order set on this device.",
    private: false,
    observable: false,
    refusals: &[PermissionMissing, AppNotInFront, NotAvailable],
    request: schema::<NoArguments>,
    response: schema::<Microphones>,
};

pub(super) const RECORD: FunctionSpec = FunctionSpec {
    id: MICROPHONE_RECORD,
    ability: Ability::Microphone,
    title: "Record audio",
    description: "Record for one to sixty seconds and upload the audio. The person can stop it on the device.",
    private: false,
    observable: false,
    refusals: &[
        PermissionMissing,
        DeviceLocked,
        AppNotInFront,
        NotAvailable,
        UploadNotAllowed,
        NotAllowedYet,
    ],
    request: schema::<RecordRequest>,
    response: schema::<Recording>,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Microphones {
    pub microphones: Vec<AudioDevice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecordRequest {
    #[serde(
        default,
        deserialize_with = "choice",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Choice")]
    pub microphone: Option<Choice>,
    #[serde(deserialize_with = "duration")]
    #[schemars(range(min = 1000, max = 60_000))]
    pub duration_ms: u32,
    /// The harness has no audio block. Always PUT the original.
    pub upload: AudioUpload,
}

fn duration<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let ms = length(deserializer)?;
    if ms < 1000 {
        return Err(D::Error::custom("record for at least one second"));
    }
    Ok(ms)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AudioUpload {
    pub url: String,
    pub headers: UploadHeaders<AudioMime>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Recording {
    pub microphone_id: PartId,
    pub mime: AudioMime,
    /// Actual length, including when somebody stopped it early.
    #[serde(deserialize_with = "length")]
    #[schemars(range(min = 1, max = 60_000))]
    pub duration_ms: u32,
    pub started_at_ms: i64,
    pub size_bytes: NonZeroU64,
    #[serde(deserialize_with = "sha256")]
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub sha256: String,
    pub silent: bool,
}
