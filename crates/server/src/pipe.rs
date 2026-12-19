//! Windows 命名管道传输。
//!
//! 一个 daemon 监听一个管道名，每个客户端连接对应一个管道实例。所有连接共享
//! 同一个 [`Server`] 与事件泵：请求各走各的连接，事件经 [`BroadcastWriter`]
//! 扇出到全部连接。
//!
//! 单例由 `first_pipe_instance(true)` 保证——同名的第二个 daemon 在创建首个
//! 实例时就会失败，不必另做锁文件。

use std::future::Future;
use std::sync::Arc;

use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::task::JoinSet;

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
        self,
        server: Arc<Server>,
        hub: Arc<BroadcastWriter>,
    ) -> std::io::Result<()> {
        self.serve_with_shutdown(server, hub, std::future::pending::<()>())
            .await
    }

    /// 循环接受连接，直到关闭信号触发；退出时中止并回收全部连接任务。
    pub async fn serve_with_shutdown<F>(
        mut self,
        server: Arc<Server>,
        hub: Arc<BroadcastWriter>,
        shutdown: F,
    ) -> std::io::Result<()>
    where
        F: Future<Output = ()>,
    {
        tokio::pin!(shutdown);
        let mut connections = JoinSet::new();
        let result = loop {
            let connected = tokio::select! {
                connected = self.pending.connect() => connected,
                _ = &mut shutdown => break Ok(()),
                Some(_) = connections.join_next(), if !connections.is_empty() => continue,
            };
            if let Err(error) = connected {
                break Err(error);
            }
            // 先补一个待连实例再处理当前连接，客户端重连时不会踩到空档。
            let next = match ServerOptions::new().create(&self.name) {
                Ok(next) => next,
                Err(error) => break Err(error),
            };
            let connected = std::mem::replace(&mut self.pending, next);
            connections.spawn(run_connection(connected, server.clone(), hub.clone()));
        };

        // 关闭信号或监听失败：中止所有连接任务，释放管道名。
        connections.abort_all();
        while connections.join_next().await.is_some() {}
        result
    }
}

/// 一条连接的读循环与写任务。
///
/// 读侧退出或写侧失败（含 outbox 溢出）都会立刻结束该任务并从 hub 摘除订阅。
async fn run_connection(conn: NamedPipeServer, server: Arc<Server>, hub: Arc<BroadcastWriter>) {
    let (writer, mut outbox, mut overflow) = ChannelWriter::new();
    let id = hub.add(writer.clone());

    let (reader, mut write_half) = tokio::io::split(conn);
    {
        // 写侧独占写半边；读循环只往 outbox 里塞行，两边互不阻塞。
        let write_loop = async {
            loop {
                tokio::select! {
                    changed = overflow.changed() => {
                        if changed.is_err() || *overflow.borrow() {
                            break;
                        }
                    }
                    line = outbox.recv() => match line {
                        Some(line) => {
                            if write_all(&mut write_half, &line).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    },
                }
            }
        };
        let serve = serve_stream(server, BufReader::new(reader), writer.clone());
        tokio::pin!(write_loop);
        tokio::pin!(serve);
        tokio::select! {
            _ = &mut serve => {}
            _ = &mut write_loop => {}
        }
    }

    // 无论哪一侧先结束，都立即摘除广播订阅并清理连接任务。
    hub.remove(id);
    drop(writer);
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
