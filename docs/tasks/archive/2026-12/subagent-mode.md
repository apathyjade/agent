---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
id: subagent-mode#1
change: subagent-mode
verified: 8c96568
completed: 2026-12-10
---
# 落地 OpenCode 式子代理模式

全部阶段落地：

- **数据与目录**：`AgentDef` / `AgentCatalog` 取代静态 profile（内置种子）；`agents/` 目录 Markdown + frontmatter 递归发现，全局→项目合并；`notify` 去抖热加载。
- **权限内核**：`PermissionRule` glob + 最后匹配 + 三态；`RunPolicy` 编译为 Deny 移除 / Ask 确认 / Allow 放行；`action=subagent` 单独门控。
- **子会话与后台**：`sessions` 新增 `parent_session_id` / `agent_id` / `kind` 与索引；`subagent` 工具 + `SubagentRunner`；`BackgroundRuns` 后台执行、父忙排队、结果回报父会话。
- **意图集成**：`allowed_subagents` 投影与白名单收窄；`preferred_roles` 旧 `default_agent` 正确投影。
- **前端**：`agents.list_agents` RPC + Agent 管理页（来源 / 模式 / 可用状态）；会话侧栏对 `kind = subagent` 标注 `[子代理]`。

验证：`cargo make ci`、`docs-check`、`board-check`、`flow-check` 全绿。

剩余（卡不能进待验收，`tasks.md` 仍有 3 项未勾）：无——`tasks.md` 已全部勾选，待人工验收。

已知偏差（不阻塞验收）：无。

已接入：`AppState::spawn_agents_watcher` 在 server 启动时挂 `notify` 监听，Markdown 变更原子替换运行时目录；fast 路径与 deep 执行器的偏好角色都先按 catalog 解析。

## 验收后修复（2026-12-10）

- **报告串会话**：`subagent_report` 独立 topic（payload 带 `session_id`），前端只在会话匹配时刷新消息，否则仅刷新会话列表；不再复用无会话维度的 `stream_chunk`。
- **退出未取消**：`run_stdio` / `run_pipe` 退出前调用 `BackgroundRuns::cancel_all`。
- **目录后建不生效**：watcher 对不存在的根先监听最近已存在祖先（非递归），目录出现后补挂递归监听；测试 `crates/features/tests/agents_watch.rs`。
- **续跑丢弃提示词**：`task_id` 续跑改为在原子会话里真正执行提示词（原本只回 id）；测试覆盖。
- **子会话工具收窄**：`resolve_allowed_tools` 对 `kind = subagent` 用自身 `def.tools` 与会话上限取交集。
- **任务表只增不减**：任务结束即回收句柄；会话登记超 512 条按 task id 丢弃最老的。
- **目录角色永远串行**：`is_parallel_safe` 改为「目录定义优先」——声明的工具全在只读白名单（read/glob/grep/list/search/webfetch…）才并行，含写工具或未声明工具集一律串行；静态 profile 回退不变。
