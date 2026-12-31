---
status: approved
date: 2026-12-31
---
# 会话绑定数据结构优化 PRD

## 背景

会话（session）当前把身份元数据、模型/提示词、项目与子代理关系、Git 绑定、MCP 绑定全部塞在 `sessions` 单表 23 个列里，并伴随以下结构问题：

- 关联数据用无 schema 的 JSON 文本存储：`sessions.config` 只被后端读取 `enabled_tools`，前端却还会写入后端不读的 `workspace_path`；`linked_mcp_servers` 是无外键的 JSON 数组；`request_ctx:<session_id>` 藏在通用 `settings` 表中。
- 子代理会话与主会话共用 `sessions` 表并复制父会话的 Git 绑定与 MCP 列表，所有权语义模糊。
- 新库默认未开启 `PRAGMA foreign_keys`，`delete_session` 手工清理遗漏 `session_task_state`、`clarification_sessions`，`clear_session` 只删 messages 导致摘要悬空；删除项目会把 `project_id` 置空产生无项目会话。
- `session_repo.rs` 与 `repository.rs` 中同一份 23 列 `SELECT`/映射重复 5 处；前端 `Session` 类型与数据库列 1:1 镜像；列表接口返回包含 `system_prompt`、`config` 原文的完整会话。
- 迁移全靠逐列 `pragma_table_info` 探测，没有 schema 版本；`sessions.mode` 已成为业务不读取的遗留字段。

当前项目仍在整体研发期，无历史数据兼容包袱，适合一次性把会话数据结构改为职责清晰、约束完整、类型安全的形态。

## 目标

- 引入 schema 版本管理，把初始化与迁移改为按版本顺序执行的显式迁移；全新库直接建立新结构，旧库一次性迁移到新结构并清理孤儿数据。
- 规范化会话附属数据：Git 绑定、MCP 绑定、冻结请求上下文从 `sessions` 宽表 / `settings` / JSON 列迁出为独立表，补齐外键与 `ON DELETE CASCADE`，连接层统一开启外键约束。
- 收口会话模型与接口：后端会话结构按职责分组，`config` 改为强类型 `SessionConfig` 并在写入时校验；列表与详情返回不同粒度的 DTO；前端类型与 store 同步收敛。
- 修正生命周期语义：删除会话可靠清理全部附属数据（含子会话）；清空会话语义完整；删除项目/人设的引用行为明确；移除 `mode` 等失效字段。

## 非目标

- 不新增会话级 Skills、记忆范围、权限/预算、Workflow 归属等产品能力。
- 不改任务执行逻辑、prompt 组装内容、模型/人格解析结果；`session_task_state.mode` 作为 payload 类型判别保留。
- 不把 MCP 审计日志接入会话（`mcp_audit_log.conversation_id` 本次不改）。
- 不改 MCP 服务器配置存储（仍为应用配置 JSON），不改 `ai/<id>` 分支命名与 worktree 位置规则。
- 不做会话绑定可视化 UI（后续需求另议）。

## 分级

`large`：改数据模型与数据库 schema、改 IPC 请求/响应契约、跨 core / api / server / client / 前端多 crate。

## 目标结构

### 数据库表

- `sessions`：只保留会话核心列——身份与归档（`id`、`title`、`title_source`、`archived`、`created_at`、`updated_at`）、模型（`model_id`、`provider`）、提示词与人格（`system_prompt`、`persona_id`）、项目（`project_id`）、任务模式（`task_mode`）、子代理关系（`parent_session_id`、`agent_id`、`kind`、`subagent_brief`）、强类型配置 JSON（`config`）。移除 `mode`、`linked_mcp_servers` 及四个 Git 列。
- `session_git_bindings`：`session_id` 主键，`base_branch` / `base_commit` / `branch` / `worktree_path` 非空；仅主会话持有，外键级联删除。
- `session_mcp_bindings`：`(session_id, server_name)` 联合主键，外键级联删除；沿用现有按 server name 归一化的语义。
- `session_request_context`：`session_id` 主键，保存冻结请求上下文 JSON 与更新时间，替代 `settings` 中的 `request_ctx:<session_id>` 键。
- 所有会话附属表（`messages`、`session_summaries`、`clarification_sessions`、`session_turn_logs`、`session_task_state`、`session_llm_traces`）补 `session_id` 外键与 `ON DELETE CASCADE`。
- `sessions.parent_session_id` 自引用 `ON DELETE CASCADE`；`sessions.persona_id` 引用 `personas(id) ON DELETE SET NULL`；`sessions.project_id` 引用 `projects(id) ON DELETE RESTRICT`。
- 连接建立后统一开启 `PRAGMA foreign_keys = ON`；迁移重建表期间按 SQLite 要求在事务外临时关闭并在结束前做外键检查。

