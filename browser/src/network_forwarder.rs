//! One acknowledged loopback forward per active Chromium proxy.
//!
//! The namespace has no route except loopback. Each loopback connection is handed to this worker,
//! which relays it to the filter already listening on the same host-side port. The filter remains
//! the only place that resolves, classifies, routes and dials page destinations.

#[cfg(target_os = "linux")]
mod linux {
    use netns_run::{Handed, add_forward, receive_handoff, remove_forward};
    use std::collections::{HashMap, HashSet};
    use std::net::{Ipv4Addr, SocketAddr};
    use std::os::fd::{AsFd, AsRawFd, OwnedFd};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::copy_bidirectional;
    use tokio::net::TcpStream;
    use tokio::sync::{mpsc, oneshot, watch};
    use tokio::task::{JoinHandle, JoinSet};
    use tokio::time::Duration;

    static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

    #[derive(Debug, Clone, Copy)]
    enum RequestKind {
        Add,
        Remove,
    }

    struct Request {
        kind: RequestKind,
        port: u16,
        reply: oneshot::Sender<Result<(), String>>,
    }

    enum Event {
        Handoff(Handed),
        Closed(String),
    }

    /// Controls the namespace's dynamic forwards. `start` must run before the launcher process;
    /// its other handoff endpoint is inherited by the launcher as the single `Target::Fd`.
    pub struct NetworkForwarder {
        requests: mpsc::Sender<Request>,
        failure: watch::Receiver<Option<String>>,
        failure_tx: watch::Sender<Option<String>>,
        stop: watch::Sender<bool>,
        socket: Arc<OwnedFd>,
        task: std::sync::Mutex<Option<JoinHandle<()>>>,
        reader_task: std::sync::Mutex<Option<JoinHandle<()>>>,
    }

    impl NetworkForwarder {
        /// Make the control pair expected by `netns-run`. The namespace end is returned for the
        /// launcher's `NetnsSpec`; this side owns requests and receives connections.
        pub fn start_pair() -> std::io::Result<(Self, OwnedFd)> {
            let (namespace, control) = netns_run::handoff_pair()?;
            Ok((Self::start(control), namespace))
        }

