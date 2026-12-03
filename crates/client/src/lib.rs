//! 传输无关的 JSON-RPC 客户端。
//!
//! [`Transport`] 只描述「怎么收发一行」，不关心底下是 stdio、命名管道还是
//! 内存流；[`Client`] 负责多路复用：把响应按 id 交还给对应的请求，把事件
//! 广播给所有订阅者。

pub mod client;
pub mod pipe;
pub mod stdio;
pub mod transport;

pub use client::{Client, ClientError};
pub use transport::{Transport, TransportRead, TransportWrite};
