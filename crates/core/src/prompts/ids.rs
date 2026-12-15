//! 提示词 id 常量。代码只引用这里，正文在同目录 `builtin/` 下。

pub const TASK_PROTOCOL_COMMON: &str = "task_protocol.common";
pub const TASK_PROTOCOL_AUTO: &str = "task_protocol.auto";
pub const TASK_PROTOCOL_TODO: &str = "task_protocol.todo";
pub const TASK_PROTOCOL_DAG: &str = "task_protocol.dag";
pub const SESSION_DEFAULT: &str = "session.default";
pub const SESSION_SCAFFOLD: &str = "session.scaffold";

/// 全部已知 id；新增 id 必须同时加内置文件（有覆盖测试）。
pub const ALL: &[&str] = &[
    TASK_PROTOCOL_COMMON,
    TASK_PROTOCOL_AUTO,
    TASK_PROTOCOL_TODO,
    TASK_PROTOCOL_DAG,
    SESSION_DEFAULT,
    SESSION_SCAFFOLD,
];
