use crate::Refusal::{AppNotInFront, LinkNotAllowed, NotAvailable, PermissionMissing};
use crate::hardware::{choice, length};
use crate::{Ability, FunctionSpec, NoArguments, SPEAKER_LIST, SPEAKER_PLAY, SPEAKER_STOP, schema};
use crate::{AudioDevice, AudioMime, Choice, PartId, Refusal, id, is_upload_allowed, text};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use serde_json::json;

pub const MAX_AUDIO_BASE64: usize = crate::MAX_PHOTO_BASE64;

pub(super) const LIST: FunctionSpec = FunctionSpec {
    id: SPEAKER_LIST,
    ability: Ability::Speaker,
    title: "List the speakers",
    description: "The speakers in the order set on this device.",
    private: false,
    observable: false,
    refusals: &[PermissionMissing, AppNotInFront, NotAvailable],
    request: schema::<NoArguments>,
    response: schema::<Speakers>,
};

pub(super) const PLAY: FunctionSpec = FunctionSpec {
    id: SPEAKER_PLAY,
    ability: Ability::Speaker,
    title: "Play audio",
    description: "Play up to sixty seconds at the volume set on this device. A repeat with the same id plays nothing.",
    private: false,
    observable: false,
    refusals: &[
        PermissionMissing,
        AppNotInFront,
        NotAvailable,
        LinkNotAllowed,
    ],
    request: schema::<PlayRequest>,
    response: schema::<Played>,
};

pub(super) const STOP: FunctionSpec = FunctionSpec {
    id: SPEAKER_STOP,
    ability: Ability::Speaker,
    title: "Stop playback",
    description: "Stop the sound started with this id.",
    private: false,
    observable: false,
    refusals: &[NotAvailable],
    request: schema::<StopRequest>,
    response: schema::<Stopped>,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Speakers {
    pub speakers: Vec<AudioDevice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlayRequest {
    /// A repeat with the same id plays nothing.
    #[serde(deserialize_with = "id")]
    #[schemars(length(min = 1, max = 128))]
    pub id: String,
    #[serde(
        default,
        deserialize_with = "choice",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Choice")]
    pub speaker: Option<Choice>,
    pub audio: Audio,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Audio {
    Inline {
        audio_base64: String,
        mime: AudioMime,
    },
    Download {
        url: String,
    },
}

impl Audio {
    pub fn refusal(&self, origins: &[&str]) -> Option<Refusal> {
        match self {
            Self::Download { url } if !is_upload_allowed(url, origins) => {
                Some(Refusal::LinkNotAllowed)
            }
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Audio {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Fields {
            #[serde(default, deserialize_with = "text")]
            audio_base64: Option<String>,
            #[serde(default, deserialize_with = "mime")]
            mime: Option<AudioMime>,
            #[serde(default, deserialize_with = "text")]
            url: Option<String>,
        }
        fn mime<'de, D: Deserializer<'de>>(d: D) -> Result<Option<AudioMime>, D::Error> {
            AudioMime::deserialize(d).map(Some)
        }
        let fields = Fields::deserialize(deserializer)?;
        match (fields.audio_base64, fields.mime, fields.url) {
            (Some(audio_base64), Some(mime), None) if valid_base64(&audio_base64) => {
                Ok(Self::Inline { audio_base64, mime })
            }
            (None, None, Some(url)) => Ok(Self::Download { url }),
            _ => Err(D::Error::custom(
                "give audio_base64 with mime or a signed GET link",
            )),
        }
    }
}

fn valid_base64(data: &str) -> bool {
    let plain = data.trim_end_matches('=');
    (4..=MAX_AUDIO_BASE64).contains(&data.len())
        && data.len().is_multiple_of(4)
        && data.len() - plain.len() <= 2
        && plain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}

// As for OpenRequest, allow fields from the engine while keeping the two
// sources apart.
impl JsonSchema for Audio {
    fn schema_name() -> String {
        "Audio".into()
    }

    fn json_schema(generator: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        serde_json::from_value(json!({
            "type": "object",
            "properties": {
                "audio_base64": {
                    "type": "string", "minLength": 4, "maxLength": MAX_AUDIO_BASE64,
                    "pattern": "^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$"
                },
                "mime": generator.subschema_for::<AudioMime>(),
                "url": { "type": "string" }
            },
            "oneOf": [
                { "required": ["audio_base64", "mime"], "not": { "required": ["url"] } },
                { "required": ["url"], "not": { "anyOf": [
                    { "required": ["audio_base64"] }, { "required": ["mime"] }
                ] } }
            ]
        }))
        .expect("audio schema")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Played {
    pub speaker_id: PartId,
    #[serde(deserialize_with = "length")]
    #[schemars(range(min = 1, max = 60_000))]
    pub duration_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StopRequest {
    #[serde(deserialize_with = "id")]
    #[schemars(length(min = 1, max = 128))]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stopped {
    pub stopped: bool,
}
