//! 子进程的 stdio 传输。
//!
//! 用于把 `agent-server` 作为子进程拉起：请求走它的 stdin，响应与事件走
//! 它的 stdout，stderr 继承给当前进程（日志不进协议流）。

use std::process::Stdio;

use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::client::Client;
use crate::transport::{Transport, TransportRead, TransportWrite};

/// 子进程连接的传输句柄；拆开后由两个半边各自持有管道。
pub struct ChildStdioTransport {
    child: Child,
}

impl ChildStdioTransport {
    /// 启动子进程并接管它的 stdin/stdout。
    pub fn spawn(mut cmd: Command) -> std::io::Result<Self> {
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        Ok(Self { child })
    }
}

impl Transport for ChildStdioTransport {
    type Read = ChildStdoutReader;
    type Write = ChildStdinWriter;

    fn split(mut self) -> (Self::Read, Self::Write) {
        let stdin = self
            .child
            .stdin
            .take()
            .expect("stdin is piped by ChildStdioTransport::spawn");
        let stdout = self
            .child
            .stdout
            .take()
            .expect("stdout is piped by ChildStdioTransport::spawn");

        // 管道拆出后仍要回收子进程，否则会留下僵尸进程。
        let mut child = self.child;
        tokio::spawn(async move {
            if let Ok(status) = child.wait().await {
                log::info!("agent-server exited with {status}");
            }
        });

        (
            ChildStdoutReader {
                inner: BufReader::new(stdout),
            },
            ChildStdinWriter { inner: stdin },
        )
    }
}

/// 子进程 stdout 的按行读取器。
pub struct ChildStdoutReader {
    inner: BufReader<ChildStdout>,
}

#[async_trait]
impl TransportRead for ChildStdoutReader {
    async fn recv_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        let n = self.inner.read_line(&mut buf).await?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(trim_newline(buf)))
    }
}

/// 子进程 stdin 的按行写入器。
pub struct ChildStdinWriter {
    inner: ChildStdin,
}

#[async_trait]
impl TransportWrite for ChildStdinWriter {
    async fn send_line(&mut self, line: String) -> std::io::Result<()> {
        self.inner.write_all(line.as_bytes()).await?;
        self.inner.write_all(b"\n").await?;
        self.inner.flush().await
    }
}

/// 去掉行尾的 `\r\n` / `\n`。
pub(crate) fn trim_newline(mut line: String) -> String {
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    line
}

impl Client {
    /// 拉起子进程并返回与之通信的客户端。
    pub fn spawn_child(cmd: Command) -> std::io::Result<Self> {
        Ok(Self::spawn(ChildStdioTransport::spawn(cmd)?))
    }
}
