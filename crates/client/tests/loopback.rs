use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tokio::io::{
    duplex, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf,
};

use agent_client::{Client, ClientError, Transport, TransportRead, TransportWrite};
use agent_protocol::jsonrpc::{codes, decode, encode, EventFrame, Message, RpcError};

struct TestTransport(DuplexStream);

impl Transport for TestTransport {
    type Read = TestReader;
    type Write = TestWriter;

    fn split(self) -> (Self::Read, Self::Write) {
        let (read, write) = tokio::io::split(self.0);
        (TestReader(BufReader::new(read)), TestWriter(write))
    }
}

struct TestReader(BufReader<ReadHalf<DuplexStream>>);

#[async_trait]
impl TransportRead for TestReader {
    async fn recv_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        if self.0.read_line(&mut buf).await? == 0 {
            return Ok(None);
        }
        Ok(Some(buf.trim_end_matches(['\r', '\n']).to_string()))
    }
}

struct TestWriter(WriteHalf<DuplexStream>);

#[async_trait]
impl TransportWrite for TestWriter {
    async fn send_line(&mut self, line: String) -> std::io::Result<()> {
        self.0.write_all(line.as_bytes()).await?;
        self.0.write_all(b"\n").await?;
        self.0.flush().await
    }
}

async fn send(write: &mut WriteHalf<DuplexStream>, msg: &Message) {
    write.write_all(encode(msg).as_bytes()).await.unwrap();
    write.write_all(b"\n").await.unwrap();
    write.flush().await.unwrap();
}

/// 模拟服务端：initialize 回版本号；send 先回 accepted 再推两条事件。
async fn serve_happy(stream: DuplexStream) {
    let (read, mut write) = tokio::io::split(stream);
    let mut reader = BufReader::new(read);
    loop {
        let mut buf = String::new();
        if reader.read_line(&mut buf).await.unwrap() == 0 {
            return;
        }
        let msg = decode(buf.trim()).unwrap();
        let Message::Request(req) = msg else {
            panic!("server expected a request");
        };
        match req.method.as_str() {
            "initialize" => {
                send(
                    &mut write,
                    &Message::Response {
                        id: req.id,
                        result: json!({ "protocol_version": 1 }),
                    },
                )
                .await;
            }
            "session.send_message_stream" => {
                send(
                    &mut write,
                    &Message::Response {
                        id: req.id,
                        result: json!({ "accepted": true }),
                    },
                )
                .await;
                for seq in 1..=2 {
                    send(
                        &mut write,
                        &Message::Event(EventFrame {
                            topic: "stream_chunk".into(),
                            seq,
                            session_id: Some("s1".into()),
                            turn_id: Some("t1".into()),
                            payload: json!({ "content": format!("chunk-{seq}") }),
                        }),
                    )
                    .await;
                }
            }
            other => panic!("unexpected method {other}"),
        }
    }
}

/// 模拟服务端：任何调用都回 busy。
async fn serve_busy(stream: DuplexStream) {
    let (read, mut write) = tokio::io::split(stream);
    let mut reader = BufReader::new(read);
    let mut buf = String::new();
    if reader.read_line(&mut buf).await.unwrap() == 0 {
        return;
    }
    let Message::Request(req) = decode(buf.trim()).unwrap() else {
        panic!("server expected a request");
    };
    send(
        &mut write,
        &Message::Error {
            id: req.id,
            error: RpcError::new(codes::BUSY, "busy"),
        },
    )
    .await;
}

#[tokio::test]
async fn request_response_and_events_are_demultiplexed() {
    let (client_half, server_half) = duplex(64 * 1024);
    tokio::spawn(serve_happy(server_half));

    let client = Client::spawn(TestTransport(client_half));
    let mut events = client.subscribe();

    let v = client.request("initialize", json!({})).await.unwrap();
    assert_eq!(v["protocol_version"], 1);

    let v = client
        .request(
            "session.send_message_stream",
            json!({ "session_id": "s1", "turn_id": "t1" }),
        )
        .await
        .unwrap();
    assert_eq!(v["accepted"], true);

    let e1 = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("event should arrive")
        .unwrap();
    assert_eq!(e1.seq, 1);
    assert_eq!(e1.turn_id.as_deref(), Some("t1"));

    let e2 = tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("second event should arrive")
        .unwrap();
    assert_eq!(e2.seq, 2);
}

#[tokio::test]
async fn error_response_maps_to_rpc_error() {
    let (client_half, server_half) = duplex(64 * 1024);
    tokio::spawn(serve_busy(server_half));

    let client = Client::spawn(TestTransport(client_half));
    let err = client
        .request("session.send_message_stream", json!({}))
        .await
        .unwrap_err();

    assert!(matches!(err, ClientError::Rpc(_)));
    assert_eq!(err.code(), 1001);
}

/// 连接关闭时所有在途请求都必须被唤醒并返回 `Closed`，之后的新请求立即失败。
#[tokio::test]
async fn close_wakes_all_pending_requests_without_hanging() {
    let (client_half, server_half) = duplex(64 * 1024);
    tokio::spawn(async move {
        let (read, write) = tokio::io::split(server_half);
        let mut reader = BufReader::new(read);
        let mut buf = String::new();
        let mut seen = 0usize;
        while seen < 16 {
            buf.clear();
            match reader.read_line(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(_) => seen += 1,
            }
        }
        // 收齐请求后直接断开，不发送任何响应。
        drop(write);
        drop(reader);
    });

    let client = std::sync::Arc::new(Client::spawn(TestTransport(client_half)));
    let mut handles = Vec::new();
    for _ in 0..16 {
        let client = client.clone();
        handles.push(tokio::spawn(async move {
            client.request("slow.call", json!({})).await
        }));
    }

    for handle in handles {
        let result = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("pending request must not hang")
            .expect("request task should not panic");
        assert!(
            matches!(result, Err(ClientError::Closed)),
            "expected Closed, got {result:?}"
        );
    }

    let late = tokio::time::timeout(
        Duration::from_secs(1),
        client.request("late.call", json!({})),
    )
    .await
    .expect("late request must return immediately")
    .unwrap_err();
    assert!(matches!(late, ClientError::Closed));
}
