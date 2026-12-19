use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use async_tungstenite::tokio::ConnectStream;
use async_tungstenite::tungstenite::Message as WsMessage;
use async_tungstenite::{WebSocketStream, tungstenite::protocol::WebSocketConfig};
use chromiumoxide_cdp::cdp::browser_protocol::target::SessionId;
use chromiumoxide_types::{CallId, EventMessage, Message, MethodCall, MethodId};
use futures::Sink;
use futures::stream::Stream;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::error::{CdpError, Result};

/// Exchanges typed CDP messages over Chromium's WebSocket or inherited pipe transport.
#[must_use = "streams do nothing unless polled"]
#[derive(Debug)]
pub struct Connection<T: EventMessage> {
    pending_commands: VecDeque<MethodCall>,
    transport: Transport,
    next_id: usize,
    needs_flush: bool,
    pending_flush: Option<MethodCall>,
    _marker: PhantomData<T>,
}

#[derive(Debug)]
enum Transport {
    WebSocket(Box<WebSocketStream<ConnectStream>>),
    Pipe(PipeTransport),
}

struct PipeTransport {
    reader: Pin<Box<dyn AsyncRead + Send>>,
    writer: Pin<Box<dyn AsyncWrite + Send>>,
    read_buffer: Vec<u8>,
    write_buffer: Option<(Vec<u8>, usize)>,
}

impl fmt::Debug for PipeTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PipeTransport")
            .field("buffered_read_bytes", &self.read_buffer.len())
            .field(
                "buffered_write_bytes",
                &self
                    .write_buffer
                    .as_ref()
                    .map(|(buffer, offset)| buffer.len() - offset),
            )
            .finish()
    }
}

impl PipeTransport {
    fn new<R, W>(reader: R, writer: W) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Self {
            reader: Box::pin(reader),
            writer: Box::pin(writer),
            read_buffer: Vec::new(),
            write_buffer: None,
        }
    }

    fn start_send(&mut self, text: String) -> Result<()> {
        if self.write_buffer.is_some() {
            return Err(CdpError::Io(io::Error::other(
                "CDP pipe was sent a message before its previous frame flushed",
            )));
        }
        let mut bytes = text.into_bytes();
        bytes.push(0);
        self.write_buffer = Some((bytes, 0));
        Ok(())
    }

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<()>> {
        ready!(self.poll_flush(cx))?;
        Poll::Ready(Ok(()))
    }

    fn poll_flush(&mut self, cx: &mut Context<'_>) -> Poll<Result<()>> {
        loop {
            if self.write_buffer.is_none() {
                break;
            }
            let write = {
                let (bytes, offset) = self.write_buffer.as_mut().expect("checked above");
                self.writer.as_mut().poll_write(cx, &bytes[*offset..])
            };
            match write {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(error)) => return Poll::Ready(Err(CdpError::Io(error))),
                Poll::Ready(Ok(0)) => {
                    return Poll::Ready(Err(CdpError::Io(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "CDP pipe closed while writing a message",
                    ))));
                }
                Poll::Ready(Ok(written)) => {
                    let complete = {
                        let (bytes, offset) = self.write_buffer.as_mut().expect("write is pending");
                        *offset += written;
                        *offset == bytes.len()
                    };
                    if complete {
                        self.write_buffer = None;
                    }
                }
            }
        }
        match self.writer.as_mut().poll_flush(cx) {
            Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
            Poll::Ready(Err(error)) => Poll::Ready(Err(CdpError::Io(error))),
            Poll::Pending => Poll::Pending,
        }
    }

    fn poll_next_text(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<String>>> {
        loop {
            if let Some(end) = self.read_buffer.iter().position(|byte| *byte == 0) {
                let mut frame = self.read_buffer.drain(..=end).collect::<Vec<_>>();
                frame.pop();
                if frame.is_empty() {
                    continue;
                }
                return Poll::Ready(Some(String::from_utf8(frame).map_err(|error| {
                    CdpError::Io(io::Error::new(io::ErrorKind::InvalidData, error))
                })));
            }

            let mut chunk = [0u8; 8192];
            let mut output = ReadBuf::new(&mut chunk);
            match self.reader.as_mut().poll_read(cx, &mut output) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(error)) => return Poll::Ready(Some(Err(CdpError::Io(error)))),
                Poll::Ready(Ok(())) if output.filled().is_empty() => {
                    if self.read_buffer.is_empty() {
                        return Poll::Ready(None);
                    }
                    return Poll::Ready(Some(Err(CdpError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "CDP pipe closed in the middle of a message",
                    )))));
                }
                Poll::Ready(Ok(())) => self.read_buffer.extend_from_slice(output.filled()),
            }
        }
    }
}

