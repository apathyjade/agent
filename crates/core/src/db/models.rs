//! 数据库层的领域模型。
//!
//! 这些结构体同时用于数据库读写与 IPC 序列化，因此字段名即对外契约：
//! 重命名会破坏前端与已持久化的数据，只能新增或弃用。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 虚拟人格：一个有名字、独立系统提示词、记忆与工具配置的身份。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaRecord {
    pub id: String,
    /// 唯一名称，供按名查找使用。
    pub name: String,
    /// 展示用副标题（如职位），可为空。
    pub title: String,
    /// 头像 emoji。
    pub emoji: String,
    /// 简介。
    pub description: String,
    /// 该人格的系统提示词正文。
    pub system_prompt: String,
    /// 采样温度，默认 0.3。
    pub temperature: f64,
    /// 回复风格标记（如 "concise"）；语义由上层定义。
    pub response_style: String,
    /// 绑定的模型提供方；空串表示沿用会话或全局设置。
    pub model_provider: String,
    /// 绑定的模型名；空串表示沿用会话或全局设置。
    pub model_name: String,
    /// 是否为全局默认人格；同一时刻至多一个为真（由写入方维护）。
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// 项目：磁盘上一个有名字的目录。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// 目录路径；不保证在磁盘上仍然存在。
    pub path: String,
    pub created_at: String,
    pub updated_at: String,
}

/// 会话：一串消息及其标题、模型与可选系统提示词。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub model_id: String,
    /// 会话使用的 provider id；空串表示未知（运行时按缓存推断）。
    #[serde(default)]
    pub provider: String,
    pub system_prompt: Option<String>,
    /// 绑定到本会话的人格；`None` 表示不绑定。
    pub persona_id: Option<String>,
    /// 会话级配置的 JSON 字符串（如 enabled_tools）；`None` 表示使用默认配置。
    pub config: Option<String>,
    /// 标题来源，合法值为 "manual"（用户手改）与 "auto_generated"（模型生成）。
    /// 仅用于展示与统计，不影响标题本身。
    pub title_source: String,
    /// 是否已归档；归档会话仍可被列表接口读到。
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    /// 会话模式，合法值："chat"（普通对话）与 "autonomous"（自主执行）。
    #[serde(default)]
    pub mode: String,
    /// 会话归属的项目；`None` 表示未归属任何项目。
    #[serde(default)]
    pub project_id: Option<String>,
    /// 会话绑定的意图领域；`None` 表示没有绑定（普通聊天）。
    #[serde(default)]
    pub intent_domain_id: Option<String>,
    /// 会话领域模式，只有两个合法值：
    /// - "pinned"：会话被钉在 `intent_domain_id` 指向的领域；
    /// - "none"：没有领域绑定，消息走普通聊天兜底。
    ///
    /// 领域被删除时会回落到 "none"。该字段刻意保持字符串而非枚举，
    /// 以维持与前端和数据库的契约。
    #[serde(default = "default_intent_domain_mode")]
    pub intent_domain_mode: String,
    /// 父会话 id；`None` 表示主会话（不是子代理会话）。
    #[serde(default)]
    pub parent_session_id: Option<String>,
    /// 运行该会话的 agent id；`None` 表示未记录（历史会话或普通聊天）。
    #[serde(default)]
    pub agent_id: Option<String>,
    /// 会话类型：`primary`（用户主会话）或 `subagent`（子代理会话）。
    #[serde(default = "default_session_kind")]
    pub kind: String,
    /// 任务模式：`auto`（LLM 决定）、`todo`（线性清单）或 `dag`（图调度）。
    #[serde(default = "default_task_mode")]
    pub task_mode: String,
    /// 子代理会话保存的意图简报 JSON；`None` 表示未提供或非子代理会话。
    #[serde(default)]
    pub subagent_brief: Option<String>,
    /// 会话分支的基线分支名（创建会话时项目当前分支）；旧会话为 `None`。
    #[serde(default)]
    pub base_branch: Option<String>,
    /// 会话分支的基线提交 sha；旧会话为 `None`。
    #[serde(default)]
    pub base_commit: Option<String>,
    /// 会话独占的分支名（如 `ai/<session_id>`）；旧会话为 `None`。
    #[serde(default)]
    pub branch: Option<String>,
    /// 会话 worktree 目录路径；旧会话为 `None`。
    #[serde(default)]
    pub worktree_path: Option<String>,
}

