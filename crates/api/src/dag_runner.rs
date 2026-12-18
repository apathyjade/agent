//! DAG 任务模式调度器：在 [`ToolLoop`] 之上按依赖图执行隔离、静默的节点回合。
//!
//! 节点执行不创建子会话、不写父会话消息、不推送流式事件；
//! 状态变更仅经 [`TaskStateStore::save`] 落库并触发 `task_state_updated`。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use rig::completion::Message;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use agent_core::db::repository::Database;
use agent_core::prompts::PromptCatalog;
use agent_core::task_mode::TaskMode;
use agent_core::util::truncate_chars;
use agent_engine::agents_catalog::agent_def::{AgentCatalog, AgentMode};
use agent_engine::agents_catalog::profile::{self, AgentProfile, ConcurrencyClass};
use agent_engine::fast_loop::ToolLoop;
use agent_engine::tools::plan_dag::{DagEdge, DagNode, DagRequest};
use agent_engine::tools::task_executor::{TaskExecutor, TaskPlan, TaskRunOutcome};
use agent_engine::tools::policy::RunPolicy;
use agent_engine::tools::registry::ToolRegistry;
use agent_engine::tools::task::TaskStateStore;
use agent_llm::provider::ProviderRegistry;

/// 单节点持久化结果的最大字符数。
const NODE_RESULT_MAX_CHARS: usize = 2000;
/// 单节点错误文本的最大字符数。
const NODE_ERROR_MAX_CHARS: usize = 500;
/// 注入直接上游结果时的单节点最大字符数。
const UPSTREAM_INPUT_MAX_CHARS: usize = 2000;
/// 汇总结果中单节点摘要的最大字符数。
const NODE_SUMMARY_MAX_CHARS: usize = 200;
/// 返回给主模型的汇总文本总长上限。
const TOTAL_SUMMARY_MAX_CHARS: usize = 4000;

/// 节点状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NodeStatus {
    /// 等待上游完成。
    Pending,
    /// 正在执行。
    Running,
    /// 执行成功。
    Completed,
    /// 执行失败。
    Failed,
    /// 因上游失败或取消而跳过。
    Skipped,
}

/// 单个节点的持久化状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DagNodeState {
    id: String,
    role: String,
    instruction: String,
    #[serde(default)]
    needs: Vec<String>,
    /// 所属意图 id；模型拆图时标注，用于任务分组展示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    intent_id: Option<String>,
    /// 本节点解析后的意图能力快照。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolved_intent: Option<serde_json::Value>,
    status: NodeStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// 写入 `session_task_state` 的 DAG 载荷。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DagPayload {
    kind: String,
    rationale: String,
    nodes: Vec<DagNodeState>,
    edges: Vec<DagEdge>,
}

/// 节点执行时叠加意图能力后的运行参数。
struct NodeRuntime {
    model_id: String,
    max_turns: usize,
    policy: Option<RunPolicy>,
    system_prompt: String,
}

/// 把意图能力叠加到节点运行参数：模型、回合上限、工具权限与提示词附录。
fn node_runtime(
    context: &RunContext,
    role: &ResolvedRole,
    max_turns: usize,
    intent: Option<&crate::intent_resolver::ResolvedIntent>,
) -> NodeRuntime {
    let max_turns = intent
        .and_then(|resolved| resolved.max_turns)
        .map(|cap| max_turns.min(cap.max(1)))
        .unwrap_or(max_turns)
        .clamp(1, 100);
    let model_id = intent
        .and_then(|resolved| resolved.model_override.as_deref())
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .unwrap_or(context.model_id.as_str())
        .to_string();
    let mut policy = context.policy.clone();
    if let Some(resolved) = intent {
        if !resolved.tool_permissions.is_empty() {
            let mut merged = policy.take().unwrap_or_default();
            crate::intent_resolver::apply_intent_permissions(
                &mut merged,
                &resolved.tool_permissions,
            );
            policy = Some(merged);
        }
    }
    let system_prompt = match intent.and_then(|resolved| resolved.prompt_fragment()) {
        Some(fragment) => format!("{}\n\n{fragment}", role.system_prompt),
        None => role.system_prompt.clone(),
    };
    NodeRuntime {
        model_id,
        max_turns,
        policy,
        system_prompt,
    }
}

/// 解析后的角色执行边界。
#[derive(Debug, Clone)]
pub struct ResolvedRole {
    pub name: String,
    pub system_prompt: String,
    pub tools: Option<Vec<String>>,
    pub concurrency: ConcurrencyClass,
    pub force_serial: bool,
}

/// 单次 DAG 运行所需的上下文快照。
#[derive(Clone)]
pub struct RunContext {
    pub session_id: String,
    pub model_id: String,
    pub workspace: Option<PathBuf>,
    pub tools_enabled: bool,
    pub tool_ceiling: Option<Vec<String>>,
    pub policy: Option<RunPolicy>,
    pub prompt_catalog: Arc<PromptCatalog>,
    pub agents: Arc<std::sync::RwLock<Arc<AgentCatalog>>>,
    pub providers: Arc<Mutex<ProviderRegistry>>,
    pub tools: Arc<Mutex<ToolRegistry>>,
    /// 任务执行路径解析意图能力所用数据库。
    pub db: Arc<Mutex<Database>>,
    /// 单节点回合上限。
    pub max_iterations: usize,
    /// 整图共享回合总预算。
    pub total_turns: usize,
}

/// 单个节点的执行结果：最终输出与本次实际消耗的模型回合数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NodeOutput {
    pub output: String,
    pub turns_used: usize,
}

/// 节点执行器抽象；生产实现驱动 [`ToolLoop`] 非流式入口，测试用替身。
#[async_trait]
pub(crate) trait NodeExecutor: Send + Sync {
    async fn execute(
        &self,
        node: &DagNode,
        input: &str,
        role: &ResolvedRole,
        allowed_tools: Option<Vec<String>>,
        max_turns: usize,
        intent: Option<&crate::intent_resolver::ResolvedIntent>,
    ) -> Result<NodeOutput, String>;
}

/// 按本次可用回合上限执行隔离节点，并统计实际消耗的模型回合。
fn model_turns_from_messages(messages: &[Message], max_turns: usize) -> usize {
    let cap = max_turns.max(1);
    let turns = messages
        .iter()
        .filter(|message| matches!(message, Message::Assistant(_)))
        .count();
    turns.clamp(1, cap)
}

/// 生产节点执行器：隔离的静默 `ToolLoop::run` 回合。
pub struct HarnessNodeExecutor {
    context: RunContext,
}

impl HarnessNodeExecutor {
    pub fn new(context: RunContext) -> Self {
        Self { context }
    }
}

