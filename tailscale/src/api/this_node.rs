//! The `this-device` part of the node guard: admin-API writes that would cut off the
//! node this worker runs on.
//!
//! The admin API can expire, delete, rename, retag or re-route any device, and suspend or
//! delete any user. Aimed at the node the worker runs on, or at the user that owns it, one
//! such call takes the machine off the tailnet. With `this-device` in `node_guard.refuse`,
//! those calls are refused before anything is sent. The node is read from the local
//! client (`tailscale status --json`); when it cannot be read, or the API cannot say which
//! node a device id names, the call is refused too.

use serde_json::Value;

use super::{Api, Request, segment};
use crate::config::WorkerConfig;
use crate::functions::{node::status_json, string_at};
use crate::guard::NodeAction;

/// Tagged nodes belong to no person; the local client names their user this.
const TAGGED: &str = "tagged-devices";

struct ThisNode {
    /// The stable node id (`nXXXXCNTRL`), which the admin API calls `nodeId`.
    node_id: String,
    /// The owner's login name; empty for a tagged node.
    login: String,
}

fn guarded(config: &WorkerConfig) -> bool {
    crate::guard::refuses(config, NodeAction::ThisDevice)
}

fn refused(what: &str) -> String {
    format!(
        "refused: {what}; this worker's node_guard setting does not allow `this-device`, whoever calls"
    )
}

async fn this_node(config: &WorkerConfig) -> Result<ThisNode, String> {
    let status = status_json(config).await.map_err(|error| {
        refused(&format!(
            "the node this worker runs on could not be read ({error}), so no device or user change is sent"
        ))
    })?;
    let node_id = string_at(&status, "/Self/ID").unwrap_or_default();
    if node_id.is_empty() {
        return Err(refused(
            "the local client did not say which node this is, so no device or user change is sent",
        ));
    }
    let user_id = status
        .pointer("/Self/UserID")
        .map(|id| match id {
            Value::String(id) => id.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    let tagged = status
        .pointer("/Self/Tags")
        .and_then(Value::as_array)
        .is_some_and(|tags| !tags.is_empty());
    let login = match string_at(&status, &format!("/User/{user_id}/LoginName")) {
        Some(login) if login == TAGGED => String::new(),
        Some(login) => login,
        None if tagged => String::new(),
        None => {
            return Err(refused(
                "the local client did not say who owns this node, so no device or user change is sent",
            ));
        }
    };
    Ok(ThisNode { node_id, login })
}

/// Refuses a change to `device` when it is the node this worker runs on.
pub async fn allow_device(api: &Api, device: &str) -> Result<(), String> {
    let config = api.worker();
    if !guarded(&config) {
        return Ok(());
    }
    let me = this_node(&config).await?;
    let device = segment("device", device)?;
    let named = if device == me.node_id {
        me.node_id.clone()
    } else {
        // The API also takes a device's numeric id; ask it which node that is.
        let answer = api
            .send(Request::get(format!("/device/{device}")))
            .await
            .map_err(|error| {
                refused(&format!(
                    "could not tell whether device `{device}` is the node this worker runs on ({error})"
                ))
            })?;
        string_at(&answer.body, "/nodeId").ok_or_else(|| {
            refused(&format!(
                "the admin API did not say which node device `{device}` is"
            ))
        })?
    };
    if named == me.node_id {
        return Err(refused(&format!(
            "device `{device}` is the node this worker runs on"
        )));
    }
    Ok(())
}

/// What a tailnet-wide change turns off that this node's serve routes stand on.
#[derive(Debug, Default, Clone, Copy)]
pub struct TailnetChange {
    /// HTTPS certificates: without them no serve route answers over HTTPS.
    pub https_off: bool,
    /// MagicDNS: the names serve routes answer on.
    pub magic_dns_off: bool,
}

/// Refuses turning off, for the whole tailnet, what the serve routes of the node this worker
/// runs on stand on.
pub fn allow_tailnet_change(api: &Api, change: TailnetChange) -> Result<(), String> {
    if !guarded(&api.worker()) {
        return Ok(());
    }
    let what = match (change.https_off, change.magic_dns_off) {
        (true, _) => "HTTPS certificates",
        (_, true) => "MagicDNS",
        _ => return Ok(()),
    };
    Err(refused(&format!(
        "turning {what} off for the tailnet takes down every serve route of the node this worker runs on"
    )))
}

/// Refuses an `api::call` write to tailnet-wide settings, DNS or the tailnet itself: what such
/// a body would turn off cannot be judged reliably from outside the API, so these go through
/// `tailnet::settings::set` and `dns::config::set`, which check it, or not at all.
pub fn allow_tailnet_write(api: &Api, path: &str) -> Result<(), String> {
    if !guarded(&api.worker()) {
        return Ok(());
    }
    Err(refused(&format!(
        "`{path}` changes the whole tailnet, which can take this node's serve routes down; use tailscale::tailnet::settings::set or tailscale::dns::config::set, which check that"
    )))
}

/// Refuses suspending or deleting `user` when it owns the node this worker runs on.
pub async fn allow_user(api: &Api, user: &str) -> Result<(), String> {
    let config = api.worker();
    if !guarded(&config) {
        return Ok(());
    }
    let me = this_node(&config).await?;
    if me.login.is_empty() {
        return Ok(());
    }
    let user = segment("user", user)?;
    let login = if user.eq_ignore_ascii_case(&me.login) {
        me.login.clone()
    } else {
        let answer = api
            .send(Request::get(format!("/users/{user}")))
            .await
            .map_err(|error| {
                refused(&format!(
                    "could not tell whether user `{user}` owns the node this worker runs on ({error})"
                ))
            })?;
        string_at(&answer.body, "/loginName")
            .ok_or_else(|| refused(&format!("the admin API did not say who user `{user}` is")))?
    };
    if login.eq_ignore_ascii_case(&me.login) {
        return Err(refused(&format!(
            "user `{user}` owns the node this worker runs on"
        )));
    }
    Ok(())
}