impl Transport {
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<()>> {
        match self {
            Self::WebSocket(stream) => match Sink::poll_ready(Pin::new(stream.as_mut()), cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
                Poll::Ready(Err(error)) => Poll::Ready(Err(CdpError::Ws(error))),
            },
            Self::Pipe(stream) => stream.poll_ready(cx),
        }
    }

    fn start_send(&mut self, text: String) -> Result<()> {
        match self {
            Self::WebSocket(stream) => {
                Sink::start_send(Pin::new(stream.as_mut()), WsMessage::Text(text.into()))
                    .map_err(CdpError::Ws)
            }
            Self::Pipe(stream) => stream.start_send(text),
        }
    }

    fn poll_flush(&mut self, cx: &mut Context<'_>) -> Poll<Result<()>> {
        match self {
            Self::WebSocket(stream) => match Sink::poll_flush(Pin::new(stream.as_mut()), cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
                Poll::Ready(Err(error)) => Poll::Ready(Err(CdpError::Ws(error))),
            },
            Self::Pipe(stream) => stream.poll_flush(cx),
        }
    }

    fn poll_next_text(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<String>>> {
        match self {
            Self::WebSocket(stream) => {
                match ready!(Stream::poll_next(Pin::new(stream.as_mut()), cx)) {
                    Some(Ok(WsMessage::Text(text))) => Poll::Ready(Some(Ok(text.to_string()))),
                    Some(Ok(WsMessage::Close(_))) | None => Poll::Ready(None),
                    Some(Ok(WsMessage::Ping(_))) | Some(Ok(WsMessage::Pong(_))) => {
                        cx.waker().wake_by_ref();
                        Poll::Pending
                    }
                    Some(Ok(message)) => {
                        Poll::Ready(Some(Err(CdpError::UnexpectedWsMessage(message))))
                    }
                    Some(Err(error)) => Poll::Ready(Some(Err(CdpError::Ws(error)))),
                }
            }
            Self::Pipe(stream) => stream.poll_next_text(cx),
        }
    }
}

impl<T: EventMessage + Unpin> Connection<T> {
    pub async fn connect(debug_ws_url: impl AsRef<str>) -> Result<Self> {
        let config = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (stream, _) = async_tungstenite::tokio::connect_async_with_config(
            debug_ws_url.as_ref(),
            Some(config),
        )
        .await?;
        Ok(Self::new(Transport::WebSocket(Box::new(stream))))
    }

    /// Connect to Chromium's `--remote-debugging-pipe`: JSON messages are terminated by NUL.
    pub fn from_pipe<R, W>(reader: R, writer: W) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Self::new(Transport::Pipe(PipeTransport::new(reader, writer)))
    }
}

impl<T: EventMessage> Connection<T> {
    fn new(transport: Transport) -> Self {
        Self {
            pending_commands: Default::default(),
            transport,
            next_id: 0,
            needs_flush: false,
            pending_flush: None,
            _marker: Default::default(),
        }
    }

