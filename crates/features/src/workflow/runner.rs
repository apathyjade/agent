//! 工作流步骤执行接口与默认注册表实现。
//!
//! [`PipelineEngine`](super::PipelineEngine) 只依赖 [`StepRunner`]，不再直接持有或
//! 锁定工具/Provider 注册表；注册表归装配层（desktop/api）所有，默认实现
//! [`RegistryStepRunner`] 在锁内只取句柄、放锁后 await，避免慢调用阻塞注册表。

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::Mutex;

use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};
use agent_llm::provider::ProviderRegistry;

/// 一次步骤执行的结果类型别名（适配 boxed future）。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 工作流步骤执行器：由装配层注入，封装 LLM 调用与工具调用。
pub trait StepRunner: Send + Sync {
    /// 执行一次纯 LLM prompt 步骤。
    fn run_llm<'a>(
        &'a self,
        prompt: &'a str,
        system_prompt: Option<&'a str>,
        model_id: Option<&'a str>,
    ) -> BoxFuture<'a, Result<String>>;

    /// 执行一次工具调用步骤；`allowed` 为本次运行的免确认勾选列表。
    fn run_tool<'a>(
        &'a self,
        tool: &'a str,
        params: Value,
        allowed: Option<&'a [String]>,
    ) -> BoxFuture<'a, Result<Value>>;

    /// 注入按需解析钩子（MCP 按需连接）；默认实现忽略。
    fn set_resolver(&self, _resolver: Arc<dyn ToolResolver>) {}
}

/// 默认执行器：持共享注册表句柄，锁外执行实际调用。
pub struct RegistryStepRunner {
    tools: Arc<Mutex<ToolRegistry>>,
    providers: Arc<Mutex<ProviderRegistry>>,
    resolver: std::sync::RwLock<Option<Arc<dyn ToolResolver>>>,
}

impl RegistryStepRunner {
    /// 用共享注册表句柄构造执行器。
    pub fn new(tools: Arc<Mutex<ToolRegistry>>, providers: Arc<Mutex<ProviderRegistry>>) -> Self {
        Self {
            tools,
            providers,
            resolver: std::sync::RwLock::new(None),
        }
    }
}

impl StepRunner for RegistryStepRunner {
    fn run_llm<'a>(
        &'a self,
        prompt: &'a str,
        system_prompt: Option<&'a str>,
        model_id: Option<&'a str>,
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            // 锁内只解析 provider 句柄，放锁后再 await 网络调用。
            let (provider, system) = {
                let providers = self.providers.lock().await;
                let mid = model_id.unwrap_or_else(|| providers.default_model_id());
                if mid.is_empty() {
                    return Err(AppError::Provider(
                        "No default model configured".to_string(),
                    ));
                }
                let provider = providers.get(mid)?;
                (provider, system_prompt.unwrap_or("").to_string())
            };
            // 工作流引擎没有会话上下文，不设缓存路由键。
            provider.prompt(&system, prompt, None).await
        })
    }

    fn run_tool<'a>(
        &'a self,
        tool: &'a str,
        params: Value,
        allowed: Option<&'a [String]>,
    ) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let resolver = self.resolver.read().ok().and_then(|guard| guard.clone());
            // 按需连接：未注册时先解析；解析内部会锁注册表，必须先放锁再调用。
            if let Some(resolver) = resolver {
                let missing = {
                    let registry = self.tools.lock().await;
                    registry.canonical_name(tool).is_none()
                };
                if missing {
                    resolver.resolve(tool).await;
                }
            }
            // 锁内只取注册表快照，放锁后再 await 执行，避免慢工具期间阻塞其他访问。
            let snapshot = { self.tools.lock().await.clone() };
            snapshot.execute_with_policy(tool, params, allowed).await
        })
    }

    fn set_resolver(&self, resolver: Arc<dyn ToolResolver>) {
        if let Ok(mut guard) = self.resolver.write() {
            *guard = Some(resolver);
        }
    }
}
