//! Windows 命名管道传输。
//!
//! 与 stdio 传输同构：拆成读半边与写半边，读写由两个任务各自持有。命名管道
//! 句柄本身是双向的，`tokio::io::split` 只在每次 poll 时短暂加锁，不会让
//! 等待中的读阻塞写。

use crate::client::{Client, ClientError};

/// 连接失败（管道不存在、对端未启动等）沿用 [`ClientError::Io`]。
#[cfg(windows)]
mod imp {
    use async_trait::async_trait;
    use tokio::io::{
        split, AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf,
    };
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

    use crate::transport::{Transport, TransportRead, TransportWrite};

    /// 命名管道连接。
    pub struct PipeTransport {
        client: NamedPipeClient,
    }

    impl PipeTransport {
        /// 连接到已存在的管道实例。
        pub fn connect(name: &str) -> std::io::Result<Self> {
            Ok(Self {
                client: ClientOptions::new().open(name)?,
            })
        }
    }

    impl Transport for PipeTransport {
        type Read = PipeReader;
        type Write = PipeWriter;

        fn split(self) -> (Self::Read, Self::Write) {
            let (read, write) = split(self.client);
            (
                PipeReader {
                    inner: BufReader::new(read),
                },
                PipeWriter { inner: write },
            )
        }
    }

    /// 管道读半边。
    pub struct PipeReader {
        inner: BufReader<ReadHalf<NamedPipeClient>>,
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

    /// 管道写半边。
    pub struct PipeWriter {
        inner: WriteHalf<NamedPipeClient>,
    }

    #[async_trait]
    impl TransportWrite for PipeWriter {
        async fn send_line(&mut self, line: String) -> std::io::Result<()> {
            self.inner.write_all(line.as_bytes()).await?;
            self.inner.write_all(b"\n").await?;
            self.inner.flush().await
        }
    }
}

#[cfg(windows)]
pub use imp::PipeTransport;

impl Client {
    /// 连接已运行的 daemon。
    #[cfg(windows)]
    pub fn connect_pipe(name: &str) -> Result<Self, ClientError> {
        Ok(Self::spawn(PipeTransport::connect(name)?))
    }

    /// 连接当前用户的默认管道。
    #[cfg(windows)]
    pub fn connect_default_pipe() -> Result<Self, ClientError> {
        Self::connect_pipe(&agent_protocol::initialize::default_pipe_name())
    }

    /// 非 Windows 上命名管道不可用，返回明确错误而不是编译失败。
    #[cfg(not(windows))]
    pub fn connect_pipe(_name: &str) -> Result<Self, ClientError> {
        Err(ClientError::Io(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "named pipe transport is only supported on windows",
        )))
    }
}