        fn start(socket: OwnedFd) -> Self {
            let socket = Arc::new(socket);
            let (events_tx, events_rx) = mpsc::unbounded_channel();
            let (requests, requests_rx) = mpsc::channel(64);
            let (failure_tx, failure) = watch::channel(None);
            let (stop, stop_rx) = watch::channel(false);
            let task_failure = failure_tx.clone();

            let reader_socket = socket.clone();
            let reader_task = tokio::task::spawn_blocking(move || {
                loop {
                    match receive_handoff(reader_socket.as_fd()) {
                        Ok(Some(handoff)) => {
                            if events_tx.send(Event::Handoff(handoff)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => {
                            let _ = events_tx.send(Event::Closed(
                                "namespace forward control socket closed".to_string(),
                            ));
                            return;
                        }
                        Err(error) => {
                            let _ = events_tx.send(Event::Closed(format!(
                                "namespace forward control socket failed: {error}"
                            )));
                            return;
                        }
                    }
                }
            });

            let task = tokio::spawn(run(
                socket.clone(),
                events_rx,
                requests_rx,
                stop_rx,
                task_failure,
            ));
            Self {
                requests,
                failure,
                failure_tx,
                stop,
                socket,
                task: std::sync::Mutex::new(Some(task)),
                reader_task: std::sync::Mutex::new(Some(reader_task)),
            }
        }

        pub async fn add(&self, port: u16) -> Result<(), String> {
            self.request(RequestKind::Add, port).await
        }

        pub async fn remove(&self, port: u16) -> Result<(), String> {
            self.request(RequestKind::Remove, port).await
        }

        async fn request(&self, kind: RequestKind, port: u16) -> Result<(), String> {
            let (reply, response) = oneshot::channel();
            let result = tokio::time::timeout(Duration::from_secs(30), async {
                self.requests
                    .send(Request { kind, port, reply })
                    .await
                    .map_err(|_| self.failure_text("namespace forward manager stopped"))?;
                response
                    .await
                    .map_err(|_| self.failure_text("namespace forward manager stopped"))?
            })
            .await;
            match result {
                Ok(result) => result,
                Err(_) => {
                    let message = format!(
                        "namespace forward operation for port {port} exceeded its 30 second bound"
                    );
                    let _ = self.failure_tx.send(Some(message.clone()));
                    let _ = self.stop.send(true);
                    // SAFETY: this descriptor belongs to this forwarder and stays alive for the
                    // duration of shutdown; closing it wakes the blocking handoff reader.
                    unsafe {
                        libc::shutdown(self.socket.as_raw_fd(), libc::SHUT_RDWR);
                    }
                    Err(message)
                }
            }
        }

        pub fn failure(&self) -> watch::Receiver<Option<String>> {
            self.failure.clone()
        }

        fn failure_text(&self, fallback: &str) -> String {
            self.failure
                .borrow()
                .clone()
                .unwrap_or_else(|| fallback.to_string())
        }

        pub async fn shutdown(&mut self) {
            let _ = self.stop.send(true);
            // Wake the one blocking reader. `shutdown` applies to both descriptors of this
            // SOCK_SEQPACKET endpoint, so the helper will also see the caller leave.
            // SAFETY: `socket` remains open through this call and belongs to this forwarder.
            unsafe { libc::shutdown(self.socket.as_raw_fd(), libc::SHUT_RDWR) };
            if let Some(task) = self.take_task() {
                let _ = task.await;
            }
            if let Some(task) = self.take_reader_task() {
                let _ = task.await;
            }
        }

        fn take_task(&self) -> Option<JoinHandle<()>> {
            self.task.lock().unwrap_or_else(|p| p.into_inner()).take()
        }

        fn take_reader_task(&self) -> Option<JoinHandle<()>> {
            self.reader_task
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take()
        }
    }

    impl Drop for NetworkForwarder {
        fn drop(&mut self) {
            let _ = self.stop.send(true);
            // SAFETY: `socket` remains open through this call and belongs to this forwarder.
            unsafe { libc::shutdown(self.socket.as_raw_fd(), libc::SHUT_RDWR) };
            if let Some(task) = self.take_task() {
                task.abort();
            }
            // `shutdown` wakes the blocking receive call; a dropped JoinHandle detaches it, but
            // it owns no other resource and exits as soon as that call returns.
            let _ = self.take_reader_task();
        }
    }

    async fn run(
        socket: Arc<OwnedFd>,
        mut events: mpsc::UnboundedReceiver<Event>,
        mut requests: mpsc::Receiver<Request>,
        mut stopped: watch::Receiver<bool>,
        failure: watch::Sender<Option<String>>,
    ) {
        let mut active = HashSet::new();
        let mut pending: HashMap<u64, (RequestKind, u16, oneshot::Sender<Result<(), String>>)> =
            HashMap::new();
        let mut relays = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                changed = stopped.changed() => {
                    if changed.is_ok() && *stopped.borrow() {
                        break;
                    }
                }
                Some(request) = requests.recv() => {
                    match request.kind {
                        RequestKind::Add if active.contains(&request.port) => {
                            let _ = request.reply.send(Err(format!("proxy port {} is already forwarded", request.port)));
                            continue;
                        }
                        RequestKind::Remove if !active.contains(&request.port) => {
                            let _ = request.reply.send(Err(format!("proxy port {} is not forwarded", request.port)));
                            continue;
                        }
                        _ => {}
                    }
                    let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
                    let sent = match request.kind {
                        RequestKind::Add => add_forward(socket.as_fd(), request_id, request.port),
                        RequestKind::Remove => remove_forward(socket.as_fd(), request_id, request.port),
                    };
                    if let Err(error) = sent {
                        let message = format!("sending namespace forward request failed: {error}");
                        let _ = request.reply.send(Err(message.clone()));
                        fail(&failure, &mut pending, &mut relays, message);
                        break;
                    }
                    pending.insert(request_id, (request.kind, request.port, request.reply));
                }
                Some(event) = events.recv() => match event {
                    Event::Handoff(Handed::Connection { inner_port, socket }) => {
                        if !active.contains(&inner_port) {
                            let message = format!("received an unregistered proxy port {inner_port}");
                            fail(&failure, &mut pending, &mut relays, message);
                            break;
                        }
                        relays.spawn(relay_to_filter(inner_port, socket));
                    }
                    Event::Handoff(Handed::Reply { request_id, inner_port, result }) => {
                        let Some((kind, port, reply)) = pending.remove(&request_id) else {
                            let message = format!("received an unexpected forward reply for port {inner_port}");
                            fail(&failure, &mut pending, &mut relays, message);
                            break;
                        };
                        if port != inner_port {
                            let message = format!("forward reply named port {inner_port}, expected {port}");
                            let _ = reply.send(Err(message.clone()));
                            fail(&failure, &mut pending, &mut relays, message);
                            break;
                        }
                        match result {
                            Ok(()) => {
                                match kind {
                                    RequestKind::Add => { active.insert(port); }
                                    RequestKind::Remove => { active.remove(&port); }
                                }
                                let _ = reply.send(Ok(()));
                            }
                            Err(error) => {
                                let message = format!("namespace forward for port {port} failed: {error}");
                                let _ = reply.send(Err(message.clone()));
                                fail(&failure, &mut pending, &mut relays, message);
                                break;
                            }
                        }
                    }
                    Event::Closed(message) => {
                        if !*stopped.borrow() {
                            fail(&failure, &mut pending, &mut relays, message);
                        }
                        break;
                    }
                },
                Some(result) = relays.join_next(), if !relays.is_empty() => {
                    if let Err(error) = result {
                        tracing::debug!(error = %error, "proxy forward relay task ended");
                    }
                }
                else => break,
            }
        }
        for (_, _, reply) in pending.into_values() {
            let _ = reply.send(Err("namespace forward manager stopped".to_string()));
        }
        relays.abort_all();
        while relays.join_next().await.is_some() {}
    }

