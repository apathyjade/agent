//! 内置工具名常量：策略判定与注册表特判统一引用，避免硬编码字面量漂移。

/// shell 执行工具。
pub const SHELL: &str = "shell";
/// 后台 shell 输出查询工具。
pub const SHELL_OUTPUT: &str = "shell_output";
/// 后台 shell 终止工具。
pub const SHELL_KILL: &str = "shell_kill";
/// 向用户澄清提问的工具（自带交互通道，无需再审批）。
pub const ASK_USER: &str = "ask_user";
/// 子代理委派工具。
pub const SUBAGENT: &str = "subagent";
/// 线性任务清单工具。
pub const TODO_WRITE: &str = "todo_write";
/// 读取文件工具。
pub const READ: &str = "read";
/// 写入文件工具。
pub const WRITE: &str = "write";
/// 编辑文件工具。
pub const EDIT: &str = "edit";
/// 列出目录工具。
pub const LIST: &str = "list";
/// 删除文件工具。
pub const DELETE: &str = "delete";
/// 移动文件工具。
pub const MOVE: &str = "move";
/// 搜索文件内容工具。
pub const SEARCH: &str = "search";
/// 项目概况工具。
pub const PROJECT_OVERVIEW: &str = "project_overview";
/// 网络抓取工具。
pub const FETCH: &str = "fetch";
/// 当前时间工具。
pub const NOW: &str = "now";
/// 工具链状态工具。
pub const TOOLCHAIN_STATUS: &str = "toolchain_status";
/// 长期记忆写入工具。
pub const REMEMBER: &str = "remember";
