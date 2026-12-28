# 代码说明：client

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/client/src/client.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 请求多路复用器。
> 一个 [`Client`] 背后只有一条连接：写任务独占写半边，读任务独占读半边。
> 调用方并发发起请求时，各自拿到递增 id 与一个 oneshot 通道；读任务把
> 响应按 id 交还，把事件推给广播频道。

### 原 L19 · 文档注释
关联代码：`#[derive(Debug, thiserror::Error)]`

> 客户端调用失败的原因。

### 原 L22 · 文档注释
关联代码：`#[error("rpc error {0:?}")]`

> 服务端返回了 JSON-RPC 错误。

### 原 L25 · 文档注释
关联代码：`#[error("io error: {0}")]`

> 传输层读写失败。

### 原 L28 · 文档注释
关联代码：`#[error("connection closed")]`

> 连接已关闭（EOF、进程退出或写端失效）。

### 原 L31 · 文档注释
关联代码：`#[error("protocol error: {0}")]`

> 载荷与协议类型不匹配（编解码失败）。

### 原 L37 · 文档注释
关联代码：`pub fn code(&self) -> i64 {`

> 统一成 JSON-RPC 错误码，便于上层无差别处理。

### 原 L46 · 文档注释
关联代码：`type PendingResult = Result<serde_json::Value, ClientError>;`

> 单个请求的等待结果。

### 原 L49 · 文档注释
关联代码：`struct ConnectionState {`

> 连接状态：未完成请求与关闭标志放在同一临界区，避免关闭竞态。

### 原 L57 · 文档注释
关联代码：`pub struct Client {`

> 与单个服务端进程/管道通信的客户端。

### 原 L67 · 文档注释
关联代码：`pub fn spawn<T: Transport>(transport: T) -> Self {`

> 在给定传输上启动客户端。必须在 tokio 运行时内调用。

### 原 L93 · 文档注释
关联代码：`pub async fn initialize(`

> 握手：提交客户端版本与最后已收事件序号，返回服务端状态。
> 调用方应先检查 [`InitializeResult::is_compatible`]，再决定是否继续交互。

### 原 L110 · 行注释
关联代码：`self.last_seq.store(result.last_seq, Ordering::SeqCst);`

> 记录服务端事件流末尾序号，供事件泵衔接订阅窗口。

### 原 L115 · 文档注释
关联代码：`pub fn last_seq(&self) -> u64 {`

> 最近一次握手报告的事件流末尾序号。

### 原 L120 · 文档注释
关联代码：`pub fn subscribe(&self) -> broadcast::Receiver<EventFrame> {`

> 订阅服务端推送的事件。

### 原 L125 · 文档注释
关联代码：`pub async fn request(`

> 发起一次调用并等待结果。

### 原 L159 · 文档注释
关联代码：`async fn close(state: &SharedState) {`

> 统一的关闭路径：置位关闭标志并唤醒全部 pending 请求，幂等。

### 原 L210 · 行注释
关联代码：`log::warn!("dropping malformed frame: {e}");`

> 单帧损坏不应中断整条连接。

### 原 L222 · 行注释
关联代码：`close(&state).await;`

> 读端结束也走统一关闭路径，唤醒全部未完成请求。

## `crates/client/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod client;`

> 传输无关的 JSON-RPC 客户端。
> [`Transport`] 只描述「怎么收发一行」，不关心底下是 stdio、命名管道还是
> 内存流；[`Client`] 负责多路复用：把响应按 id 交还给对应的请求，把事件
> 广播给所有订阅者。

## `crates/client/src/pipe.rs`

### 原 L1 · 模块文档
关联代码：`use std::io;`

> 本地 IPC 传输（Windows 命名管道 / Unix 域套接字）。
> 经 `interprocess::local_socket` 统一两端，与 stdio 传输同构：拆成读半边与
> 写半边，读写由两个任务各自持有。本地套接字本身是双向字节流，
> `tokio::io::split` 只在每次 poll 时短暂加锁，不会让等待中的读阻塞写。

### 原 L21 · 文档注释
关联代码：`#[cfg(windows)]`

> Windows 命名管道前缀：协议层生成的端点名带此前缀。

### 原 L25 · 文档注释
关联代码：`fn endpoint_name(name: &str) -> io::Result<Name<'_>> {`

> 把协议层端点字符串翻译成 `interprocess` 本地套接字名字。

