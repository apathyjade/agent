//! 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）。
//!
//! 经 `interprocess::local_socket` 统一两端，与 stdio 传输同构：拆成读半边与
//! 写半边，读写由两个任务各自持有。本地套接字本身是双向字节流，
//! `tokio::io::split` 只在每次 poll 时短暂加锁，不会让等待中的读阻塞写。

use std::io;

use async_trait::async_trait;
use interprocess::local_socket::tokio::Stream as LocalStream;
use interprocess::local_socket::{ConnectOptions, Name};
#[cfg(unix)]
use interprocess::local_socket::{GenericFilePath, ToFsName};
#[cfg(windows)]
use interprocess::local_socket::{GenericNamespaced, ToNsName};
use tokio::io::{split, AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};

use crate::client::{Client, ClientError};
use crate::transport::{Transport, TransportRead, TransportWrite};

/// Windows 命名管道前缀：协议层生成的端点名带此前缀。
#[cfg(windows)]
const PIPE_PREFIX: &str = r"\\.\pipe\";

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

/// 本地 IPC 连接流。
pub struct PipeTransport {
    stream: LocalStream,
}

impl PipeTransport {
    /// 连接到已运行的 daemon 端点。
    pub async fn connect(name: &str) -> std::io::Result<Self> {
        let endpoint = endpoint_name(name)?;
        let stream = ConnectOptions::new().name(endpoint).connect_tokio().await?;
        Ok(Self { stream })
    }
}

impl Transport for PipeTransport {
    type Read = PipeReader;
    type Write = PipeWriter;

    fn split(self) -> (Self::Read, Self::Write) {
        let (read, write) = split(self.stream);
        (
            PipeReader {
                inner: BufReader::new(read),
            },
            PipeWriter { inner: write },
        )
    }
}

/// 本地 IPC 读半边。
pub struct PipeReader {
    inner: BufReader<ReadHalf<LocalStream>>,
}

#[async_trait]
impl TransportRead for PipeReader {
    async fn recv_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        let n = self.inner.read_line(&mut buf).await?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(crate::stdio::trim_newline(buf)))
    }
}

/// 本地 IPC 写半边。
pub struct PipeWriter {
    inner: WriteHalf<LocalStream>,
}

#[async_trait]
impl TransportWrite for PipeWriter {
    async fn send_line(&mut self, line: String) -> std::io::Result<()> {
        self.inner.write_all(line.as_bytes()).await?;
        self.inner.write_all(b"\n").await?;
        self.inner.flush().await
    }
}

impl Client {
    /// 连接到已运行的 daemon 端点。
    pub async fn connect_pipe(name: &str) -> Result<Self, ClientError> {
        Ok(Self::spawn(PipeTransport::connect(name).await?))
    }

    /// 连接当前用户的默认本地 IPC 端点。
    pub async fn connect_default_pipe() -> Result<Self, ClientError> {
        Self::connect_pipe(&agent_protocol::initialize::default_pipe_name()).await
    }
}
