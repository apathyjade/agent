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

已知偏差（不阻塞验收）：`is_parallel_safe` 对目录定义的角色保守判为串行（目录无并发级别字段）；子会话的工具集尚未按自身 `agent_id` 的 `def.tools` 收窄（`RunPolicy` 已生效）。

已接入：`AppState::spawn_agents_watcher` 在 server 启动时挂 `notify` 监听，Markdown 变更原子替换运行时目录；fast 路径与 deep 执行器的偏好角色都先按 catalog 解析。
