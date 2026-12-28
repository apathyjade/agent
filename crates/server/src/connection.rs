use std::sync::Arc;

use agent_protocol::jsonrpc::{self, Message};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};
use tokio::task::JoinSet;

use crate::dispatch::Server;
use crate::sink::LineWriter;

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
            Err(error) => writer.write_line(jsonrpc::encode(&Message::Error { id: 0, error })),
        }
    }

    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    Ok(())
}
