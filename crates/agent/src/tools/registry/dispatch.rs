//! 工具执行分发：作用域守门、审批判定与结果渲染。

use std::future::Future;
use std::path::Path;

use serde_json::Value;

use agent_core::error::{AppError, Result};
use agent_llm::provider::{apply_workspace_trust, decide, ApprovalDecision};

use super::ToolRegistry;

impl ToolRegistry {
    /// 以 JSON 对象调用工具，不施加调用期作用域限制。
    ///
    /// 返回 JSON 的工具直接解析；返回纯文本的工具则原样包成字符串。
    /// 不做「解析失败即报错」——工具输出形态本来就允许是文本。
    pub fn execute(
        &self,
        name: &str,
        input: Value,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy(name, input, None)
    }

    /// 带调用期作用域的调用：`allowed` 为 `None` 表示不限制。
    ///
    /// 这是 Rig 之外三条旁路（deep 路径、MCP 桥接、工作流）的唯一守门点：
    /// 工具名先归一别名再比对；未勾选时向审批网关请求确认，只有用户拒绝
    /// 或没有确认通道时才失败。
    pub fn execute_with_policy(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_with_policy_in_session(name, input, allowed, None)
    }

    /// 同 [`Self::execute_with_policy`]，但把会话归属透传给 shell。
    pub fn execute_with_policy_in_session(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        session_id: Option<&str>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, None, session_id)
    }

    /// 带工作区的调用：内置工具绑定到 `base`；`None` 时用默认根目录。
    pub fn execute_in_workspace(
        &self,
        name: &str,
        input: Value,
        allowed: Option<&[String]>,
        base: Option<&Path>,
    ) -> impl Future<Output = Result<Value>> + Send + '_ {
        self.execute_in_workspace_with_session(name, input, allowed, base, None)
    }

    /// 同 [`Self::execute_in_workspace`]，但附带会话归属。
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
                // 不做硬拒绝：未勾选的工具先问用户，只有用户拒绝才失败。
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

    /// 真正执行工具条目（审批闸门 + 运行 + 结果渲染）。
    async fn run_entry(
        &self,
        name: &str,
        input: Value,
        base: Option<&Path>,
        session_id: Option<&str>,
    ) -> Result<Value> {
        let name_owned = name.to_string();
        // deep 路径没有会话工作区，统一绑定到默认根目录，保证相对路径不落进程 CWD。
        let entry = match base.or(self.root.as_deref()) {
            Some(root) => self.bind_entry(self.get(&name_owned)?, Some(root), session_id),
            None => self.get(&name_owned)?,
        };

        // 审批闸门：deep 路径没有 Rig 的 dispatch hook，必须在注册表入口
        // 走同一套判定，否则同一条策略在两条路径上不一致。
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
