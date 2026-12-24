//! The answer to a `tools/call`, as an event stream: it starts at once, so a
//! client that gives a server a minute to respond does not give up on a call
//! that waits for a person.

use std::convert::Infallible;
use std::future::Future;
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::http::HeaderMap;
use axum::http::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use futures_util::stream::poll_fn;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::{Instant, interval_at};

use crate::jsonrpc::JsonRpcResponse;
use crate::transport::encode_sse_jsonrpc;

const PROGRESS_EVERY: Duration = Duration::from_secs(15);

/// The answer, and whether the client should read the tool list again.
pub(super) struct Done {
    pub(super) rpc: JsonRpcResponse,
    pub(super) tools_changed: bool,
}

pub(super) fn takes_stream(headers: &HeaderMap) -> bool {
    headers
        .get_all(ACCEPT)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.contains("text/event-stream"))
}

fn event(message: &Value) -> String {
    format!("event: message\ndata: {message}\n\n")
}

/// Run `work` and stream its answer. When the client leaves, `work` is dropped
/// and with it the slots it holds. The call itself stays with the harness.
pub(super) fn stream(
    work: impl Future<Output = Done> + Send + 'static,
    progress_token: Option<Value>,
) -> Response {
    let (tx, mut rx) = mpsc::channel::<String>(4);
    tokio::spawn(async move {
        // Sends the status and the headers.
        if tx.send(": waiting\n\n".into()).await.is_err() {
            return;
        }
        let started = Instant::now();
        let mut tick = interval_at(started + PROGRESS_EVERY, PROGRESS_EVERY);
        tokio::pin!(work);
        let done = loop {
            tokio::select! {
                done = &mut work => break done,
                () = tx.closed() => return,
                _ = tick.tick() => {
                    let beat = match &progress_token {
                        Some(token) => event(&json!({
                            "jsonrpc": "2.0",
                            "method": "notifications/progress",
                            "params": {
                                "progressToken": token,
                                "progress": started.elapsed().as_secs(),
                                "message": "Waiting for the answer",
                            },
                        })),
                        None => ": waiting\n\n".into(),
                    };
                    if tx.send(beat).await.is_err() {
                        return;
                    }
                }
            }
        };
        if done.tools_changed {
            let changed = json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" });
            let _ = tx.send(event(&changed)).await;
        }
        let _ = tx.send(encode_sse_jsonrpc(&done.rpc)).await;
    });
    let frames = poll_fn(move |cx| rx.poll_recv(cx).map(|frame| frame.map(Ok::<_, Infallible>)));
    (
        [
            (CONTENT_TYPE, "text/event-stream"),
            (CACHE_CONTROL, "no-cache"),
        ],
        Body::from_stream(frames),
    )
        .into_response()
}

/// For a client that takes no event stream.
pub(super) async fn plain(work: impl Future<Output = Done>) -> Response {
    Json(work.await.rpc).into_response()
}
