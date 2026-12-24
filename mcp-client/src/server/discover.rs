//! How an http session starts. A server that answers `server/discover` is
//! spoken to in MCP 2026-07-28, where every request says that this client
//! shows forms; every other server gets the `initialize` it always got.
use rmcp::model::{
    ElicitationCapability, FormElicitationCapability, ServerNotification, SubscriptionFilter,
};
use rmcp::service::{ClientLifecycleMode, ClientServiceExt};
use tokio::time::error::Elapsed;

use super::{
    Backoff, ClientInitializeError, Duration, Error, IntoTransport, ListChanged, Peer,
    ProtocolVersion, RoleClient, Server, ServiceError, Session, mpsc, sleep, timeout, unauthorized,
    uncached,
};

/// Whether the server itself said that it does not speak 2026-07-28, as
/// against a request that failed on the way.
fn legacy(e: &ClientInitializeError) -> bool {
    matches!(
        e,
        ClientInitializeError::JsonRpcError(_)
            | ClientInitializeError::NoCompatibleProtocolVersion { .. }
            | ClientInitializeError::ExpectedInitResult(_)
    )
}

impl Server {
    /// One session within `limit`, on the transports `open` makes. The probe
    /// is one request on a transport of its own, so `initialize` finds the
    /// server as it would without it, and what `initialize` answers decides
    /// the state. Only for a server that answered the probe before is its
    /// failure the session's: an outage must not cost the entry its forms.
    pub(super) async fn start_http<T, E, A>(
        &self,
        open: impl Fn() -> T,
        limit: Duration,
    ) -> Result<Result<Session, ClientInitializeError>, Elapsed>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: Error + Send + Sync + 'static,
    {
        let known = *self.discovers.lock().unwrap();
        // A server that kept the probe waiting is not made to wait again.
        if known != Some(false) {
            let patience = match known {
                Some(_) => limit,
                None => self.timings.discover.min(limit),
            };
            let probed = self.discover(open(), patience).await;
            let modern = *self.discovers.lock().unwrap() == Some(true);
            match probed {
                Ok(Ok(session)) => return Ok(Ok(session)),
                Ok(Err(e)) if modern && !legacy(&e) => return Ok(Err(e)),
                Err(late) if modern => return Err(late),
                Ok(Err(_)) => *self.discovers.lock().unwrap() = None,
                Err(_) => *self.discovers.lock().unwrap() = Some(false),
            }
        }
        timeout(limit, self.handshake(open())).await
    }

    /// `server/discover` within `patience`, then the first tool page: a
    /// server may answer the first to anyone, and its 401 is then the
    /// handshake's.
    async fn discover<T, E, A>(
        &self,
        transport: T,
        patience: Duration,
    ) -> Result<Result<Session, ClientInitializeError>, Elapsed>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: Error + Send + Sync + 'static,
    {
        let mut notifier = self.notifier();
        let forms = ElicitationCapability::new().with_form(FormElicitationCapability::new());
        notifier.info.capabilities.elicitation = Some(forms);
        let lifecycle = ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        };
        let served = timeout(
            patience,
            notifier.serve_with_lifecycle(transport, lifecycle),
        );
        let session = match served.await? {
            Ok(session) => uncached(session).await,
            Err(e) => return Ok(Err(e)),
        };
        *self.discovers.lock().unwrap() = Some(true);
        // Any other failure, a late answer too, is the listing's to report.
        let first = timeout(self.timings.list, session.peer().list_tools(None)).await;
        if let Ok(Err(ServiceError::TransportSend(error))) = first {
            let error = ClientInitializeError::TransportError {
                error,
                context: "list tools".into(),
            };
            if unauthorized(&error) {
                return Ok(Err(error));
            }
        }
        self.follow_lists(session.peer());
        Ok(Ok(session))
    }

    /// Asks for the list changes the server advertises: without a session it
    /// has no stream to send them on.
    fn follow_lists(&self, peer: &Peer<RoleClient>) {
        let Some(info) = peer.peer_info() else {
            return;
        };
        let caps = &info.capabilities;
        let mut filter = SubscriptionFilter::new();
        filter.tools_list_changed = caps.tools.as_ref().and_then(|c| c.list_changed);
        filter.prompts_list_changed = caps.prompts.as_ref().and_then(|c| c.list_changed);
        filter.resources_list_changed = caps.resources.as_ref().and_then(|c| c.list_changed);
        let asked = [
            filter.tools_list_changed,
            filter.prompts_list_changed,
            filter.resources_list_changed,
        ];
        if asked.contains(&Some(true)) {
            let backoff = Backoff::new(self.timings.backoff_min, self.timings.backoff_max);
            tokio::spawn(follow(peer.clone(), filter, self.notes.clone(), backoff));
        }
    }
}

/// Hands on list changes until the session closes or the server refuses.
async fn follow(
    peer: Peer<RoleClient>,
    filter: SubscriptionFilter,
    notes: mpsc::UnboundedSender<ListChanged>,
    mut backoff: Backoff,
) {
    while !peer.is_transport_closed() {
        match peer.listen(filter.clone()).await {
            Ok(mut changes) => {
                while let Ok(Some(change)) = changes.next().await {
                    backoff.reset();
                    let changed = match change {
                        ServerNotification::ToolListChangedNotification(_) => ListChanged::Tools,
                        ServerNotification::PromptListChangedNotification(_) => {
                            ListChanged::Prompts
                        }
                        ServerNotification::ResourceListChangedNotification(_) => {
                            ListChanged::Resources
                        }
                        _ => continue,
                    };
                    let _ = notes.send(changed);
                }
            }
            Err(ServiceError::McpError(_) | ServiceError::UnexpectedResponse) => return,
            Err(_) => {}
        }
        sleep(backoff.next()).await;
    }
}
