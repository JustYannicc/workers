//! `slack::files::*`. Upload uses the current 3-step external flow
//! (`files.upload` was sunset 2025-11-12).

use std::borrow::Cow;
use std::sync::Arc;

use base64::Engine;
use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::clients::slack::{self, Failed};
use crate::deps::Deps;
use crate::said::handed::FileRef;
use crate::said::{self, Asks, Call};
use crate::slack_method;

pub const UPLOAD_ID: &str = "slack::files::upload";

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct InfoReq {
    pub file: String,
}

#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
pub struct ListReq {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

slack_method!(
    info,
    "slack::files::info",
    "files.info",
    "Get metadata for a file.",
    InfoReq
);
slack_method!(
    list,
    "slack::files::list",
    "files.list",
    "List files visible to the bot.",
    ListReq
);

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct UploadReq {
    pub filename: String,
    /// UTF-8 text content. Provide this, `content_base64` or `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// Base64-encoded binary content. Provide this, `content` or `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_base64: Option<String>,
    /// A file of this chat, as `outgoing::put` answered it: its `key`, `sha256` and
    /// `size` here, and its `filename` as `filename`, all unchanged. At most 50 MB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileRef>,
    /// Channel id to share the file into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_ts: Option<String>,
    /// Upload with the configured user token (`xoxp-`), as that person, instead
    /// of the bot. Default false; with no `bot_token` the user token is used.
    #[serde(default)]
    pub use_user_token: bool,
    /// The configured Slack workspace to upload to (a name from `workspaces`, or
    /// `default`). Absent means the default workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UploadResponse {
    pub ok: bool,
    pub file_id: String,
}

/// Where an upload has its bytes from.
pub enum Given<'a> {
    Here(Cow<'a, [u8]>),
    Handed(&'a FileRef),
}

impl UploadReq {
    /// What the call gives of the file.
    pub fn given(&self) -> Result<Given<'_>, String> {
        match (&self.content, &self.content_base64, &self.file) {
            (Some(text), None, None) => Ok(Given::Here(Cow::Borrowed(text.as_bytes()))),
            (None, Some(b64), None) => base64::engine::general_purpose::STANDARD
                .decode(b64.as_bytes())
                .map(|bytes| Given::Here(Cow::Owned(bytes)))
                .map_err(|e| format!("files.upload: invalid content_base64: {e}")),
            (None, None, Some(file)) => Ok(Given::Handed(file)),
            (None, None, None) => {
                Err("files.upload: content, content_base64 or file is required".into())
            }
            _ => Err(
                "files.upload: provide one of content, content_base64 and file, not several".into(),
            ),
        }
    }
}

const RESERVE: &str = "files.getUploadURLExternal";

/// Slack drops an upload that isn't finished.
fn unseen(why: &str) -> Error {
    Error::Handler(format!("{why}. Nobody saw the file."))
}

pub async fn upload(deps: &Deps, call: Call<UploadReq>) -> Result<UploadResponse, Error> {
    let req = &call.req;
    let given = req.given().map_err(Error::Handler)?;
    if let Given::Handed(file) = &given {
        said::may_be_sent(deps, file)?;
    }

    // The token and API root are resolved once, so the reservation and the
    // completion go to the same workspace even if the configuration changes
    // while the bytes upload.
    let route = slack::Route {
        workspace: req.workspace.clone(),
        use_user_token: req.use_user_token,
    };
    let creds = slack::credentials(deps, RESERVE, &route).await?;

    // What a person read about it has to be so still.
    let used = said::again(deps, &creds, UPLOAD_ID, &call).await?;
    let (bytes, used) = match given {
        Given::Here(bytes) => (bytes.into_owned(), used),
        Given::Handed(file) => said::read_file(deps, file, &req.filename, used).await?,
    };

    // 1. reserve an upload URL
    let params = json!({ "filename": req.filename, "length": bytes.len() });
    let reserve = match slack::ask_with(deps, &creds, RESERVE, params).await {
        Ok(reserve) => reserve,
        Err(limited @ Failed::Limited { .. }) => {
            return said::came_of(deps, used, Err(limited));
        }
        Err(failed) => return Err(unseen(&failed.to_string())),
    };
    let upload_url = reserve
        .get("upload_url")
        .and_then(Value::as_str)
        .ok_or_else(|| unseen("files.upload: missing upload_url"))?;
    let file_id = reserve
        .get("file_id")
        .and_then(Value::as_str)
        .ok_or_else(|| unseen("files.upload: missing file_id"))?
        .to_string();

    // 2. POST the bytes to the reserved URL as multipart/form-data (the `file`
    //    field), matching Slack's documented `curl -F file=@...` upload.
    let part = reqwest::multipart::Part::bytes(bytes).file_name(req.filename.clone());
    let form = reqwest::multipart::Form::new().part("file", part);
    let upload = deps
        .http
        .post(upload_url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| unseen(&format!("files.upload post: {}", e.without_url())))?;
    if !upload.status().is_success() {
        return Err(unseen(&format!(
            "files.upload: upload returned HTTP {}",
            upload.status()
        )));
    }

    // 3. finalize
    let mut file_entry = Map::new();
    file_entry.insert("id".into(), json!(file_id));
    if let Some(t) = &req.title {
        file_entry.insert("title".into(), json!(t));
    }
    let mut complete = Map::new();
    complete.insert("files".into(), json!([Value::Object(file_entry)]));
    if let Some(c) = &req.channel_id {
        complete.insert("channel_id".into(), json!(c));
    }
    if let Some(c) = &req.initial_comment {
        complete.insert("initial_comment".into(), json!(c));
    }
    if let Some(t) = &req.thread_ts {
        complete.insert("thread_ts".into(), json!(t));
    }
    // Only this step shows the file to anybody, and the upload may have taken long.
    let used = said::still(deps, &creds, &call, used).await?;
    let sent = slack::send_with(
        deps,
        &creds,
        "files.completeUploadExternal",
        Value::Object(complete),
        req.where_to_look(UPLOAD_ID),
    )
    .await;
    said::came_of(deps, used, sent)?;
    if let (Some(file), Some(files)) = (&req.file, deps.files.get()) {
        files.delete(file).await;
    }

    Ok(UploadResponse { ok: true, file_id })
}

pub fn register(iii: &Arc<IIIClient>, deps: &Arc<Deps>) {
    info(iii, deps);
    list(iii, deps);
    super::download::register(iii, deps);
    super::read::register(iii, deps);
    let uploads = deps.clone();
    iii.register_function(
        UPLOAD_ID,
        RegisterFunction::new_async(move |call: Call<UploadReq>| {
            let deps = uploads.clone();
            async move { upload(&deps, call).await }
        })
        .description("Upload a file to Slack and optionally share it to a channel.")
        .metadata(said::metadata(UPLOAD_ID)),
    );
    said::register_describer::<UploadReq>(iii, deps, UPLOAD_ID);
}