### 会话模型与契约

- 核心层 `Session` 聚合按职责分组：身份/归档、模型、提示词与人格、项目、任务模式、强类型 `SessionConfig`、可选 Git 绑定、可选子代理绑定、有效 MCP 绑定列表。子代理不持有自己的 Git/MCP 行，读取时按父会话继承有效值；对外输出与现有界面消费方式兼容。
- `SessionConfig` 仅包含 `enabled_tools: Option<Vec<String>>`，序列化写入 `sessions.config` 前校验；拒绝未知字段（包括已废弃的 `workspace_path`）；`session.update_session_config` 入参改为结构化对象。
- `session.list_sessions`、`session.list_archived_sessions`、`session.list_children` 返回轻量 `SessionSummary`（不含 `system_prompt`、`config` 等大字段）；`session.get_session` 返回完整会话详情（含 `config`、Git 绑定、MCP 绑定、提示词）。
- 前端 `Session` 类型与 store 按新契约拆分摘要与详情，移除 `mode` 与 `workspace_path` 相关死代码。

### 行为修正

- 删除会话：依赖外键级联删除全部会话附属数据（含 `session_task_state`、`clarification_sessions`、`session_request_context` 及子会话）；删除逻辑在单事务内完成。
- 清空会话：删除 `messages`、`session_summaries`、`clarification_sessions`、`session_task_state`、`session_request_context`；保留 `session_turn_logs` 与 `session_llm_traces` 作为运行记录。
- 删除项目：项目下仍有会话（含归档会话）时拒绝删除并返回明确错误，不产生无项目会话；删除人设时将会话 `persona_id` 置空。
- 迁移：旧库数据按规则迁移——`linked_mcp_servers` 转为绑定行；`config` 归一化为 `SessionConfig`（丢弃未知字段）；主会话四个 Git 列完整时迁入 `session_git_bindings`，子会话不迁；`settings.request_ctx:<id>` 迁入 `session_request_context`；清理无对应会话的孤儿附属行与 `request_ctx` 键；悬空的 `project_id` / `persona_id` 置空；迁移完成后校验外键。

## 验收标准

1. 全新数据库直接创建目标结构，`PRAGMA user_version` 为最新版本；旧结构数据库（含会话、消息、摘要、澄清、任务状态、回合日志、LLM 留痕、MCP 列表、request_ctx 键）打开后自动迁移，数据完整保留且无孤儿行，外键检查通过。
2. 在开启外键约束的连接上：删除会话后其 `messages`、`session_summaries`、`clarification_sessions`、`session_turn_logs`、`session_task_state`、`session_llm_traces`、`session_request_context`、`session_git_bindings`、`session_mcp_bindings` 及子会话全部清空；清空会话按新语义清理且摘要/请求上下文不残留。
3. 删除仍有会话的项目返回明确错误且项目与会话均保留；删除人设后相关会话仍可读取并保留 `persona_id = NULL`；不再出现 `project_id` 为空的会话。
4. `session_git_bindings` 只存在主会话行；子会话读取 Git 工作区与 MCP 绑定结果与迁移前继承结果一致，归档/工作区解析行为不变。
5. `session.update_session_config` 只接受合法 `SessionConfig`，非法结构与未知字段被拒绝；写入后 `enabled_tools` 生效；前端不再读写 `config` 字符串与 `workspace_path`。
6. 列表接口返回摘要且不含 `system_prompt`、`config`；详情接口返回完整会话；侧边栏、聊天头部、输入坞、会话信息面板、MCP 绑定弹窗在明暗主题下行为不变，会话信息面板的“模式”改展示任务模式。
7. 代码中不再存在 `sessions.mode`、`linked_mcp_servers` JSON 列、`request_ctx:` 设置键相关读写路径；`session_repo.rs` 中 23 列重复查询被统一映射函数替代。
8. 迁移测试、core/api 定向测试、前端定向测试、`cargo make ci`、`cargo make docs-check`、`cargo make board-check` 通过。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| session-structure-refactor#1 | 实现 schema 版本化迁移与目标表结构（会话表重建、Git/MCP/请求上下文新表、附属表外键级联、外键开启与孤儿清理），更新 core 仓储映射与迁移/CRUD 测试 | 0.75d | 无 |
| session-structure-refactor#2 | 重构核心/API 会话聚合与接口：强类型 `SessionConfig`、摘要/详情 DTO、子会话继承解析、删除/清空/删项目/删人设语义，更新 server/client/协议与后端测试 | 0.75d | session-structure-refactor#1 |
| session-structure-refactor#3 | 前端类型、store、API 与组件迁移到新会话契约，移除 `mode` 与 `workspace_path` 死代码，更新前端测试并完成全量验证 | 0.5d | session-structure-refactor#2 |