/// [`Session::kind`] 的默认值；旧数据与未显式设置时都是主会话。
fn default_session_kind() -> String {
    "primary".to_string()
}

/// [`Session::task_mode`] 的默认值；旧会话一律按 `auto` 处理。
pub fn default_task_mode() -> String {
    "auto".to_string()
}

/// 会话当前的任务表示与载荷；`payload` 是 `todo` 或 `dag` 的 JSON。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTaskState {
    pub session_id: String,
    /// 生效模式：`todo` 或 `dag`。
    pub mode: String,
    pub payload: String,
    pub updated_at: String,
}

/// [`Session::intent_domain_mode`] 的默认值；读取旧版本持久化数据时同样适用。
fn default_intent_domain_mode() -> String {
    "none".to_string()
}

/// 读时归一化旧数据：只要存在领域绑定就映射为 `'pinned'`（历史的 `'auto'`
/// 也归入其中）；领域为空映射为 `'none'`。
///
/// 只改 serde 默认值不足以修正已经落库的 `'auto'`，因此所有读取会话的
/// SQL 映射都必须调用本函数。
pub fn normalize_intent_domain_mode(domain_id: Option<&str>, _mode: &str) -> String {
    if domain_id.is_none() {
        "none".to_string()
    } else {
        "pinned".to_string()
    }
}

/// 会话内一段消息区间的摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub session_id: String,
    pub message_start_id: String,
    pub message_end_id: String,
    pub summary: String,
    /// 要点列表的 JSON 数组字符串；`None` 表示未提取要点。
    pub key_points: Option<String>,
    pub original_token_count: i32,
    pub summary_token_count: i32,
    /// 生成摘要时使用的模型；`None` 表示未记录。
    pub model_used: Option<String>,
    pub created_at: String,
}

/// 一条会话消息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub session_id: String,
    /// 角色，如 "user" / "assistant" / "tool"。
    pub role: String,
    /// 消息正文。
    pub content: String,
    /// 工具调用的 JSON 字符串；`None` 表示本条没有工具调用。
    pub tool_calls: Option<String>,
    /// 本消息对应的工具调用 id（`role = "tool"` 时使用）。
    pub tool_call_id: Option<String>,
    /// 工具消息对应的真实工具名；旧数据为 `None`，读取时回退到占位名。
    #[serde(default)]
    pub tool_name: Option<String>,
    /// 该消息的 token 数；`None` 表示未统计。
    pub tokens: Option<i32>,
    pub created_at: String,
}

/// 键值设置项。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    /// 字符串值；需要结构化数据时由调用方自行解析（如 JSON）。
    pub value: String,
}

/// 可复用的系统提示词模板。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemPrompt {
    pub id: String,
    pub name: String,
    pub content: String,
    /// 是否为全局默认提示词；同一时刻至多一个为真。
    pub is_default: bool,
    pub created_at: String,
}

/// 已绑定到应用的本地项目目录（用于项目环境扫描）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundProjectModel {
    pub id: String,
    /// 目录路径；在库中唯一。
    pub path: String,
    pub name: String,
    /// 是否在启动或切换项目时自动扫描。
    pub auto_sync: bool,
    /// 最近一次扫描时间（RFC 3339）；`None` 表示从未扫描。
    pub last_scan: Option<String>,
    /// 项目依赖需求的 JSON 字符串；`None` 表示尚未解析。
    pub requirements: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// 某运行时（如 node、python）的可用版本缓存条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeVersionCache {
    /// 运行时类型标识。
    pub runtime_type: String,
    /// 版本号字符串；与 `runtime_type` 组合唯一。
    pub version: String,
    pub display_name: String,
    /// 安装包下载地址。
    pub url: String,
    /// LTS 代号（如 "iron"）；`None` 表示非 LTS。
    pub lts: Option<String>,
    /// 是否为稳定版。
    pub is_stable: bool,
    /// 官方发布日期字符串；格式随数据源而定。
    pub release_date: Option<String>,
    /// 安装包大小（字节）；`None` 表示未知。
    pub file_size: Option<i64>,
    /// 本条缓存最后一次从远端刷新的时间。
    pub fetched_at: String,
}

