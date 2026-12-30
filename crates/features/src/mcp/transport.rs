use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use reqwest::Client;
use rmcp::model::{ClientJsonRpcMessage, ErrorData, JsonRpcMessage, ServerJsonRpcMessage};
use rmcp::service::{RoleClient, RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::Transport;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::mcp::config::McpServerConfig;

const SESSION_HEADER: &str = "mcp-session-id";
const PROTOCOL_HEADER: &str = "mcp-protocol-version";

#[derive(Debug, Clone)]
pub struct TransportError(pub String);

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TransportError {}

#[derive(Default)]
pub struct SseParser {
    buffer: String,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.buffer.push_str(chunk);
        let mut events = Vec::new();
        while let Some(index) = self.buffer.find('\n') {
            let raw = self.buffer[..index].to_string();
            self.buffer.drain(..=index);
            let line = raw.strip_suffix('\r').unwrap_or(&raw);
            if line.is_empty() {
                if let Some(event) = self.take_event() {
                    events.push(event);
                }
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("event:") {
                self.event = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.data
                    .push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
            }
        }
        events
    }

    fn take_event(&mut self) -> Option<String> {
        let event = self.event.take();
        let data_lines = std::mem::take(&mut self.data);
        let is_message = matches!(event.as_deref(), None | Some("") | Some("message"));
        if !is_message || data_lines.is_empty() {
            return None;
        }
        let data = data_lines.join("\n").trim().to_string();
        if data.is_empty() {
            None
        } else {
            Some(data)
        }
    }
}

#[derive(Clone)]
struct Shared {
    client: Client,
    url: String,
    headers: HeaderMap,
    session_id: Arc<Mutex<Option<String>>>,
    protocol_version: Arc<Mutex<Option<String>>>,
    tx: UnboundedSender<ServerJsonRpcMessage>,
}

impl Shared {
    fn build_headers(&self) -> HeaderMap {
        let mut headers = self.headers.clone();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Ok(session) = self.session_id.lock() {
            if let Some(value) = session.as_deref() {
                if let Ok(header) = HeaderValue::from_str(value) {
                    headers.insert(HeaderName::from_static(SESSION_HEADER), header);
                }
            }
        }
        if let Ok(version) = self.protocol_version.lock() {
            if let Some(value) = version.as_deref() {
                if let Ok(header) = HeaderValue::from_str(value) {
                    headers.insert(HeaderName::from_static(PROTOCOL_HEADER), header);
                }
            }
        }
        headers
    }

    async fn post(&self, item: ClientJsonRpcMessage) {
        let is_request = matches!(item, JsonRpcMessage::Request(_));
        let error_id = match &item {
            JsonRpcMessage::Request(request) => Some(request.id.clone()),
            _ => None,
        };
        let body = match serde_json::to_string(&item) {
            Ok(body) => body,
            Err(error) => {
                self.push_error(
                    format!("failed to serialize MCP message: {error}"),
                    error_id,
                );
                return;
            }
        };
        let headers = self.build_headers();
        let response = match self
            .client
            .post(&self.url)
            .headers(headers)
            .body(body)
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                self.push_error(format!("MCP HTTP request failed: {error}"), error_id);
                return;
            }
        };
        self.capture_session_headers(&response);
        let status = response.status();
        if status == reqwest::StatusCode::ACCEPTED {
            return;
        }
        if !status.is_success() {
            self.push_error(format!("MCP server returned HTTP {status}"), error_id);
            return;
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if content_type.contains("text/event-stream") {
            self.consume_sse(response, is_request).await;
            return;
        }
        let text = match response.text().await {
            Ok(text) => text,
            Err(error) => {
                self.push_error(format!("failed to read MCP response: {error}"), error_id);
                return;
            }
        };
        if text.trim().is_empty() {
            return;
        }
        match serde_json::from_str::<ServerJsonRpcMessage>(&text) {
            Ok(message) => {
                let _ = self.tx.send(message);
            }
            Err(error) => {
                self.push_error(format!("invalid MCP JSON response: {error}"), error_id);
            }
        }
    }

    async fn consume_sse(&self, response: reqwest::Response, is_request: bool) {
        let mut stream = response.bytes_stream();
        let mut parser = SseParser::new();
        loop {
            let next = if is_request {
                stream.next().await
            } else {
                match tokio::time::timeout(Duration::from_millis(150), stream.next()).await {
                    Ok(next) => next,
                    Err(_) => break,
                }
            };
            let Some(chunk) = next else {
                break;
            };
            let bytes = match chunk {
                Ok(bytes) => bytes,
                Err(_) => break,
            };
            let text = String::from_utf8_lossy(&bytes);
            for data in parser.push(&text) {
                if let Ok(message) = serde_json::from_str::<ServerJsonRpcMessage>(&data) {
                    let terminal = matches!(
                        message,
                        JsonRpcMessage::Response(_) | JsonRpcMessage::Error(_)
                    );
                    let _ = self.tx.send(message);
                    if terminal {
                        return;
                    }
                }
            }
        }
    }

    fn capture_session_headers(&self, response: &reqwest::Response) {
        if let Some(value) = response
            .headers()
            .get(SESSION_HEADER)
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(mut session) = self.session_id.lock() {
                *session = Some(value.to_string());
            }
        }
        if let Some(value) = response
            .headers()
            .get(PROTOCOL_HEADER)
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(mut version) = self.protocol_version.lock() {
                *version = Some(value.to_string());
            }
        }
    }

    fn push_error(&self, message: String, id: Option<rmcp::model::RequestId>) {
        let response = ServerJsonRpcMessage::error(ErrorData::internal_error(message, None), id);
        let _ = self.tx.send(response);
    }

    async fn delete_session(&self) {
        let session = self.session_id.lock().ok().and_then(|guard| guard.clone());
        let Some(session) = session else {
            return;
        };
        let mut headers = self.headers.clone();
        if let Ok(header) = HeaderValue::from_str(&session) {
            headers.insert(HeaderName::from_static(SESSION_HEADER), header);
        }
        let _ = self.client.delete(&self.url).headers(headers).send().await;
    }
}

