use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::Mutex;

use agent_core::error::{AppError, Result};
use agent_engine::tools::registry::{ToolRegistry, ToolResolver};
use agent_llm::provider::ProviderRegistry;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait StepRunner: Send + Sync {
    fn run_llm<'a>(
        &'a self,
        prompt: &'a str,
        system_prompt: Option<&'a str>,
        model_id: Option<&'a str>,
    ) -> BoxFuture<'a, Result<String>>;

    fn run_tool<'a>(
        &'a self,
        tool: &'a str,
        params: Value,
        allowed: Option<&'a [String]>,
    ) -> BoxFuture<'a, Result<Value>>;

    fn set_resolver(&self, _resolver: Arc<dyn ToolResolver>) {}
}

pub struct RegistryStepRunner {
    tools: Arc<Mutex<ToolRegistry>>,
    providers: Arc<Mutex<ProviderRegistry>>,
    resolver: std::sync::RwLock<Option<Arc<dyn ToolResolver>>>,
}

impl RegistryStepRunner {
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
            if let Some(resolver) = resolver {
                let missing = {
                    let registry = self.tools.lock().await;
                    registry.canonical_name(tool).is_none()
                };
                if missing {
                    resolver.resolve(tool).await;
                }
            }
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