#[async_trait]
impl NodeExecutor for HarnessNodeExecutor {
    async fn execute(
        &self,
        node: &DagNode,
        input: &str,
        role: &ResolvedRole,
        allowed_tools: Option<Vec<String>>,
        max_turns: usize,
        intent: Option<&crate::intent_resolver::ResolvedIntent>,
    ) -> Result<NodeOutput, String> {
        let runtime = node_runtime(&self.context, role, max_turns, intent);
        let max_turns = runtime.max_turns;
        let model_id = runtime.model_id.as_str();
        let policy = runtime.policy;
        let system_prompt = runtime.system_prompt;
        // 节点回合不能再次开启任务执行器：无论上限是否为空，都显式剔除任务工具。
        let mut allowed_tools = allowed_tools;
        if allowed_tools.is_none() {
            let tools = self.context.tools.lock().await;
            allowed_tools = Some(
                tools
                    .active(None)
                    .into_iter()
                    .map(|entry| entry.name().to_string())
                    .collect(),
            );
        }
        if let Some(allowed) = allowed_tools.as_mut() {
            allowed.retain(|name| {
                name != "todo_write" && name != "plan_dag" && name != "ask_user"
            });
        }
        let run = ToolLoop::new(self.context.providers.clone(), self.context.tools.clone())
            .with_workspace(self.context.workspace.clone())
            .with_session_id(Some(self.context.session_id.clone()))
            .with_policy(policy)
            .with_max_iterations(max_turns);
        let messages = vec![
            Message::system(system_prompt),
            Message::user(input.to_string()),
        ];
        let outcome = run
            .run(
                model_id,
                messages,
                self.context.tools_enabled,
                allowed_tools,
            )
            .await
            .map_err(|error| format!("节点 '{}' 执行失败：{error}", node.id))?;
        let turns_used = model_turns_from_messages(&outcome.messages, max_turns);
        Ok(NodeOutput {
            output: outcome.output,
            turns_used,
        })
    }
}

/// `TaskExecutor` 的生产实现：按依赖图调度。
pub struct HarnessDagRunner {
    store: Arc<dyn TaskStateStore>,
    context: RunContext,
    executor: Arc<dyn NodeExecutor>,
}

impl HarnessDagRunner {
    pub(crate) fn new(
        store: Arc<dyn TaskStateStore>,
        context: RunContext,
        executor: Arc<dyn NodeExecutor>,
    ) -> Self {
        Self {
            store,
            context,
            executor,
        }
    }
}

#[async_trait]
impl TaskExecutor for HarnessDagRunner {
    async fn run(&self, plan: TaskPlan) -> Result<TaskRunOutcome, String> {
        let TaskPlan::Dag(request) = plan else {
            return Err("DagExecutor 只接受依赖图任务".to_string());
        };
        let summary = run_dag(
            self.store.clone(),
            self.executor.clone(),
            self.context.clone(),
            request,
        )
        .await?;
        // 节点计数已在摘要文本里，这里只回传摘要。
        Ok(TaskRunOutcome {
            summary,
            completed: 0,
            failed: 0,
            skipped: 0,
        })
    }
}

/// 默认串行角色：回退到 `EDITOR` 并强制串行。
fn default_serial_role(prompts: &PromptCatalog) -> ResolvedRole {
    let profile = &profile::EDITOR;
    ResolvedRole {
        name: profile.name.to_string(),
        system_prompt: prompts.get(profile.prompt_id).to_string(),
        tools: Some(profile.tools.iter().map(|name| (*name).to_string()).collect()),
        concurrency: profile.concurrency,
        force_serial: true,
    }
}

/// 按请求解析角色：目录优先，其次角色配置，最后回退默认串行角色。
pub(crate) fn resolve_role(catalog: &AgentCatalog, prompts: &PromptCatalog, role: &str) -> ResolvedRole {
    if let Some(agent) = catalog.get(role) {
        let def = &agent.def;
        if def.mode == AgentMode::Primary {
            log::warn!(
                "dag role '{}' is a primary agent; falling back to default serial role",
                role
            );
            return default_serial_role(prompts);
        }
        let (concurrency, force_serial) = match AgentProfile::by_name(&def.id) {
            Some(profile) => (profile.concurrency, false),
            None => (ConcurrencyClass::WriteSerial, true),
        };
        return ResolvedRole {
            name: def.id.clone(),
            system_prompt: def.system.clone(),
            tools: def.tools.clone(),
            concurrency,
            force_serial,
        };
    }
    if let Some(profile) = AgentProfile::by_name(role) {
        return ResolvedRole {
            name: profile.name.to_string(),
            system_prompt: prompts.get(profile.prompt_id).to_string(),
            tools: Some(profile.tools.iter().map(|name| (*name).to_string()).collect()),
            concurrency: profile.concurrency,
            force_serial: false,
        };
    }
    log::warn!(
        "unknown agent role '{}'; falling back to default serial role",
        role
    );
    default_serial_role(prompts)
}

/// 角色工具边界与会话/意图上限取交集。
pub(crate) fn intersect_tools(role: &ResolvedRole, ceiling: Option<&[String]>) -> Option<Vec<String>> {
    match (&role.tools, ceiling) {
        (Some(role_tools), Some(ceiling)) => Some(
            role_tools
                .iter()
                .filter(|name| ceiling.iter().any(|allowed| allowed == *name))
                .cloned()
                .collect(),
        ),
        (Some(role_tools), None) => Some(role_tools.clone()),
        (None, Some(ceiling)) => Some(ceiling.to_vec()),
        (None, None) => None,
    }
}

/// 节点的直接上游：`needs` ∪ `edges.to == node.id`。
fn upstream_of(node: &DagNode, edges: &[DagEdge]) -> Vec<String> {
    let mut upstream: Vec<String> = Vec::new();
    for need in &node.needs {
        if !need.trim().is_empty() && !upstream.contains(need) {
            upstream.push(need.clone());
        }
    }
    for edge in edges {
        if edge.to == node.id && !edge.from.trim().is_empty() && !upstream.contains(&edge.from) {
            upstream.push(edge.from.clone());
        }
    }
    upstream
}

/// 拼接节点输入：图 rationale + 本节点 instruction + 直接上游结果摘要。
fn node_input(
    rationale: &str,
    node: &DagNode,
    upstream: &[String],
    results: &HashMap<String, String>,
) -> String {
    let mut input = String::new();
    if !rationale.trim().is_empty() {
        input.push_str("图目标：\n");
        input.push_str(rationale.trim());
        input.push_str("\n\n");
    }
    input.push_str("当前节点任务：\n");
    input.push_str(node.instruction.trim());

    let mut parts: Vec<String> = Vec::new();
    for up in upstream {
        if let Some(result) = results.get(up) {
            let clipped = truncate_chars(result.trim(), UPSTREAM_INPUT_MAX_CHARS);
            parts.push(format!("[{up}]\n{clipped}"));
        }
    }
    if !parts.is_empty() {
        input.push_str("\n\n直接上游结果：\n");
        input.push_str(&parts.join("\n\n"));
    }
    input.push_str(
        "\n\n执行纪律：\n- 彼此独立、无先后依赖的工具调用必须在同一次回复中合并发出（可并行）；只有后一步依赖前一步结果时才分轮调用。",
    );
    input
}

/// 当前暴露的全部启用工具是否都是只读。
///
/// 勾选集合只决定免确认，未勾选工具经用户确认后仍可执行，因此判断并发安全
/// 必须覆盖所有已启用工具，不能只看勾选列表。
async fn tools_are_read_only(
    tools: &Mutex<ToolRegistry>,
    tools_enabled: bool,
    _allowed_tools: Option<&[String]>,
) -> bool {
    if !tools_enabled {
        return true;
    }
    let registry = tools.lock().await;
    registry
        .active(None)
        .iter()
        .all(|entry| entry.tool.definition().annotations.read_only())
}

