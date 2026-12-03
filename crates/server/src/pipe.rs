//! Windows 命名管道传输。
//!
//! 一个 daemon 监听一个管道名，每个客户端连接对应一个管道实例。所有连接共享
//! 同一个 [`Server`] 与事件泵：请求各走各的连接，事件经 [`BroadcastWriter`]
//! 扇出到全部连接。
//!
//! 单例由 `first_pipe_instance(true)` 保证——同名的第二个 daemon 在创建首个
//! 实例时就会失败，不必另做锁文件。

use std::sync::Arc;

use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

use crate::connection::serve_stream;
use crate::dispatch::Server;
use crate::sink::{BroadcastWriter, ChannelWriter};

/// `ERROR_ACCESS_DENIED`：同名管道已被另一个 daemon 占住。
const ERROR_ACCESS_DENIED: i32 = 5;

/// 创建失败是否意味着「已有 daemon 在服务同名管道」。
pub fn is_already_serving(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_ACCESS_DENIED)
}

/// 已绑定的监听器；`serve` 之前不会打开数据库，抢占失败可直接退出。
pub struct Listener {
    pending: NamedPipeServer,
    name: String,
}

/// 抢占管道名。失败信息交给调用方决定退出码。
pub fn listen(name: String) -> std::io::Result<Listener> {
    let pending = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)?;
    Ok(Listener { pending, name })
}

impl Listener {
    /// 循环接受连接，直到进程退出。
    pub async fn serve(
        mut self,
        server: Arc<Server>,
        hub: Arc<BroadcastWriter>,
    ) -> std::io::Result<()> {
        loop {
            self.pending.connect().await?;
            // 先补一个待连实例再处理当前连接，客户端重连时不会踩到空档。
            let next = ServerOptions::new().create(&self.name)?;
            let connected = std::mem::replace(&mut self.pending, next);
            spawn_connection(connected, server.clone(), hub.clone());
        }
    }
}

/// 一条连接的读循环与写任务。
fn spawn_connection(conn: NamedPipeServer, server: Arc<Server>, hub: Arc<BroadcastWriter>) {
    tokio::spawn(async move {
        let (writer, mut outbox) = ChannelWriter::new();
        let id = hub.add(writer.clone());

        let (reader, mut write_half) = tokio::io::split(conn);
        // 写任务独占写半边；读循环只往 outbox 里塞行，两边互不阻塞。
        let write_task = tokio::spawn(async move {
            while let Some(line) = outbox.recv().await {
                if write_all(&mut write_half, &line).await.is_err() {
                    break;
                }
            }
        });

        let _ = serve_stream(server, BufReader::new(reader), writer.clone()).await;

        // 先摘订阅再放掉最后一个 ChannelWriter，写任务才会收到通道关闭。
        hub.remove(id);
        drop(writer);
        let _ = write_task.await;
    });
}

/// 写一行并补 `\n`。
async fn write_all(
    write_half: &mut tokio::io::WriteHalf<NamedPipeServer>,
    line: &str,
) -> std::io::Result<()> {
    write_half.write_all(line.as_bytes()).await?;
    write_half.write_all(b"\n").await?;
    write_half.flush().await
}
