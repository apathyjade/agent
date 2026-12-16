//! 提示词 id 常量。代码只引用这里，正文在同目录 `builtin/` 下。

pub const TASK_PROTOCOL_COMMON: &str = "task_protocol.common";
pub const TASK_PROTOCOL_AUTO: &str = "task_protocol.auto";
pub const TASK_PROTOCOL_TODO: &str = "task_protocol.todo";
pub const TASK_PROTOCOL_DAG: &str = "task_protocol.dag";
pub const SESSION_DEFAULT: &str = "session.default";
pub const SESSION_SCAFFOLD: &str = "session.scaffold";
pub const SESSION_CONTINUATION: &str = "session.continuation";
pub const SESSION_CLOSURE: &str = "session.closure";
pub const SESSION_RETRY: &str = "session.retry";
pub const ROLE_PLANNER: &str = "role.planner";
pub const ROLE_EXPLORER: &str = "role.explorer";
pub const ROLE_EDITOR: &str = "role.editor";
pub const ROLE_RUNNER: &str = "role.runner";
pub const ROLE_REVIEWER: &str = "role.reviewer";
pub const ROLE_RESEARCHER: &str = "role.researcher";
pub const ROLE_DEFAULT: &str = "role.default";
pub const ROLE_COT_STEPS: &str = "role.cot_steps";
pub const ROLE_THINKER: &str = "role.thinker";
pub const ROLE_CRITIC: &str = "role.critic";
pub const ROLE_MCP_BRIDGE: &str = "role.mcp_bridge";
pub const PLANNER_SYSTEM: &str = "planner.system";
pub const PLANNER_DECOMPOSE: &str = "planner.decompose";
pub const ROUTING_RERANK: &str = "routing.rerank";
pub const ROUTING_DECOMPOSE: &str = "routing.decompose";
pub const ROUTING_CLARIFY: &str = "routing.clarify";
pub const ROUTING_SCOPE: &str = "routing.scope";
pub const WORKFLOW_GENERATE: &str = "workflow.generate";
pub const OVERVIEW_GENERATE: &str = "overview.generate";
pub const OVERVIEW_UPDATE: &str = "overview.update";

/// 全部已知 id；新增 id 必须同时加内置文件（有覆盖测试）。
pub const ALL: &[&str] = &[
    TASK_PROTOCOL_COMMON,
    TASK_PROTOCOL_AUTO,
    TASK_PROTOCOL_TODO,
    TASK_PROTOCOL_DAG,
    SESSION_DEFAULT,
    SESSION_SCAFFOLD,
    SESSION_CONTINUATION,
    SESSION_CLOSURE,
    SESSION_RETRY,
    ROLE_PLANNER,
    ROLE_EXPLORER,
    ROLE_EDITOR,
    ROLE_RUNNER,
    ROLE_REVIEWER,
    ROLE_RESEARCHER,
    ROLE_DEFAULT,
    ROLE_COT_STEPS,
    ROLE_THINKER,
    ROLE_CRITIC,
    ROLE_MCP_BRIDGE,
    PLANNER_SYSTEM,
    PLANNER_DECOMPOSE,
    ROUTING_RERANK,
    ROUTING_DECOMPOSE,
    ROUTING_CLARIFY,
    ROUTING_SCOPE,
    WORKFLOW_GENERATE,
    OVERVIEW_GENERATE,
    OVERVIEW_UPDATE,
];