/// 代理记住的一条结构化记忆。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryRecord {
    pub id: String,
    /// 记忆正文。
    pub content: String,
    /// 分类："fact" / "preference" / "project_context" / "user_info" / "conversation_summary"。
    pub memory_type: String,
    /// 生效范围："global" / "conversation:<id>" / "project:<id>"。
    pub scope: String,
    /// 来源："manual" / "auto_extracted" / "conversation:<id>"。
    pub source: String,
    /// 相关度评分，0.0–1.0。
    pub relevance: f64,
    /// 逗号分隔的标签，用于简单分类。
    pub tags: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_accessed_at: String,
    /// 累计被访问次数。
    pub access_count: i32,
}

/// `workflow_runs` 表的记录：一次工作流执行的快照。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRunRecord {
    pub id: String,
    pub workflow_name: String,
    /// 运行状态，合法值："running" / "completed" / "failed" / "cancelled"。
    pub status: String,
    /// 各步骤结果的 JSON 对象（HashMap<String, Value>）。
    pub step_results: Option<String>,
    /// 步骤进度的 JSON 字符串；`None` 表示未上报。
    pub step_progress: Option<String>,
    /// 失败原因；`None` 表示没有错误。
    pub error: Option<String>,
    /// 触发方式，合法值："manual"（手动）与 "scheduled"（定时）。
    pub trigger_type: String,
    pub started_at: String,
    /// 结束时间；`None` 表示仍在运行。
    pub finished_at: Option<String>,
}

/// `intent_domains` 表的记录：路由的第一层分类。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentDomainRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 是否为当前活跃领域。自会话拥有独立领域状态后，它也充当**新会话的默认领域**。
    ///
    /// 注意它与 [`IntentRecord::enabled`] 含义不同：`is_active` 表示“整个领域
    /// 当前被选中”，`enabled` 表示“单个意图是否参与路由”，两者互不推导。
    pub is_active: bool,
    /// 领域来源（如 "user" 表示用户创建，或内置种子）；数据库层不校验。
    pub source: String,
    /// 领域结构版本号，导入与升级时用于比对。
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 意图的角色偏好与资源上限。
///
/// 与旧的单值字段（`default_agent`、`model_id`、`max_iterations`、
/// `system_prompt_appendix`、`auto_escalate`）并存：旧记录解析出全默认值，
/// 由 [`IntentRecord`] 上的 `effective_*` 方法回落到旧列。所有字段都有默认值，
/// 缺失字段不会让整份配置解析失败。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleConfig {
    /// 偏好角色名（如 "explorer"、"editor"）；空表示沿用 `default_agent`。
    pub preferred_roles: Vec<String>,
    /// 允许启动的子代理 id 集合；空表示不额外限制。
    pub allowed_subagents: Vec<String>,
    /// 模型覆盖；空表示沿用 `model_id`。
    pub model_override: String,
    /// 预算上限（节点数或轮数，由消费方解释）；`None` 表示沿用 `max_iterations`。
    pub budget_cap: Option<usize>,
    /// 任务补充说明；空表示沿用 `system_prompt_appendix`。
    pub task_appendix: String,
    /// 升级策略（如 "auto" / "none"）；空表示由 `auto_escalate` 推导。
    pub escalation_policy: String,
}

impl RoleConfig {
    /// 解析偏好角色：新字段非空直接用；否则把旧 `default_agent` 中无歧义的
    /// worker 名映射为角色名。
    ///
    /// `thinker` 同时对应 planner 与 reviewer，存在歧义，返回空由调用方决定。
    pub fn resolved_preferred_roles(&self, default_agent: &str) -> Vec<String> {
        if !self.preferred_roles.is_empty() {
            return self.preferred_roles.clone();
        }
        let role = match default_agent.trim() {
            "code_explorer" | "explorer" => "explorer",
            "code_editor" | "editor" => "editor",
            "shell" | "runner" => "runner",
            _ => return Vec::new(),
        };
        vec![role.to_string()]
    }
}

