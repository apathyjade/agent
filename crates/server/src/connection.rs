//! 单条连接的读循环。
//!
//! stdio 与命名管道共用这一段：逐行读帧，每个请求交给独立任务处理，因此同一
//! 连接上的后续请求不会被上面的回合阻塞。响应先写、补发帧后写。

use std::sync::Arc;

use agent_protocol::jsonrpc::{self, Message};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};
use tokio::task::JoinSet;

use crate::dispatch::Server;
use crate::sink::LineWriter;

/// 在一条连接上服务直到对端关闭。
///
/// 关闭时等所有已派发的请求落地，避免丢掉最后一条响应。
pub async fn serve_stream<R>(
    server: Arc<Server>,
    mut reader: R,
    writer: Arc<dyn LineWriter>,
) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
{
    let mut tasks = JoinSet::new();
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        let frame = line.trim_end_matches(['\r', '\n']);
        if frame.is_empty() {
            continue;
        }

        match jsonrpc::decode(frame) {
            Ok(message) => {
                let server = server.clone();
                let writer = writer.clone();
                tasks.spawn(async move {
                    let outcome = server.handle(message).await;
                    if let Some(response) = outcome.response {
                        writer.write_line(jsonrpc::encode(&response));
                    }
                    for frame in outcome.replay {
                        writer.write_line(jsonrpc::encode(&Message::Event(frame)));
                    }
                });
            }
            // 解析失败的帧没有可用的 id；按 JSON-RPC 惯例用 0 占位。
            Err(error) => writer.write_line(jsonrpc::encode(&Message::Error { id: 0, error })),
        }
    }

    while tasks.join_next().await.is_some() {}
    Ok(())
}
