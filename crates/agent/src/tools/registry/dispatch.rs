use std::future::Future;
use std::path::Path;

use serde_json::Value;

use agent_core::error::{AppError, Result};
use agent_llm::provider::{apply_workspace_trust, decide, ApprovalDecision};

use super::ToolRegistry;

impl ToolRegistry {
    pub fn execute(
        &self,
        name: &str,
        input: Value,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy(name, input, None)
    }

    pub fn execute_with_policy(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy_in_session(name, input, allowed, None)
    }

    pub fn execute_with_policy_in_session(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        session_id: Option<&str>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, None, session_id)
    }

    pub fn execute_in_workspace(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        base: Option<&Path>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, base, None)
    }

    pub fn execute_in_workspace_with_session(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        let denied = allowed.is_some_and(|list| !self.allowed_in_scope(name, list));
        let name_owned = name.to_string();
        let base_owned = base.map(Path::to_path_buf);
        let session_owned = session_id.map(str::to_string);
        async move {
            if denied {
                if let Some(gate) = self.gate.as_ref() {
                    let call_id = format!("scope-{}", uuid::Uuid::new_v4());
                    let tool_name = self
                        .canonical_name(&name_owned)
                        .unwrap_or_else(|| name_owned.clone());
                    let reason = format!("工具 '{}' 未在当前勾选范围内，需要确认后执行", tool_name);
                    let approved = gate.request(&call_id, &tool_name, &input, &reason).await;
                    if approved {
                        return self
                            .run_entry(
                                &name_owned,
                                input,
                                base_owned.as_deref(),
                                session_owned.as_deref(),
                            )
                            .await;
                    }
                    return Err(AppError::ApprovalDenied(
                        "用户拒绝了这次工具调用".to_string(),
                    ));
                }
                return Err(AppError::Tool(format!(
                    "工具 '{}' 未在当前勾选范围内，需要人工确认后执行",
                    name_owned
                )));
            }
            self.run_entry(
                &name_owned,
                input,
                base_owned.as_deref(),
                session_owned.as_deref(),
            )
            .await
        }
    }

    async fn run_entry(
        &self,
        name: &str,
        input: Value,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> Result<Value> {
        let name_owned = name.to_string();
        let entry = match base.or(self.root.as_deref()) {
            Some(root) => self.bind_entry(self.get(&name_owned)?, Some(root), session_id),
            None => self.get(&name_owned)?,
        };

        if let Some(gate) = &self.gate {
            let footprint = entry.footprint_for(&input);
            let definition = entry.tool.definition();
            match apply_workspace_trust(
                decide(
                    gate.policy(),
                    definition.name.as_str(),
                    &definition.annotations,
                    footprint.as_ref(),
                ),
                gate.policy(),
                definition.name.as_str(),
                footprint.as_ref(),
                base.or(self.root.as_deref()),
            ) {
                ApprovalDecision::Allow => {}
                ApprovalDecision::Confirm => {
                    let call_id = format!("deep-{}", uuid::Uuid::new_v4());
                    let approved = gate
                        .request(
                            &call_id,
                            definition.name.as_str(),
                            &input,
                            "这次工具调用可能修改数据，需要你确认",
                        )
                        .await;
                    if !approved {
                        return Err(AppError::ApprovalDenied(
                            "用户拒绝了这次工具调用".to_string(),
                        ));
                    }
                }
            }
        }

        let output = entry
            .tool
            .run(input)
            .await
            .map_err(|e| AppError::Tool(format!("工具 '{}' 执行失败：{}", name_owned, e)))?;

        let rendered = output.render();
        Ok(serde_json::from_str(&rendered).unwrap_or(Value::String(rendered)))
    }
}