    fn next_call_id(&mut self) -> CallId {
        let id = CallId::new(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// Queue a CDP call and return its command id.
    pub fn submit_command(
        &mut self,
        method: MethodId,
        session_id: Option<SessionId>,
        params: serde_json::Value,
    ) -> serde_json::Result<CallId> {
        let id = self.next_call_id();
        self.pending_commands.push_back(MethodCall {
            id,
            method,
            session_id: session_id.map(Into::into),
            params,
        });
        Ok(id)
    }

    fn start_send_next(&mut self, cx: &mut Context<'_>) -> Result<()> {
        if self.needs_flush
            && let Poll::Ready(Ok(())) = self.transport.poll_flush(cx)
        {
            self.needs_flush = false;
        }
        if self.pending_flush.is_none() && !self.needs_flush {
            if let Some(command) = self.pending_commands.pop_front() {
                tracing::trace!("Sending {:?}", command);
                let text = serde_json::to_string(&command)?;
                self.transport.start_send(text)?;
                self.pending_flush = Some(command);
            }
        }
        Ok(())
    }
}

impl<T: EventMessage + Unpin> Stream for Connection<T> {
    type Item = Result<Message<T>>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let connection = self.get_mut();
        loop {
            if let Err(error) = connection.start_send_next(cx) {
                return Poll::Ready(Some(Err(error)));
            }
            if let Some(command) = connection.pending_flush.take() {
                match connection.transport.poll_ready(cx) {
                    Poll::Ready(Ok(())) => {
                        connection.needs_flush = true;
                        continue;
                    }
                    Poll::Ready(Err(error)) => return Poll::Ready(Some(Err(error))),
                    Poll::Pending => connection.pending_flush = Some(command),
                }
            }
            break;
        }

        match ready!(connection.transport.poll_next_text(cx)) {
            Some(Ok(text)) => {
                let message = match serde_json::from_str::<Message<T>>(&text) {
                    Ok(message) => {
                        tracing::trace!("Received {:?}", message);
                        Ok(message)
                    }
                    Err(error) => {
                        tracing::debug!(target: "chromiumoxide::conn::raw_cdp::parse_errors", msg = %text, "Failed to parse raw CDP message: {error}");
                        Err(CdpError::InvalidMessage(text, error))
                    }
                };
                Poll::Ready(Some(message))
            }
            Some(Err(error)) => Poll::Ready(Some(Err(error))),
            None => Poll::Ready(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn pipe_transport_frames_multiple_nul_delimited_messages() {
        let (mut peer, stream) = tokio::io::duplex(128);
        let (reader, writer) = tokio::io::split(stream);
        let mut connection =
            Connection::<chromiumoxide_cdp::cdp::events::CdpEventMessage>::from_pipe(
                reader, writer,
            );
        let response = br#"{"id":0,"result":{}}"#;
        let mut framed = response.to_vec();
        framed.push(0);
        peer.write_all(&framed[..7]).await.unwrap();
        peer.write_all(&framed[7..]).await.unwrap();
        let message = connection.next().await.unwrap().unwrap();
        assert!(matches!(message, Message::Response(_)));

        let next = br#"{"id":1,"result":{}}"#;
        let mut framed = next.to_vec();
        framed.push(0);
        peer.write_all(&framed).await.unwrap();
        assert!(matches!(
            connection.next().await.unwrap().unwrap(),
            Message::Response(_)
        ));
    }

    #[tokio::test]
    async fn pipe_transport_writes_json_then_nul() {
        let (mut peer, stream) = tokio::io::duplex(128);
        let (reader, writer) = tokio::io::split(stream);
        let mut connection =
            Connection::<chromiumoxide_cdp::cdp::events::CdpEventMessage>::from_pipe(
                reader, writer,
            );
        connection
            .submit_command(
                MethodId::from("Browser.getVersion"),
                None,
                serde_json::json!({}),
            )
            .unwrap();
        let next = tokio::spawn(async move { connection.next().await });
        let mut bytes = Vec::new();
        let mut byte = [0; 1];
        loop {
            peer.read_exact(&mut byte).await.unwrap();
            if byte[0] == 0 {
                break;
            }
            bytes.push(byte[0]);
        }
        let command: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(command["method"], "Browser.getVersion");
        assert_eq!(command["id"], 0);
        next.abort();
    }
}
