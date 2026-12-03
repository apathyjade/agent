//! 传输层的读写两半。
//!
//! 客户端启动后要同时读（等待响应与事件）和写（发送请求），因此传输必须能
//! 拆成互不阻塞的两半；具体实现决定底下是管道、socket 还是内存流。

use async_trait::async_trait;

/// 只读半边：按行读取。
#[async_trait]
pub trait TransportRead: Send + 'static {
    /// 读取一行（不含行尾换行）。返回 `None` 表示对端关闭。
    async fn recv_line(&mut self) -> std::io::Result<Option<String>>;
}

/// 只写半边：按行写入。
#[async_trait]
pub trait TransportWrite: Send + 'static {
    /// 写入一行，自动补行尾换行并刷新。
    async fn send_line(&mut self, line: String) -> std::io::Result<()>;
}

/// 一次连接的完整传输。
pub trait Transport: Send + 'static {
    /// 读半边。
    type Read: TransportRead;
    /// 写半边。
    type Write: TransportWrite;

    /// 拆成两个可并发的半边。
    fn split(self) -> (Self::Read, Self::Write);
}
