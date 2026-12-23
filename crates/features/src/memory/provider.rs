//! 记忆 provider 统一接口：召回与写入。

use std::path::Path;

use async_trait::async_trait;

use agent_core::error::Result;

/// 记忆 provider：极薄的两方法接口。
#[async_trait]
pub trait MemoryProvider: Send + Sync {
    /// 召回与 `query` 相关的记忆文本；无内容时返回 `None`。
    async fn recall(
        &self,
        query: &str,
        limit: usize,
        workspace: Option<&Path>,
    ) -> Result<Option<String>>;

    /// 写入一条持久记忆。
    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
}
