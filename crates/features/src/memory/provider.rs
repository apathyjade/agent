use std::path::Path;

use async_trait::async_trait;

use agent_core::error::Result;

#[async_trait]
pub trait MemoryProvider: Send + Sync {
    async fn recall(
        &self,
        query: &str,
        limit: usize,
        workspace: Option<&Path>,
    ) -> Result<Option<String>>;

    async fn remember(&self, content: &str, workspace: Option<&Path>) -> Result<()>;
}