### 原 L45 · 文档注释
关联代码：`pub struct PipeTransport {`

> 本地 IPC 连接流。

### 原 L51 · 文档注释
关联代码：`pub async fn connect(name: &str) -> std::io::Result<Self> {`

> 连接到已运行的 daemon 端点。

### 原 L74 · 文档注释
关联代码：`pub struct PipeReader {`

> 本地 IPC 读半边。

### 原 L91 · 文档注释
关联代码：`pub struct PipeWriter {`

> 本地 IPC 写半边。

### 原 L106 · 文档注释
关联代码：`pub async fn connect_pipe(name: &str) -> Result<Self, ClientError> {`

> 连接到已运行的 daemon 端点。

### 原 L111 · 文档注释
关联代码：`pub async fn connect_default_pipe() -> Result<Self, ClientError> {`

> 连接当前用户的默认本地 IPC 端点。

## `crates/client/src/stdio.rs`

### 原 L1 · 模块文档
关联代码：`use std::process::Stdio;`

> 子进程的 stdio 传输。
> 用于把 `agent-server` 作为子进程拉起：请求走它的 stdin，响应与事件走
> 它的 stdout，stderr 继承给当前进程（日志不进协议流）。

### 原 L15 · 文档注释
关联代码：`pub struct ChildStdioTransport {`

> 子进程连接的传输句柄；拆开后由两个半边各自持有管道。

### 原 L21 · 文档注释
关联代码：`pub fn spawn(mut cmd: Command) -> std::io::Result<Self> {`

> 启动子进程并接管它的 stdin/stdout。

### 原 L48 · 行注释
关联代码：`let mut child = self.child;`

> 管道拆出后仍要回收子进程，否则会留下僵尸进程。

### 原 L65 · 文档注释
关联代码：`pub struct ChildStdoutReader {`

> 子进程 stdout 的按行读取器。

### 原 L82 · 文档注释
关联代码：`pub struct ChildStdinWriter {`

> 子进程 stdin 的按行写入器。

### 原 L96 · 文档注释
关联代码：`pub(crate) fn trim_newline(mut line: String) -> String {`

> 去掉行尾的 `\r\n` / `\n`。

### 原 L108 · 文档注释
关联代码：`pub fn spawn_child(cmd: Command) -> std::io::Result<Self> {`

> 拉起子进程并返回与之通信的客户端。

## `crates/client/src/transport.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> 传输层的读写两半。
> 客户端启动后要同时读（等待响应与事件）和写（发送请求），因此传输必须能
> 拆成互不阻塞的两半；具体实现决定底下是管道、socket 还是内存流。

### 原 L8 · 文档注释
关联代码：`#[async_trait]`

> 只读半边：按行读取。

### 原 L11 · 文档注释
关联代码：`async fn recv_line(&mut self) -> std::io::Result<Option<String>>;`

> 读取一行（不含行尾换行）。返回 `None` 表示对端关闭。

### 原 L15 · 文档注释
关联代码：`#[async_trait]`

> 只写半边：按行写入。

### 原 L18 · 文档注释
关联代码：`async fn send_line(&mut self, line: String) -> std::io::Result<()>;`

> 写入一行，自动补行尾换行并刷新。

### 原 L22 · 文档注释
关联代码：`pub trait Transport: Send + 'static {`

> 一次连接的完整传输。

### 原 L24 · 文档注释
关联代码：`type Read: TransportRead;`

> 读半边。

### 原 L26 · 文档注释
关联代码：`type Write: TransportWrite;`

> 写半边。

### 原 L29 · 文档注释
关联代码：`fn split(self) -> (Self::Read, Self::Write);`

> 拆成两个可并发的半边。

## `crates/client/tests/loopback.rs`

### 原 L54 · 文档注释
关联代码：`async fn serve_happy(stream: DuplexStream) {`

> 模拟服务端：initialize 回版本号；send 先回 accepted 再推两条事件。

### 原 L106 · 文档注释
关联代码：`async fn serve_busy(stream: DuplexStream) {`

> 模拟服务端：任何调用都回 busy。

### 原 L176 · 文档注释
关联代码：`#[tokio::test]`

> 连接关闭时所有在途请求都必须被唤醒并返回 `Closed`，之后的新请求立即失败。

### 原 L192 · 行注释
关联代码：`drop(write);`

> 收齐请求后直接断开，不发送任何响应。