/// 把未开始的节点标记为跳过。
fn mark_pending_skipped(payload: &mut DagPayload) {
    for node in &mut payload.nodes {
        if node.status == NodeStatus::Pending {
            node.status = NodeStatus::Skipped;
        }
    }
}

/// 成功摘要：首行计数 + 每节点单行摘要，按字符截断。
fn completed_summary(payload: &DagPayload) -> String {
    let total = payload.nodes.len();
    let completed = payload
        .nodes
        .iter()
        .filter(|node| node.status == NodeStatus::Completed)
        .count();
    let mut summary = format!("dag completed: {completed} of {total} steps");
    for node in &payload.nodes {
        let raw = node.result.as_deref().unwrap_or("");
        let flat: String = raw
            .chars()
            .map(|ch| if ch == '\r' || ch == '\n' { ' ' } else { ch })
            .collect();
        let compact = truncate_chars(flat.trim(), NODE_SUMMARY_MAX_CHARS);
        summary.push_str(&format!("\n- {} ({}): {}", node.id, node.role, compact));
    }
    truncate_chars(&summary, TOTAL_SUMMARY_MAX_CHARS).to_string()
}

/// 失败摘要：失败节点 id、错误摘要与跳过数量。
fn failure_summary(payload: &DagPayload) -> String {
    let failed: Vec<&DagNodeState> = payload
        .nodes
        .iter()
        .filter(|node| node.status == NodeStatus::Failed)
        .collect();
    let skipped = payload
        .nodes
        .iter()
        .filter(|node| node.status == NodeStatus::Skipped)
        .count();
    let first_id = failed
        .first()
        .map(|node| node.id.as_str())
        .unwrap_or("unknown");
    let first_error = failed
        .first()
        .and_then(|node| node.error.as_deref())
        .unwrap_or("unknown error");
    let failed_ids: Vec<&str> = failed.iter().map(|node| node.id.as_str()).collect();
    let summary = format!(
        "dag failed at node '{}': {} ({} node(s) skipped; failed: {})",
        first_id,
        truncate_chars(first_error, NODE_SUMMARY_MAX_CHARS),
        skipped,
        failed_ids.join(", ")
    );
    truncate_chars(&summary, TOTAL_SUMMARY_MAX_CHARS).to_string()
}

/// 整图回合预算耗尽时的失败摘要：明确原因并统计未完成节点。
fn budget_exhausted_summary(payload: &DagPayload, total_turns: usize) -> String {
    let completed = payload
        .nodes
        .iter()
        .filter(|node| node.status == NodeStatus::Completed)
        .count();
    let skipped = payload
        .nodes
        .iter()
        .filter(|node| node.status == NodeStatus::Skipped)
        .count();
    format!(
        "dag turn budget exhausted: {completed}/{} node(s) completed, {skipped} node(s) skipped after {total_turns} turn(s)",
        payload.nodes.len()
    )
}

/// 持久化状态并同步取消快照。
async fn persist_state(
    store: &Arc<dyn TaskStateStore>,
    session_id: &str,
    payload: &DagPayload,
    snapshot: &Arc<std::sync::Mutex<DagPayload>>,
) -> Result<(), String> {
    {
        let mut state = snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *state = payload.clone();
    }
    let json = serde_json::to_string(payload)
        .map_err(|error| format!("序列化 DAG 状态失败：{error}"))?;
    store.save(session_id, TaskMode::Dag, &json).await
}

/// 父 future 被 drop 时中止所有节点任务，并尽力把未完成节点记为 `skipped`。
struct AbortOnDrop {
    handles: Arc<std::sync::Mutex<Vec<tokio::task::AbortHandle>>>,
    store: Arc<dyn TaskStateStore>,
    session_id: String,
    snapshot: Arc<std::sync::Mutex<DagPayload>>,
    active: bool,
}

impl AbortOnDrop {
    fn push(&self, handle: tokio::task::AbortHandle) {
        self.handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(handle);
    }

    fn defuse(&mut self) {
        self.active = false;
        self.handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let handles: Vec<tokio::task::AbortHandle> = {
            let mut guard = self
                .handles
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.drain(..).collect()
        };
        for handle in handles {
            handle.abort();
        }

        let payload = {
            let mut state = self
                .snapshot
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for node in &mut state.nodes {
                if matches!(node.status, NodeStatus::Running | NodeStatus::Pending) {
                    node.status = NodeStatus::Skipped;
                }
            }
            serde_json::to_string(&*state).ok()
        };
        let Some(payload) = payload else {
            return;
        };
        let store = self.store.clone();
        let session_id = self.session_id.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if let Err(error) = store.save(&session_id, TaskMode::Dag, &payload).await {
                    log::warn!("dag cancel persist failed: {error}");
                }
            });
        }
    }
}