/// `intents` 表的记录：领域内的一条具体处理路径。
///
/// 能力包字段映射到历史列名：prompt_appendix → system_prompt_appendix，
/// model_override → model_id，max_turns → max_iterations。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentRecord {
    pub id: String,
    pub domain_id: String,
    /// 领域内唯一的名称。
    pub name: String,
    pub description: String,
    /// 触发示例句子，落库为 JSON 数组文本。
    pub examples: Vec<String>,
    /// 是否参与路由。与 [`IntentDomainRecord::is_active`] 不同：
    /// 后者指整个领域被选中，这里指单条意图是否可用。
    pub enabled: bool,
    /// 意图版本号；每次更新由数据库层 +1。
    pub version: i64,
    /// 提示词附录；映射列 system_prompt_appendix。
    pub prompt_appendix: Option<String>,
    /// 模型覆盖；映射列 model_id。
    pub model_override: Option<String>,
    /// 轮数上限；映射列 max_iterations。
    pub max_turns: Option<usize>,
    /// 工具三态权限表；落库为 JSON 对象文本。
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    /// 默认执行子 agent；映射列 default_subagent，空串读作 None。
    pub default_subagent: Option<String>,
    /// 领域内的展示与路由顺序，越小越靠前；读取时按此升序。
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 意图级工具权限的三态取值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolPermission {
    /// 免确认直接执行。
    Allow,
    /// 执行前需要确认。
    Ask,
    /// 拒绝执行。
    Deny,
}

/// 会话回合日志中的单条记录。
///
/// `detail` 只落库、不进实时事件，前端按需展开；`at` 为 RFC3339 时间。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogEntry {
    /// 回合内自增序号，从 1 开始。
    pub seq: u32,
    /// 条目产生时间（RFC3339）。
    pub at: String,
    /// 阶段：question/understand/plan/confirm/route/prepare/execute/review/answer/notice。
    pub stage: String,
    /// 级别：info/warn/error。
    pub level: String,
    /// 人话标题。
    pub title: String,
    /// 一行摘要。
    pub summary: String,
    /// 相对于回合开始的耗时（毫秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    /// 原始明细，仅落库。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

/// 历史回合列表用的摘要（不含条目）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogSummary {
    pub turn_id: String,
    pub status: String,
    pub path: String,
    pub question: String,
    pub model_id: Option<String>,
    pub persona_name: Option<String>,
    pub started_at: String,
    pub total_ms: Option<u64>,
    pub entry_count: i64,
}

/// 一个完整回合的日志记录（条目从 `entries_json` 反序列化）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnLogRecord {
    pub turn_id: String,
    pub session_id: String,
    pub status: String,
    pub path: String,
    pub question: String,
    pub model_id: Option<String>,
    pub persona_name: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub total_ms: Option<u64>,
    pub entry_count: i64,
    /// 本回合意图路由结果（`{ intents, source, confidence, at }`）；旧行为 `None`。
    pub intent_json: Option<String>,
    pub entries: Vec<TurnLogEntry>,
}

/// 一次 LLM 子调用的完整留痕（原始请求 + 原始响应）。
///
/// 与回合时间线的 `TurnLogEntry` 解耦：这里不做 8KB 截断，只受 5MB 安全上限约束。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTraceRecord {
    /// 记录主键（uuid）。
    pub id: String,
    /// 所属回合。
    pub turn_id: String,
    /// 所属会话。
    pub session_id: String,
    /// 回合内调用序号，从 1 开始。
    pub seq: i64,
    /// 阶段：route/plan/execute/review/worker:<name>/tool_round。
    pub stage: String,
    /// 工具循环轮次（0 基）；非循环调用为 `None`。
    pub round: Option<i64>,
    /// 模型标识。
    pub model_id: Option<String>,
    /// 调用开始时间（RFC3339）。
    pub started_at: String,
    /// 调用耗时（毫秒）。
    pub elapsed_ms: Option<i64>,
    /// 输入 token 数（provider 用量优先，否则估算）。
    pub request_tokens: Option<i64>,
    /// 输出 token 数。
    pub response_tokens: Option<i64>,
    /// 完整请求原文（JSON 字符串）。
    pub request_json: String,
    /// 完整响应原文（JSON 字符串）。
    pub response_json: String,
    /// 是否因超过 5MB 安全上限被截断。
    pub is_truncated: bool,
    /// 该次调用是否以错误结束。
    pub is_error: bool,
    /// 错误信息（`is_error` 时）。
    pub error: Option<String>,
}

