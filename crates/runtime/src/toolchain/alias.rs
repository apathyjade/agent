use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::toolchain::RuntimeType;

pub struct AliasManager {
    defaults: Arc<Mutex<HashMap<RuntimeType, String>>>,
}

impl AliasManager {
    pub fn new() -> Self {
        Self::with_defaults(HashMap::new())
    }

    pub fn with_defaults(defaults: HashMap<RuntimeType, String>) -> Self {
        Self {
            defaults: Arc::new(Mutex::new(defaults)),
        }
    }

    pub async fn get_default(&self, rt: &RuntimeType) -> Option<String> {
        let defaults = self.defaults.lock().await;
        defaults.get(rt).cloned()
    }

    pub async fn set_default(&self, rt: &RuntimeType, version: String) {
        let mut defaults = self.defaults.lock().await;
        defaults.insert(rt.clone(), version);
    }

    pub async fn resolve_alias(&self, rt: &RuntimeType, alias: &str) -> Option<String> {
        match alias {
            "default" => self.get_default(rt).await,
            _ => {
                let defaults = self.defaults.lock().await;
                defaults.get(rt).cloned()
            }
        }
    }

    pub async fn list_defaults(&self) -> HashMap<RuntimeType, String> {
        self.defaults.lock().await.clone()
    }

    pub async fn clear_default(&self, rt: &RuntimeType) {
        let mut defaults = self.defaults.lock().await;
        defaults.remove(rt);
    }
}

impl Default for AliasManager {
    fn default() -> Self {
        Self::new()
    }
}