/// 执行整张 DAG 并返回摘要。
async fn run_dag(
    store: Arc<dyn TaskStateStore>,
    executor: Arc<dyn NodeExecutor>,
    context: RunContext,
    request: DagRequest,
) -> Result<String, String> {
    let session_id = context.session_id.clone();
    let mut payload = DagPayload {
        kind: "dag".to_string(),
        rationale: request.rationale.clone(),
        nodes: request
            .nodes
            .iter()
            .map(|node| DagNodeState {
                id: node.id.clone(),
                role: node.role.clone(),
                instruction: node.instruction.clone(),
                needs: node.needs.clone(),
                intent_id: node.intent_id.clone(),
                resolved_intent: None,
                status: NodeStatus::Pending,
                result: None,
                error: None,
            })
            .collect(),
        edges: request.edges.clone(),
    };
    let upstream: Vec<Vec<String>> = request
        .nodes
        .iter()
        .map(|node| upstream_of(node, &request.edges))
        .collect();
    let mut results: HashMap<String, String> = HashMap::new();
    let snapshot = Arc::new(std::sync::Mutex::new(payload.clone()));
    let mut remaining_turns = context.total_turns;
    let mut guard = AbortOnDrop {
        handles: Arc::new(std::sync::Mutex::new(Vec::new())),
        store: store.clone(),
        session_id: session_id.clone(),
        snapshot: snapshot.clone(),
        active: true,
    };

    persist_state(&store, &session_id, &payload, &snapshot).await?;

    let outcome = loop {
        if payload
            .nodes
            .iter()
            .any(|node| node.status == NodeStatus::Failed)
        {
            mark_pending_skipped(&mut payload);
            let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
            break Err(failure_summary(&payload));
        }

        let ready: Vec<usize> = (0..payload.nodes.len())
            .filter(|&idx| {
                payload.nodes[idx].status == NodeStatus::Pending
                    && upstream[idx].iter().all(|up| {
                        payload
                            .nodes
                            .iter()
                            .find(|node| &node.id == up)
                            .map(|node| node.status == NodeStatus::Completed)
                            .unwrap_or(false)
                    })
            })
            .collect();

        if ready.is_empty() {
            if payload
                .nodes
                .iter()
                .any(|node| node.status == NodeStatus::Pending)
            {
                mark_pending_skipped(&mut payload);
                let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
                let skipped = payload
                    .nodes
                    .iter()
                    .filter(|node| node.status == NodeStatus::Skipped)
                    .count();
                break Err(format!("dag stalled: {skipped} node(s) skipped"));
            }
            break Ok(completed_summary(&payload));
        }

        if remaining_turns == 0 {
            mark_pending_skipped(&mut payload);
            let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
            break Err(budget_exhausted_summary(&payload, context.total_turns));
        }

        let agents = context
            .agents
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        // 先按节点意图解析能力包，供角色覆盖、轮数上限与执行器使用。
        let mut node_intents: HashMap<usize, crate::intent_resolver::ResolvedIntent> =
            HashMap::new();
        {
            let has_intent = ready.iter().any(|&idx| {
                request.nodes[idx]
                    .intent_id
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|id| !id.is_empty())
            });
            if has_intent {
                let db = context.db.lock().await;
                for &idx in &ready {
                    let Some(intent_id) = request.nodes[idx]
                        .intent_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                    else {
                        continue;
                    };
                    if let Some(resolved_intent) =
                        crate::intent_resolver::resolve_intent(&db, intent_id)
                    {
                        payload.nodes[idx].resolved_intent =
                            Some(resolved_intent.snapshot());
                        node_intents.insert(idx, resolved_intent);
                    }
                }
            }
        }

        let mut parallel: Vec<usize> = Vec::new();
        let mut serial: Vec<usize> = Vec::new();
        // 收敛待执行节点所需的角色与意图解析结果，避免过长的元组类型。
        type PendingResolved = (
            ResolvedRole,
            Option<Vec<String>>,
            Option<crate::intent_resolver::ResolvedIntent>,
        );
        let mut resolved: HashMap<usize, PendingResolved> = HashMap::new();
        for &idx in &ready {
            let node = &request.nodes[idx];
            let intent = node_intents.get(&idx);
            let role_name = intent
                .and_then(|resolved_intent| resolved_intent.default_subagent.as_deref())
                .map(str::trim)
                .filter(|role| !role.is_empty())
                .unwrap_or(node.role.as_str());
            let role = resolve_role(agents.as_ref(), context.prompt_catalog.as_ref(), role_name);
            let allowed = intersect_tools(&role, context.tool_ceiling.as_deref());
            let can_parallel = role.concurrency == ConcurrencyClass::ReadParallel
                && !role.force_serial
                && tools_are_read_only(&context.tools, context.tools_enabled, allowed.as_deref())
                    .await;
            if can_parallel {
                parallel.push(idx);
            } else {
                serial.push(idx);
            }
            resolved.insert(idx, (role, allowed, intent.cloned()));
        }

        if !parallel.is_empty() {
            if remaining_turns < parallel.len() {
                mark_pending_skipped(&mut payload);
                let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
                break Err(budget_exhausted_summary(&payload, context.total_turns));
            }
            let base = remaining_turns / parallel.len();
            let extra = remaining_turns % parallel.len();
            let mut allowances: HashMap<usize, usize> = HashMap::new();
            for (position, &idx) in parallel.iter().enumerate() {
                let quota = base + usize::from(position < extra);
                let node_cap = node_intents
                    .get(&idx)
                    .and_then(|intent| intent.max_turns)
                    .map(|cap| context.max_iterations.min(cap.max(1)))
                    .unwrap_or(context.max_iterations);
                allowances.insert(idx, quota.min(node_cap).max(1));
            }
            for &idx in &parallel {
                payload.nodes[idx].status = NodeStatus::Running;
            }
            persist_state(&store, &session_id, &payload, &snapshot).await?;

            let mut set = tokio::task::JoinSet::new();
            for &idx in &parallel {
                let node = request.nodes[idx].clone();
                let input = node_input(&payload.rationale, &node, &upstream[idx], &results);
                let Some((role, allowed, intent)) = resolved.remove(&idx) else {
                    payload.nodes[idx].status = NodeStatus::Failed;
                    payload.nodes[idx].error = Some("role resolution missing".to_string());
                    persist_state(&store, &session_id, &payload, &snapshot).await?;
                    continue;
                };
                let executor = executor.clone();
                let max_turns = allowances.get(&idx).copied().unwrap_or(1);
                let abort = set.spawn(async move {
                    let result = executor
                        .execute(&node, &input, &role, allowed, max_turns, intent.as_ref())
                        .await;
                    (idx, max_turns, result)
                });
                guard.push(abort);
            }

            let mut join_failed = false;
            let mut turns_used = 0usize;
            while let Some(joined) = set.join_next().await {
                match joined {
                    Ok((idx, max_turns, Ok(output))) => {
                        turns_used += output.turns_used.clamp(1, max_turns);
                        let truncated =
                            truncate_chars(&output.output, NODE_RESULT_MAX_CHARS).to_string();
                        results.insert(payload.nodes[idx].id.clone(), truncated.clone());
                        payload.nodes[idx].status = NodeStatus::Completed;
                        payload.nodes[idx].result = Some(truncated);
                        payload.nodes[idx].error = None;
                        persist_state(&store, &session_id, &payload, &snapshot).await?;
                    }
                    Ok((idx, _max_turns, Err(error))) => {
                        let truncated = truncate_chars(&error, NODE_ERROR_MAX_CHARS).to_string();
                        payload.nodes[idx].status = NodeStatus::Failed;
                        payload.nodes[idx].error = Some(truncated);
                        persist_state(&store, &session_id, &payload, &snapshot).await?;
                    }
                    Err(join_error) => {
                        log::warn!("dag node task join failed: {join_error}");
                        join_failed = true;
                    }
                }
            }
            remaining_turns = remaining_turns.saturating_sub(turns_used);
            if join_failed {
                let mut changed = false;
                for node in &mut payload.nodes {
                    if node.status == NodeStatus::Running {
                        node.status = NodeStatus::Failed;
                        node.error = Some("node task terminated unexpectedly".to_string());
                        changed = true;
                    }
                }
                if changed {
                    let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
                }
            }
            continue;
        }

        let Some(&idx) = serial.first() else {
            break Err("dag stalled: no schedulable node".to_string());
        };
        let node_cap = node_intents
            .get(&idx)
            .and_then(|intent| intent.max_turns)
            .map(|cap| context.max_iterations.min(cap.max(1)))
            .unwrap_or(context.max_iterations);
        let max_turns = remaining_turns.min(node_cap).max(1);
        payload.nodes[idx].status = NodeStatus::Running;
        persist_state(&store, &session_id, &payload, &snapshot).await?;

        let node = request.nodes[idx].clone();
        let input = node_input(&payload.rationale, &node, &upstream[idx], &results);
        let Some((role, allowed, intent)) = resolved.remove(&idx) else {
            payload.nodes[idx].status = NodeStatus::Failed;
            payload.nodes[idx].error = Some("role resolution missing".to_string());
            persist_state(&store, &session_id, &payload, &snapshot).await?;
            continue;
        };
        let executor = executor.clone();
        let mut set = tokio::task::JoinSet::new();
        let abort = set.spawn(async move {
            let result = executor
                .execute(&node, &input, &role, allowed, max_turns, intent.as_ref())
                .await;
            (idx, max_turns, result)
        });
        guard.push(abort);
        match set.join_next().await {
            Some(Ok((idx, node_cap, Ok(output)))) => {
                remaining_turns =
                    remaining_turns.saturating_sub(output.turns_used.clamp(1, node_cap));
                let truncated =
                    truncate_chars(&output.output, NODE_RESULT_MAX_CHARS).to_string();
                results.insert(payload.nodes[idx].id.clone(), truncated.clone());
                payload.nodes[idx].status = NodeStatus::Completed;
                payload.nodes[idx].result = Some(truncated);
                payload.nodes[idx].error = None;
                persist_state(&store, &session_id, &payload, &snapshot).await?;
            }
            Some(Ok((idx, _node_cap, Err(error)))) => {
                let truncated = truncate_chars(&error, NODE_ERROR_MAX_CHARS).to_string();
                payload.nodes[idx].status = NodeStatus::Failed;
                payload.nodes[idx].error = Some(truncated);
                persist_state(&store, &session_id, &payload, &snapshot).await?;
            }
            Some(Err(join_error)) => {
                log::warn!("dag node task join failed: {join_error}");
                payload.nodes[idx].status = NodeStatus::Failed;
                payload.nodes[idx].error = Some("node task terminated unexpectedly".to_string());
                let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
            }
            None => {
                payload.nodes[idx].status = NodeStatus::Failed;
                payload.nodes[idx].error = Some("node task produced no result".to_string());
                let _ = persist_state(&store, &session_id, &payload, &snapshot).await;
            }
        }
    };

    guard.defuse();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex as StdMutex;
    use std::time::Duration;

    use agent_core::db::repository::Database;
    use agent_core::events::RecordingSink;
    use agent_core::prompts::{builtin_catalog, ids};
    use tokio::sync::{Barrier, Notify};

    use crate::task_runtime::DbTaskStateStore;

    type FakeFuture = Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;
    type FakeHandler = dyn Fn(CallArgs) -> FakeFuture + Send + Sync;

    /// 传给测试替身执行器的调用参数。
    #[derive(Clone)]
    struct CallArgs {
        node: DagNode,
        role: ResolvedRole,
    }

    /// 测试替身收到的调用记录。
    #[derive(Clone)]
    struct CallRecord {
        id: String,
        role_name: String,
        force_serial: bool,
        system_prompt: String,
        allowed_tools: Option<Vec<String>>,
        input: String,
        max_turns: usize,
        intent_id: Option<String>,
    }

    /// 可编程的测试节点执行器，同时统计并发度。
    struct FakeExecutor {
        calls: StdMutex<Vec<CallRecord>>,
        handler: Arc<FakeHandler>,
        active: AtomicUsize,
        max_active: AtomicUsize,
        turns_per_node: usize,
    }

    impl FakeExecutor {
        fn new<F>(handler: F) -> Arc<Self>
        where
            F: Fn(CallArgs) -> FakeFuture + Send + Sync + 'static,
        {
            Self::new_with_turns(handler, 1)
        }

        fn new_with_turns<F>(handler: F, turns_per_node: usize) -> Arc<Self>
        where
            F: Fn(CallArgs) -> FakeFuture + Send + Sync + 'static,
        {
            Arc::new(Self {
                calls: StdMutex::new(Vec::new()),
                handler: Arc::new(handler),
                active: AtomicUsize::new(0),
                max_active: AtomicUsize::new(0),
                turns_per_node,
            })
        }

        fn calls(&self) -> Vec<CallRecord> {
            self.calls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        }
    }

    #[async_trait]
    impl NodeExecutor for FakeExecutor {
        async fn execute(
            &self,
            node: &DagNode,
            input: &str,
            role: &ResolvedRole,
            allowed_tools: Option<Vec<String>>,
            max_turns: usize,
            intent: Option<&crate::intent_resolver::ResolvedIntent>,
        ) -> Result<NodeOutput, String> {
            self.calls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(CallRecord {
                    id: node.id.clone(),
                    role_name: role.name.clone(),
                    force_serial: role.force_serial,
                    system_prompt: role.system_prompt.clone(),
                    allowed_tools: allowed_tools.clone(),
                    input: input.to_string(),
                    max_turns,
                    intent_id: intent.map(|resolved| resolved.intent_id.clone()),
                });
            let current = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_active.fetch_max(current, Ordering::SeqCst);
            let future = (self.handler)(CallArgs {
                node: node.clone(),
                role: role.clone(),
            });
            let result = future.await;
            self.active.fetch_sub(1, Ordering::SeqCst);
            result.map(|output| NodeOutput {
                output,
                turns_used: self.turns_per_node,
            })
        }
    }

    /// 记录每次 `save` 的测试存储。
    #[derive(Default)]
    struct RecordingStore {
        saves: StdMutex<Vec<(String, TaskMode, String)>>,
    }

    impl RecordingStore {
        fn saves(&self) -> Vec<(String, TaskMode, String)> {
            self.saves
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        }

        fn last_json(&self) -> serde_json::Value {
            let saves = self.saves();
            let last = saves.last().expect("至少保存过一次状态");
            serde_json::from_str(&last.2).expect("载荷必须是合法 JSON")
        }

        fn try_last_json(&self) -> Option<serde_json::Value> {
            let saves = self.saves();
            let last = saves.last()?;
            serde_json::from_str(&last.2).ok()
        }
    }

    #[async_trait]
    impl TaskStateStore for RecordingStore {
        async fn save(
            &self,
            session_id: &str,
            mode: TaskMode,
            payload: &str,
        ) -> Result<(), String> {
            self.saves
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((session_id.to_string(), mode, payload.to_string()));
            Ok(())
        }
    }

    fn test_context(session_id: &str) -> RunContext {
        // 并发调度测试只启用只读工具，避免写工具使节点退化为串行。
        let mut tools = ToolRegistry::new();
        let non_read_only: Vec<String> = tools
            .catalog()
            .into_iter()
            .filter(|tool| !tool.read_only)
            .map(|tool| tool.name)
            .collect();
        for name in non_read_only {
            let _ = tools.toggle(&name, false);
        }
        RunContext {
            session_id: session_id.to_string(),
            model_id: "test-model".to_string(),
            workspace: None,
            tools_enabled: true,
            tool_ceiling: None,
            policy: None,
            prompt_catalog: builtin_catalog(),
            agents: Arc::new(std::sync::RwLock::new(Arc::new(
                AgentCatalog::from_defs(AgentCatalog::builtin_seeds()),
            ))),
            providers: Arc::new(Mutex::new(ProviderRegistry::new(&[]))),
            tools: Arc::new(Mutex::new(tools)),
            db: Arc::new(Mutex::new(
                Database::new_test().expect("test database"),
            )),
            max_iterations: 3,
            total_turns: 200,
        }
    }

    fn dag_node(id: &str, role: &str, needs: &[&str]) -> DagNode {
        DagNode {
            id: id.to_string(),
            role: role.to_string(),
            instruction: format!("task-{id}"),
            needs: needs.iter().map(|item| (*item).to_string()).collect(),
            intent_id: None,
        }
    }

    fn dag_edge(from: &str, to: &str) -> DagEdge {
        DagEdge {
            from: from.to_string(),
            to: to.to_string(),
        }
    }

    fn request(rationale: &str, nodes: Vec<DagNode>, edges: Vec<DagEdge>) -> DagRequest {
        DagRequest {
            rationale: rationale.to_string(),
            nodes,
            edges,
        }
    }

    #[tokio::test]
    async fn dependency_order_and_direct_upstream_only() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move {
                Ok(match args.node.id.as_str() {
                    "a" => "A_MARKER_alpha".to_string(),
                    "b" => "B_MARKER_beta".to_string(),
                    _ => "C_MARKER_gamma".to_string(),
                })
            })
        });
        let req = request(
            "rationale-text",
            vec![
                dag_node("a", "editor", &[]),
                dag_node("b", "editor", &["a"]),
                dag_node("c", "editor", &["b"]),
            ],
            vec![dag_edge("a", "b"), dag_edge("b", "c")],
        );
        let out = run_dag(store.clone(), executor.clone(), test_context("s1"), req)
            .await
            .expect("图应执行成功");
        assert!(out.starts_with("dag completed: 3 of 3 steps"), "out={out}");

        let calls = executor.calls();
        let ids: Vec<&str> = calls.iter().map(|call| call.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b", "c"]);

        let b_input = &calls[1].input;
        assert!(b_input.contains("rationale-text"), "应注入图 rationale");
        assert!(b_input.contains("task-b"), "应注入本节点 instruction");
        assert!(b_input.contains("A_MARKER_alpha"), "应注入直接上游结果");

        let c_input = &calls[2].input;
        assert!(c_input.contains("B_MARKER_beta"), "应注入直接上游 b 的结果");
        assert!(
            !c_input.contains("A_MARKER_alpha"),
            "不应注入祖父节点 a 的结果"
        );
    }

    #[tokio::test]
    async fn read_parallel_batch_and_serial_write() {
        let store = Arc::new(RecordingStore::default());
        let barrier = Arc::new(Barrier::new(3));
        let barrier_for_handler = barrier.clone();
        let executor = FakeExecutor::new(move |args| {
            let barrier = barrier_for_handler.clone();
            Box::pin(async move {
                if matches!(args.node.id.as_str(), "r1" | "r2" | "r3") {
                    barrier.wait().await;
                }
                Ok(format!("done-{}-{}", args.node.id, args.role.name))
            })
        });
        let req = request(
            "parallel-rationale",
            vec![
                dag_node("r1", "explorer", &[]),
                dag_node("r2", "reviewer", &[]),
                dag_node("r3", "researcher", &[]),
                dag_node("w", "editor", &[]),
            ],
            vec![],
        );
        let out = tokio::time::timeout(
            Duration::from_secs(5),
            run_dag(store, executor.clone(), test_context("s-parallel"), req),
        )
        .await
        .expect("只读节点应并发到达 barrier，不应超时")
        .expect("图应执行成功");
        assert!(out.starts_with("dag completed: 4 of 4 steps"), "out={out}");
        assert_eq!(
            executor.max_active.load(Ordering::SeqCst),
            3,
            "三个只读节点应同时执行且不与写节点重叠"
        );

        let calls = executor.calls();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[3].id, "w", "写节点应在只读批完成后串行执行");
        let mut read_ids: Vec<&str> = calls[..3].iter().map(|call| call.id.as_str()).collect();
        read_ids.sort();
        assert_eq!(read_ids, vec!["r1", "r2", "r3"]);

        let r1 = calls
            .iter()
            .find(|call| call.id == "r1")
            .expect("应调用 r1");
        assert_eq!(
            r1.allowed_tools,
            Some(vec![
                "read".to_string(),
                "search".to_string(),
                "list".to_string()
            ]),
            "节点工具应受角色工具集约束"
        );
    }

    #[tokio::test]
    async fn unknown_role_and_primary_role_fall_back_serial() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("ok-{}", args.node.id)) })
        });
        let req = request(
            "fallback-rationale",
            vec![
                dag_node("x", "explorer", &[]),
                dag_node("y", "mystery-role", &[]),
                dag_node("z", "planner", &[]),
            ],
            vec![],
        );
        let out = tokio::time::timeout(
            Duration::from_secs(5),
            run_dag(store, executor.clone(), test_context("s-fallback"), req),
        )
        .await
        .expect("不应超时")
        .expect("图应执行成功");
        assert!(out.starts_with("dag completed: 3 of 3 steps"), "out={out}");
        assert_eq!(
            executor.max_active.load(Ordering::SeqCst),
            1,
            "回退角色必须串行独占"
        );

        let calls = executor.calls();
        let ids: Vec<&str> = calls.iter().map(|call| call.id.as_str()).collect();
        assert_eq!(ids, vec!["x", "y", "z"]);
        let editor_prompt = builtin_catalog().get(ids::ROLE_EDITOR).to_string();
        for call in &calls[1..] {
            assert_eq!(call.role_name, "editor");
            assert!(call.force_serial, "回退角色必须 force_serial");
            assert_eq!(call.system_prompt, editor_prompt);
        }
        assert_eq!(calls[0].role_name, "explorer");
        assert!(!calls[0].force_serial);
    }

    #[tokio::test]
    async fn failure_blocks_downstream() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move {
                if args.node.id == "a" {
                    Err("boom-failure".to_string())
                } else {
                    Ok("should-not-run".to_string())
                }
            })
        });
        let req = request(
            "failure-rationale",
            vec![
                dag_node("a", "editor", &[]),
                dag_node("b", "editor", &["a"]),
            ],
            vec![],
        );
        let err = run_dag(store.clone(), executor.clone(), test_context("s-fail"), req)
            .await
            .expect_err("上游失败应返回错误");
        assert!(err.contains('a'), "错误应含失败节点 id: {err}");
        assert!(err.contains("boom-failure"), "错误应含失败摘要: {err}");
        assert!(err.contains("skipped"), "错误应含 skipped 数量: {err}");
        assert!(err.contains('1'), "skipped 数量应为 1: {err}");

        let calls = executor.calls();
        assert_eq!(calls.len(), 1, "下游节点不得开始执行");
        assert_eq!(calls[0].id, "a");

        let json = store.last_json();
        assert_eq!(json["kind"], "dag");
        assert_eq!(json["nodes"][0]["status"], "failed");
        assert!(json["nodes"][0]["error"]
            .as_str()
            .unwrap_or_default()
            .contains("boom-failure"));
        assert_eq!(json["nodes"][1]["status"], "skipped");
    }

    #[tokio::test]
    async fn replan_overwrites_payload() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("ok-{}", args.node.id)) })
        });
        let context = test_context("s-replan");
        let first = request(
            "first-rationale",
            vec![dag_node("first", "editor", &[])],
            vec![],
        );
        let second = request(
            "second-rationale",
            vec![
                dag_node("second", "editor", &[]),
                dag_node("second-b", "editor", &["second"]),
            ],
            vec![dag_edge("second", "second-b")],
        );

        let out1 = run_dag(store.clone(), executor.clone(), context.clone(), first)
            .await
            .expect("首次执行成功");
        assert!(out1.starts_with("dag completed: 1 of 1 steps"), "out={out1}");
        let out2 = run_dag(store.clone(), executor.clone(), context, second)
            .await
            .expect("重规划执行成功");
        assert!(out2.starts_with("dag completed: 2 of 2 steps"), "out={out2}");

        let json = store.last_json();
        assert_eq!(json["rationale"], "second-rationale");
        let ids: Vec<&str> = json["nodes"]
            .as_array()
            .expect("nodes 数组")
            .iter()
            .map(|node| node["id"].as_str().expect("node id"))
            .collect();
        assert_eq!(ids, vec!["second", "second-b"]);

        let called: Vec<String> = executor
            .calls()
            .into_iter()
            .map(|call| call.id)
            .collect();
        assert_eq!(called, vec!["first", "second", "second-b"]);
    }

    #[tokio::test]
    async fn node_result_truncated_by_chars() {
        let store = Arc::new(RecordingStore::default());
        let long = "汉".repeat(5000);
        let long_for_handler = long.clone();
        let executor = FakeExecutor::new(move |_args| {
            let long = long_for_handler.clone();
            Box::pin(async move { Ok(long) })
        });
        let req = request(
            "truncate-rationale",
            vec![dag_node("a", "editor", &[])],
            vec![],
        );
        let out = run_dag(store.clone(), executor, test_context("s-truncate"), req)
            .await
            .expect("执行成功");
        assert!(out.starts_with("dag completed: 1 of 1 steps"), "out={out}");
        assert!(
            out.chars().count() <= TOTAL_SUMMARY_MAX_CHARS,
            "汇总文本不应超过总长上限"
        );

        let json = store.last_json();
        let result = json["nodes"][0]["result"].as_str().expect("应持久化结果");
        assert_eq!(result.chars().count(), NODE_RESULT_MAX_CHARS);
        assert!(result.chars().all(|ch| ch == '汉'), "应按字符截断且不损坏 UTF-8");
    }

    #[tokio::test]
    async fn cancel_on_parent_drop() {
        struct DropFlag(Arc<AtomicUsize>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }

        let store = Arc::new(RecordingStore::default());
        let started = Arc::new(Notify::new());
        let dropped = Arc::new(AtomicUsize::new(0));
        let started_for_handler = started.clone();
        let dropped_for_handler = dropped.clone();
        let executor = FakeExecutor::new(move |_args| {
            let started = started_for_handler.clone();
            let dropped = dropped_for_handler.clone();
            Box::pin(async move {
                let _flag = DropFlag(dropped);
                started.notify_one();
                std::future::pending::<()>().await;
                Ok(String::new())
            })
        });
        let runner = Arc::new(HarnessDagRunner::new(
            store.clone(),
            test_context("s-cancel"),
            executor,
        ));
        let req = request(
            "cancel-rationale",
            vec![dag_node("a", "explorer", &[])],
            vec![],
        );
        let handle = tokio::spawn(async move { runner.run(TaskPlan::Dag(req)).await });
        tokio::time::timeout(Duration::from_secs(2), started.notified())
            .await
            .expect("节点应启动执行");
        handle.abort();
        assert!(handle.await.is_err(), "父任务应被取消");

        let mut saw_skipped = false;
        for _ in 0..100 {
            if let Some(json) = store.try_last_json() {
                if json["nodes"][0]["status"] == "skipped" {
                    saw_skipped = true;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(saw_skipped, "取消后应尽力落库 skipped 状态");
        assert!(
            dropped.load(Ordering::SeqCst) >= 1,
            "父 future drop 应中止运行中的节点任务"
        );
    }

    #[tokio::test]
    async fn no_streaming_or_child_session() {
        let db = Arc::new(Mutex::new(Database::new_test().expect("内存数据库")));
        let sink = Arc::new(RecordingSink::default());
        let store = Arc::new(DbTaskStateStore::new(db.clone(), sink.clone()));
        let context = test_context("parent-session");
        let executor: Arc<dyn NodeExecutor> =
            Arc::new(HarnessNodeExecutor::new(context.clone()));
        let runner = HarnessDagRunner::new(store, context, executor);
        let req = request(
            "silent-rationale",
            vec![dag_node("a", "editor", &[])],
            vec![],
        );

        let result = runner.run(TaskPlan::Dag(req)).await;
        assert!(result.is_err(), "空 provider 注册表下节点执行应失败");

        let events = sink.events();
        assert!(!events.is_empty(), "至少应推送任务状态事件");
        assert!(
            events
                .iter()
                .any(|(topic, _, _, _)| topic == "task_state_updated"),
            "应推送 task_state_updated"
        );
        for (topic, session_id, _, _) in &events {
            assert!(
                topic == "task_state_updated" || topic == "task_mode_chosen",
                "不应推送流式或执行日志事件: {topic}"
            );
            assert_eq!(
                session_id.as_deref(),
                Some("parent-session"),
                "事件只应归属父会话"
            );
        }

        let sessions = db.lock().await.list_sessions().expect("列出会话");
        assert!(sessions.is_empty(), "节点执行不应创建任何会话");
    }

    #[test]
    fn failure_summary_truncated_by_chars() {
        let nodes: Vec<DagNodeState> = (0..500)
            .map(|index| DagNodeState {
                id: format!("节点-{index:04}"),
                role: "editor".to_string(),
                instruction: "指令".to_string(),
                needs: Vec::new(),
                intent_id: None,
                resolved_intent: None,
                status: NodeStatus::Failed,
                result: None,
                error: Some("错误".repeat(20)),
            })
            .collect();
        let payload = DagPayload {
            kind: "dag".to_string(),
            rationale: "理由".to_string(),
            nodes,
            edges: Vec::new(),
        };
        let summary = failure_summary(&payload);
        assert!(
            summary.chars().count() <= TOTAL_SUMMARY_MAX_CHARS,
            "失败摘要不应超过总长上限"
        );
        assert!(summary.starts_with("dag failed at node '节点-0000'"), "summary={summary}");
    }

    #[tokio::test]
    async fn parallel_panics_mark_all_running_failed() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args: CallArgs| -> FakeFuture {
            Box::pin(async move {
                if !args.node.id.is_empty() {
                    panic!("node panic: {}", args.node.id);
                }
                Ok::<String, String>(String::new())
            })
        });
        let req = request(
            "panic-rationale",
            vec![
                dag_node("a", "explorer", &[]),
                dag_node("b", "explorer", &[]),
            ],
            vec![],
        );
        let err = run_dag(store.clone(), executor, test_context("s-panic"), req)
            .await
            .expect_err("节点 panic 后应返回错误");
        assert!(err.contains("dag failed at node"), "err={err}");
        let json = store.last_json();
        for index in 0..2 {
            assert_eq!(json["nodes"][index]["status"], "failed", "json={json}");
            assert_eq!(
                json["nodes"][index]["error"], "node task terminated unexpectedly",
                "json={json}"
            );
        }
    }

    #[tokio::test]
    async fn shared_turn_budget_stops_serial_chain_when_exhausted() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new_with_turns(
            |args| Box::pin(async move { Ok(format!("done-{}", args.node.id)) }),
            2,
        );
        let mut context = test_context("s-budget");
        context.total_turns = 3;
        context.max_iterations = 10;
        let req = request(
            "budget",
            vec![
                dag_node("a", "explorer", &[]),
                dag_node("b", "explorer", &["a"]),
                dag_node("c", "explorer", &["b"]),
            ],
            vec![],
        );
        let err = run_dag(store.clone(), executor.clone(), context, req)
            .await
            .expect_err("预算耗尽应失败");
        assert!(err.contains("budget exhausted"), "err={err}");
        let calls = executor.calls();
        let ids: Vec<&str> = calls.iter().map(|call| call.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b"], "c 不应再调用模型");
        assert_eq!(calls[0].max_turns, 3);
        assert_eq!(calls[1].max_turns, 1);
        assert_eq!(store.last_json()["nodes"][2]["status"], "skipped");
    }

    #[tokio::test]
    async fn parallel_wave_splits_remaining_turns_fairly() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("done-{}", args.node.id)) })
        });
        let mut context = test_context("s-split");
        context.total_turns = 10;
        context.max_iterations = 8;
        let req = request(
            "split",
            vec![
                dag_node("a", "explorer", &[]),
                dag_node("b", "explorer", &[]),
                dag_node("c", "explorer", &[]),
            ],
            vec![],
        );
        run_dag(store, executor.clone(), context, req)
            .await
            .expect("图应完成");
        let calls = executor.calls();
        let allowance = |id: &str| {
            calls
                .iter()
                .find(|call| call.id == id)
                .expect("应记录调用")
                .max_turns
        };
        assert_eq!(allowance("a"), 4);
        assert_eq!(allowance("b"), 3);
        assert_eq!(allowance("c"), 3);
    }

    #[tokio::test]
    async fn node_allowance_uses_per_node_iteration_cap() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("done-{}", args.node.id)) })
        });
        let mut context = test_context("s-cap");
        context.total_turns = 10;
        context.max_iterations = 2;
        let req = request(
            "cap",
            vec![
                dag_node("a", "explorer", &[]),
                dag_node("b", "explorer", &[]),
            ],
            vec![],
        );
        run_dag(store, executor.clone(), context, req)
            .await
            .expect("图应完成");
        for call in executor.calls() {
            assert_eq!(call.max_turns, 2, "节点 {} 应受单节点上限约束", call.id);
        }
    }

    fn seed_intent(
        db: &Database,
        id: &str,
        default_subagent: Option<&str>,
        max_turns: Option<usize>,
    ) {
        use agent_core::db::models::{IntentDomainRecord, IntentRecord, ToolPermission};
        let now = "2026-12-19T00:00:00Z".to_string();
        let domain = IntentDomainRecord {
            id: format!("{id}-domain"),
            name: id.to_string(),
            description: String::new(),
            is_active: false,
            source: "user".to_string(),
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        db.insert_intent_domain(&domain).expect("domain");
        let intent = IntentRecord {
            id: id.to_string(),
            domain_id: domain.id,
            name: id.to_string(),
            description: String::new(),
            examples: Vec::new(),
            enabled: true,
            version: 1,
            prompt_appendix: Some("意图补充".to_string()),
            model_override: Some("intent-model".to_string()),
            max_turns,
            tool_permissions: std::collections::BTreeMap::from([(
                "shell".to_string(),
                ToolPermission::Allow,
            )]),
            default_subagent: default_subagent.map(str::to_string),
            sort_order: 0,
            created_at: now.clone(),
            updated_at: now,
        };
        db.insert_intent(&intent).expect("intent");
    }

    #[tokio::test]
    async fn dag_node_applies_intent_role_and_turns() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("done-{}", args.node.id)) })
        });
        let context = test_context("s-intent");
        {
            let db = context.db.lock().await;
            seed_intent(&db, "intent-a", Some("researcher"), Some(1));
        }
        let mut node = dag_node("a", "explorer", &[]);
        node.intent_id = Some("intent-a".to_string());
        run_dag(
            store.clone(),
            executor.clone(),
            context,
            request("g", vec![node], vec![]),
        )
        .await
        .expect("图应完成");

        let calls = executor.calls();
        assert_eq!(calls[0].role_name, "researcher");
        assert_eq!(calls[0].max_turns, 1);
        assert_eq!(calls[0].intent_id.as_deref(), Some("intent-a"));
        let payload = store.last_json();
        assert_eq!(
            payload["nodes"][0]["resolved_intent"]["model_override"],
            "intent-model"
        );
    }

    #[tokio::test]
    async fn dag_node_missing_intent_keeps_defaults() {
        let store = Arc::new(RecordingStore::default());
        let executor = FakeExecutor::new(|args| {
            Box::pin(async move { Ok(format!("done-{}", args.node.id)) })
        });
        let context = test_context("s-intent-missing");
        let mut node = dag_node("a", "explorer", &[]);
        node.intent_id = Some("ghost".to_string());
        run_dag(
            store,
            executor.clone(),
            context,
            request("g", vec![node], vec![]),
        )
        .await
        .expect("意图缺失不应阻断");

        let calls = executor.calls();
        assert_eq!(calls[0].role_name, "explorer");
        assert_eq!(calls[0].max_turns, 3);
        assert_eq!(calls[0].intent_id, None);
    }

    #[test]
    fn node_runtime_applies_intent_capabilities() {
        use crate::intent_resolver::ResolvedIntent;
        use agent_core::db::models::ToolPermission;
        use agent_engine::agents_catalog::agent_def::{Effect, PermissionRule};

        let mut context = test_context("s-runtime");
        context.policy = Some(RunPolicy {
            tools: None,
            rules: vec![PermissionRule {
                action: "fetch".to_string(),
                resource: "*".to_string(),
                effect: Effect::Deny,
            }],
            subagent_rules: Vec::new(),
        });
        let role = ResolvedRole {
            name: "explorer".to_string(),
            system_prompt: "sys".to_string(),
            tools: None,
            concurrency: ConcurrencyClass::ReadParallel,
            force_serial: false,
        };
        let intent = ResolvedIntent {
            intent_id: "i".to_string(),
            name: "i".to_string(),
            tool_permissions: std::collections::BTreeMap::from([
                ("shell".to_string(), ToolPermission::Allow),
                ("fetch".to_string(), ToolPermission::Allow),
            ]),
            skills: vec!["skill-a".to_string()],
            mcp_servers: Vec::new(),
            prompt_appendix: Some("附录".to_string()),
            default_subagent: None,
            model_override: Some("intent-model".to_string()),
            max_turns: Some(1),
            warnings: Vec::new(),
        };

        let runtime = node_runtime(&context, &role, 3, Some(&intent));
        assert_eq!(runtime.model_id, "intent-model");
        assert_eq!(runtime.max_turns, 1);
        assert!(runtime.system_prompt.contains("附录"));
        assert!(runtime.system_prompt.contains("skill-a"));
        let policy = runtime.policy.expect("policy");
        assert_eq!(
            agent_engine::tools::policy::effect_for(&policy.rules, "shell", "*"),
            Some(Effect::Allow)
        );
        assert_eq!(
            agent_engine::tools::policy::effect_for(&policy.rules, "fetch", "*"),
            Some(Effect::Deny)
        );
    }

    #[test]
    fn node_turn_count_uses_assistant_messages_with_bounds() {
        let messages = vec![
            Message::assistant("one"),
            Message::assistant("two"),
            Message::assistant("three"),
        ];
        assert_eq!(model_turns_from_messages(&messages, 10), 3);
        assert_eq!(model_turns_from_messages(&messages, 2), 2);
        assert_eq!(model_turns_from_messages(&[], 5), 1);
    }

    #[test]
    fn node_input_and_common_prompt_require_batched_tool_calls() {
        let node = dag_node("a", "editor", &[]);
        let input = node_input("目标", &node, &[], &HashMap::new());
        assert!(input.contains("同一次回复"), "input={input}");
        let prompts = builtin_catalog();
        let common = prompts.get(agent_core::prompts::ids::TASK_PROTOCOL_COMMON);
        assert!(common.contains("同一次回复"), "common={common}");
    }
}