impl LlmTraceRecord {
    /// 转成列表/实时事件用的摘要（不含原文）。
    pub fn to_summary(&self) -> LlmTraceSummary {
        LlmTraceSummary {
            id: self.id.clone(),
            turn_id: self.turn_id.clone(),
            session_id: self.session_id.clone(),
            seq: self.seq,
            stage: self.stage.clone(),
            round: self.round,
            model_id: self.model_id.clone(),
            started_at: self.started_at.clone(),
            elapsed_ms: self.elapsed_ms,
            request_tokens: self.request_tokens,
            response_tokens: self.response_tokens,
            is_truncated: self.is_truncated,
            is_error: self.is_error,
            error: self.error.clone(),
        }
    }
}

/// LLM 调用摘要（列表与实时事件用，不含原始请求/响应）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTraceSummary {
    pub id: String,
    pub turn_id: String,
    pub session_id: String,
    pub seq: i64,
    pub stage: String,
    pub round: Option<i64>,
    pub model_id: Option<String>,
    pub started_at: String,
    pub elapsed_ms: Option<i64>,
    pub request_tokens: Option<i64>,
    pub response_tokens: Option<i64>,
    pub is_truncated: bool,
    pub is_error: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_preferred_roles_prefers_new_field() {
        let config = RoleConfig {
            preferred_roles: vec!["reviewer".to_string()],
            ..RoleConfig::default()
        };
        assert_eq!(
            config.resolved_preferred_roles("code_editor"),
            vec!["reviewer".to_string()]
        );
    }

    #[test]
    fn resolved_preferred_roles_falls_back_to_unambiguous_worker() {
        let config = RoleConfig::default();
        assert_eq!(
            config.resolved_preferred_roles("code_explorer"),
            vec!["explorer".to_string()]
        );
        // thinker 同时对应 planner / reviewer，歧义时返回空。
        assert!(config.resolved_preferred_roles("thinker").is_empty());
    }

    fn sample_session() -> Session {
        Session {
            id: "session-a".to_string(),
            title: "测试会话".to_string(),
            model_id: "model-a".to_string(),
            provider: "test".to_string(),
            system_prompt: None,
            persona_id: None,
            config: None,
            title_source: "manual".to_string(),
            archived: false,
            created_at: "2026-11-05T00:00:00Z".to_string(),
            updated_at: "2026-11-05T00:00:00Z".to_string(),
            mode: "chat".to_string(),
            project_id: None,
            intent_domain_id: Some("domain-a".to_string()),
            intent_domain_mode: "pinned".to_string(),
            parent_session_id: None,
            agent_id: None,
            kind: "primary".to_string(),
            task_mode: "auto".to_string(),
            subagent_brief: None,
            base_branch: None,
            base_commit: None,
            branch: None,
            worktree_path: None,
        }
    }

    #[test]
    fn session_json_round_trips_intent_domain_fields() {
        let session = sample_session();
        let json = serde_json::to_string(&session).unwrap();
        let restored: Session = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.intent_domain_id.as_deref(), Some("domain-a"));
        assert_eq!(restored.intent_domain_mode, "pinned");
        assert_eq!(restored.id, session.id);
    }

    #[test]
    fn session_json_without_intent_fields_still_deserializes() {
        let mut value = serde_json::to_value(sample_session()).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("intent_domain_id");
        object.remove("intent_domain_mode");

        let restored: Session = serde_json::from_value(value).unwrap();

        assert!(
            restored.intent_domain_id.is_none(),
            "缺少 intent_domain_id 的旧 JSON 必须默认为 None"
        );
        assert_eq!(
            restored.intent_domain_mode, "none",
            "缺少 intent_domain_mode 的旧 JSON 必须默认为 none"
        );
    }

    #[test]
    fn legacy_auto_mode_normalizes_to_pinned() {
        assert_eq!(
            normalize_intent_domain_mode(Some("domain-a"), "auto"),
            "pinned",
            "显式存为 auto 的历史会话必须按 pinned 处理"
        );
    }

    #[test]
    fn missing_domain_normalizes_to_none() {
        assert_eq!(
            normalize_intent_domain_mode(None, "auto"),
            "none",
            "领域为空的会话必须按 none 处理"
        );
        assert_eq!(normalize_intent_domain_mode(None, "pinned"), "none");
    }

    #[test]
    fn pinned_mode_is_preserved() {
        assert_eq!(
            normalize_intent_domain_mode(Some("domain-a"), "pinned"),
            "pinned"
        );
    }


}
