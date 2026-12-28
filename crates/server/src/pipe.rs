//! 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）。
//!
//! 经 `interprocess::local_socket` 统一两端：Windows 映射到命名管道（首个实例带
//! `FILE_FLAG_FIRST_PIPE_INSTANCE`，天然单例），Unix 映射到文件系统域套接字
//! （权限 `0600`，监听器 Drop 时自动 unlink，崩溃残留的陈旧 socket 在 `listen`
//! 时探测并回收）。
//!
//! 一个 daemon 监听一个端点，每个客户端连接对应一个独立流。所有连接共享同一
//! [`Server`] 与事件泵：请求各走各的连接，事件经 [`BroadcastWriter`] 扇出到
//! 全部连接。

use std::future::Future;
use std::io;
use std::sync::Arc;

use interprocess::local_socket::tokio::{Listener as LocalListener, Stream as LocalStream};
use interprocess::local_socket::traits::tokio::Listener as _;
#[cfg(unix)]
use interprocess::local_socket::{ConnectOptions, GenericFilePath, ToFsName};
#[cfg(windows)]
use interprocess::local_socket::{GenericNamespaced, ToNsName};
use interprocess::local_socket::{ListenerOptions, Name};
#[cfg(unix)]
use interprocess::os::unix::local_socket::ListenerOptionsExt;
use tokio::io::{AsyncWrite, AsyncWriteExt, BufReader};
use tokio::task::JoinSet;

use crate::connection::serve_stream;
use crate::dispatch::Server;
use crate::sink::{BroadcastWriter, ChannelWriter};

/// Windows 命名管道前缀：协议层生成的端点名带此前缀。
#[cfg(windows)]
const PIPE_PREFIX: &str = r"\\.\pipe\";
/// `ERROR_ACCESS_DENIED`：同名命名管道首个实例已被另一 daemon 占住。
#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;

/// 把协议层端点字符串翻译成 `interprocess` 本地套接字名字。
fn endpoint_name(name: &str) -> io::Result<Name<'_>> {
    #[cfg(windows)]
    {
        let short = name.strip_prefix(PIPE_PREFIX).unwrap_or(name);
        short.to_ns_name::<GenericNamespaced>()
    }
    #[cfg(unix)]
    {
        name.to_fs_name::<GenericFilePath>()
    }
    #[cfg(not(any(windows, unix)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "local socket transport is not supported on this platform",
        ))
    }
}

/// 创建失败是否意味着「已有 daemon 在服务同一端点」。
///
/// Windows 命名管道首个实例被占用时返回 `ERROR_ACCESS_DENIED`；Unix 域套接字
/// 已存在活跃监听者时返回 `AddrInUse`。
pub fn is_already_serving(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    if error.raw_os_error() == Some(ERROR_ACCESS_DENIED) {
        return true;
    }
    error.kind() == io::ErrorKind::AddrInUse
}

/// 已绑定的监听器；`serve` 之前不会打开数据库，抢占失败可直接退出。
pub struct Listener {
    inner: LocalListener,
    endpoint: String,
}

/// 抢占端点。失败信息交给调用方决定退出码。
pub fn listen(name: String) -> io::Result<Listener> {
    match create_listener(&name) {
        Ok(inner) => Ok(Listener {
            inner,
            endpoint: name,
        }),
        // Unix 崩溃残留：AddrInUse 且探测连接失败时删除陈旧 socket 再重试一次。
        #[cfg(unix)]
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            if reclaim_stale_socket(&name) {
                let inner = create_listener(&name)?;
                Ok(Listener {
                    inner,
                    endpoint: name,
                })
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

/// 用统一配置创建监听器：Unix 附加 `0600` 权限。
fn create_listener(name: &str) -> io::Result<LocalListener> {
    let endpoint = endpoint_name(name)?;
    let options = ListenerOptions::new().name(endpoint);
    #[cfg(unix)]
    let options = options.mode(0o600);
    options.create_tokio()
}

/// 判断并回收陈旧 Unix socket；返回 `true` 表示已删除旧文件可重试创建。
///
/// 能连上说明有活跃 daemon（不能动它的 socket 文件）；连不上说明是残留文件。
#[cfg(unix)]
fn reclaim_stale_socket(name: &str) -> bool {
    let endpoint = match endpoint_name(name) {
        Ok(endpoint) => endpoint,
        Err(_) => return false,
    };
    if ConnectOptions::new().name(endpoint).connect_sync().is_ok() {
        return false;
    }
    match std::fs::remove_file(name) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(error) => {
            log::warn!("failed to remove stale socket {name}: {error}");
            false
        }
    }
}

impl Listener {
    /// 循环接受连接，直到进程退出。
    pub async fn serve(self, server: Arc<Server>, hub: Arc<BroadcastWriter>) -> io::Result<()> {
        self.serve_with_shutdown(server, hub, std::future::pending::<()>())
            .await
    }

    /// 循环接受连接，直到关闭信号触发；退出时中止并回收全部连接任务。
    pub async fn serve_with_shutdown<F>(
        self,
        server: Arc<Server>,
        hub: Arc<BroadcastWriter>,
        shutdown: F,
    ) -> io::Result<()>
    where
        F: Future<Output = ()>,
    {
        let endpoint = self.endpoint;
        // accept 循环独立成任务：interprocess 的 accept 不假设可反复取消，
        // 只在停机时整体 abort（丢弃内部 JoinSet 同时中止全部连接任务）。
        let mut accept_task = tokio::spawn(accept_loop(self.inner, server, hub));
        tokio::pin!(shutdown);
        let result = tokio::select! {
            joined = &mut accept_task => match joined {
                Ok(result) => result,
                Err(error) if error.is_cancelled() => Ok(()),
                Err(error) => Err(io::Error::other(format!("accept task failed: {error}"))),
            },
            _ = &mut shutdown => {
                accept_task.abort();
                let _ = accept_task.await;
                Ok(())
            }
        };
        log::info!("listener on {endpoint} stopped");
        result
    }
}

/// 接受连接并派生每连接任务；已结束的连接任务就地回收。
async fn accept_loop(
    listener: LocalListener,
    server: Arc<Server>,
    hub: Arc<BroadcastWriter>,
) -> io::Result<()> {
    let mut connections = JoinSet::new();
    loop {
        let stream = listener.accept().await?;
        connections.spawn(run_connection(stream, server.clone(), hub.clone()));
        while connections.try_join_next().is_some() {}
    }
}

/// 一条连接的读循环与写任务。
///
/// 读侧退出或写侧失败（含 outbox 溢出）都会立刻结束该任务并从 hub 摘除订阅。
async fn run_connection(conn: LocalStream, server: Arc<Server>, hub: Arc<BroadcastWriter>) {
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

/// 写一行并带 `\n`。
async fn write_all<W>(write_half: &mut W, line: &str) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    write_half.write_all(line.as_bytes()).await?;
    write_half.write_all(b"\n").await?;
    write_half.flush().await
}