    fn fail(
        failure: &watch::Sender<Option<String>>,
        pending: &mut HashMap<u64, (RequestKind, u16, oneshot::Sender<Result<(), String>>)>,
        relays: &mut JoinSet<()>,
        message: String,
    ) {
        let _ = failure.send(Some(message.clone()));
        for (_, _, reply) in pending.drain().map(|(_, pending)| pending) {
            let _ = reply.send(Err(message.clone()));
        }
        relays.abort_all();
    }

    async fn relay_to_filter(port: u16, socket: std::os::fd::OwnedFd) {
        use std::os::fd::FromRawFd;
        use std::os::fd::IntoRawFd;

        // SAFETY: this descriptor is a connected TCP socket handed over by netns-run; ownership
        // moves exactly once into the standard stream and then into Tokio.
        let client = unsafe { std::net::TcpStream::from_raw_fd(socket.into_raw_fd()) };
        if let Err(error) = client.set_nonblocking(true) {
            tracing::debug!(port, error = %error, "cannot make the handed proxy socket nonblocking");
            return;
        }
        let mut client = match TcpStream::from_std(client) {
            Ok(stream) => stream,
            Err(error) => {
                tracing::debug!(port, error = %error, "cannot adopt the handed proxy socket");
                return;
            }
        };
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut filter = match TcpStream::connect(address).await {
            Ok(stream) => stream,
            Err(error) => {
                tracing::debug!(port, error = %error, "cannot connect the forward to its host filter");
                return;
            }
        };
        if let Err(error) = copy_bidirectional(&mut client, &mut filter).await {
            tracing::debug!(port, error = %error, "proxy forward relay ended");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use netns_run::ForwardError;
        use std::os::fd::AsRawFd;
        use std::thread;

        #[test]
        fn dynamic_forward_errors_are_actionable() {
            assert_eq!(
                ForwardError::SetupFailed.to_string(),
                "the namespace could not listen on it"
            );
        }

        #[tokio::test]
        async fn acknowledged_add_and_remove_update_the_forward_set() {
            let (forwarder, namespace) = NetworkForwarder::start_pair().unwrap();
            let peer = thread::spawn(move || {
                for expected_op in [1u8, 2u8] {
                    let mut request = [0u8; 12];
                    // SAFETY: `namespace` is a connected SOCK_SEQPACKET endpoint and the buffer
                    // is writable for the duration of recv.
                    let read = unsafe {
                        libc::recv(
                            namespace.as_raw_fd(),
                            request.as_mut_ptr().cast(),
                            request.len(),
                            0,
                        )
                    };
                    assert_eq!(read, 12);
                    assert_eq!(request[0], netns_run::PROTOCOL_VERSION);
                    assert_eq!(request[1], expected_op);
                    assert_eq!(u16::from_be_bytes([request[10], request[11]]), 43123);
                    let mut reply = [0u8; 13];
                    reply[0] = netns_run::PROTOCOL_VERSION;
                    reply[1] = 0x80;
                    reply[2..10].copy_from_slice(&request[2..10]);
                    reply[10..12].copy_from_slice(&request[10..12]);
                    // SAFETY: sends one complete frame on the connected SOCK_SEQPACKET endpoint.
                    let sent = unsafe {
                        libc::send(namespace.as_raw_fd(), reply.as_ptr().cast(), reply.len(), 0)
                    };
                    assert_eq!(sent, 13);
                }
            });

            forwarder.add(43123).await.unwrap();
            forwarder.remove(43123).await.unwrap();
            peer.join().unwrap();
            forwarder.shutdown().await;
        }

        #[tokio::test]
        async fn lost_acknowledgement_is_fatal_and_closes_the_reader() {
            let (forwarder, namespace) = NetworkForwarder::start_pair().unwrap();
            let peer = thread::spawn(move || {
                let mut request = [0u8; 12];
                // SAFETY: `namespace` is a connected SOCK_SEQPACKET endpoint.
                let read = unsafe {
                    libc::recv(
                        namespace.as_raw_fd(),
                        request.as_mut_ptr().cast(),
                        request.len(),
                        0,
                    )
                };
                assert_eq!(read, 12);
                drop(namespace);
            });

            let error = forwarder.add(43124).await.unwrap_err();
            assert!(error.contains("control socket closed"), "{error}");
            assert!(forwarder.failure().borrow().is_some());
            peer.join().unwrap();
            forwarder.shutdown().await;
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) use linux::NetworkForwarder;