pub struct HttpTransport {
    shared: Shared,
    rx: UnboundedReceiver<ServerJsonRpcMessage>,
}

impl HttpTransport {
    pub fn from_config(config: &McpServerConfig) -> Result<Self, TransportError> {
        if !config.is_http() {
            return Err(TransportError(
                "server transport is not streamable_http".to_string(),
            ));
        }
        let url = config
            .url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| TransportError("streamable_http server requires a url".to_string()))?;
        reqwest::Url::parse(url)
            .map_err(|error| TransportError(format!("invalid MCP server url '{url}': {error}")))?;
        let mut headers = HeaderMap::new();
        if let Some(entries) = &config.headers {
            for entry in entries {
                let key = entry.key.trim();
                let Some(value) = entry.plaintext() else {
                    continue;
                };
                if key.is_empty() {
                    continue;
                }
                let name = HeaderName::from_bytes(key.as_bytes()).map_err(|error| {
                    TransportError(format!("invalid header name '{key}': {error}"))
                })?;
                let header_value = HeaderValue::from_str(value).map_err(|error| {
                    TransportError(format!("invalid header value for '{key}': {error}"))
                })?;
                headers.insert(name, header_value);
            }
        }
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| TransportError(format!("failed to build HTTP client: {error}")))?;
        let (tx, rx) = mpsc::unbounded_channel();
        Ok(Self {
            shared: Shared {
                client,
                url: url.to_string(),
                headers,
                session_id: Arc::new(Mutex::new(None)),
                protocol_version: Arc::new(Mutex::new(None)),
                tx,
            },
            rx,
        })
    }
}

impl Transport<RoleClient> for HttpTransport {
    type Error = TransportError;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleClient>,
    ) -> impl std::future::Future<Output = Result<(), Self::Error>> + Send + 'static {
        let shared = self.shared.clone();
        async move {
            tokio::spawn(async move {
                shared.post(item).await;
            });
            Ok(())
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleClient>> {
        self.rx.recv().await
    }

    fn close(&mut self) -> impl std::future::Future<Output = Result<(), Self::Error>> + Send {
        let shared = self.shared.clone();
        async move {
            shared.delete_session().await;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_parser_extracts_message_data_and_joins_multiline() {
        let mut parser = SseParser::new();
        assert!(parser.push("event: message\ndata: {\"a\":").is_empty());
        let events = parser.push("1}\n\ndata: {\"b\":2}\r\n\r\n");
        assert_eq!(
            events,
            vec!["{\"a\":1}".to_string(), "{\"b\":2}".to_string()]
        );
    }

    #[test]
    fn sse_parser_ignores_comments_non_message_events_and_empty_data() {
        let mut parser = SseParser::new();
        let events = parser.push(": ping\n\nevent: endpoint\ndata: ignored\n\n");
        assert!(events.is_empty());
        let events = parser.push("event: message\ndata:\n\n");
        assert!(events.is_empty());
    }

    #[test]
    fn http_transport_rejects_config_without_url() {
        let config: crate::mcp::config::McpServerConfig =
            serde_json::from_str(r#"{"id":"h1","name":"remote","command":"","args":[]}"#)
                .expect("config");
        assert!(HttpTransport::from_config(&config).is_err());
    }
}
