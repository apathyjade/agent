# 移除意图管理并收敛到 Agent 定义：设计

> 日期：2026-12-19
> 状态：已确认（用户批准彻底收敛）

## 1. 目标

删除意图管理整套（领域/意图/能力包/解析/种子/UI/RPC/表），把角色相关配置全部收敛到 `AgentDef`（`agents/*.md` frontmatter）。角色能力只存在一处，不再有 `role + intent_id` 双层标签，也不再有任何「能写不生效」的字段。

## 2. 收敛后的 AgentDef

```yaml
---
name: reviewer
description: 审阅代码 diff
mode: subagent          # primary | subagent | all（缺省 primary）
system: (正文)
model: { provider, model, variant }
tools: [read, grep]
skills: [skill-a]       # 新增：注入该角色回合/节点的技能附录
mcp_servers: [github]   # 新增：声明用到的 MCP 服务器（执行期收窄后续实现）
permissions: [{ action, resource, effect }]
steps: 12
hidden: false
color: "#7aa2f7"
disabled: false
---
```

- 删除 `execution`（`AgentExecutionSpec`）整段：`tools` 为唯一工具边界，`steps` 为唯一轮次上限。
- 意图能力包全部维度收敛到 `AgentDef`（原意图能力 → agent 配置）：

| 原意图能力 | 收敛后 |
|---|---|
| `tool_permissions` 三态 | `permissions`（`compile_policy` → `RunPolicy`） |
| `allowed_tools` | `tools` |
| `default_agent`/`default_subagent` | 节点 `role` / 子代理 `agent_id` 选 `AgentDef` |
| `model_override` | `model` |
| `max_turns` | `steps` |
| `prompt_appendix` | 正文 `system`（角色提示词整体在定义里） |
| 绑定 skills | `skills` |
| 绑定 MCP 服务器 | `mcp_servers` |

- 角色解析统一：`resolve_role` 产出的 `ResolvedRole` 携带 `AgentDef` 的 `model`、`steps`、`permissions`（编译成 `RunPolicy`）、`skills`；`node_runtime`、`TodoExecutor`、子代理回合统一消费，不再有意图参数与 `default_subagent`/`max_turns` 覆盖。
- 子代理回合预算 = min(harness 单段预算, `AgentDef.steps`)；节点回合上限 = min(调度分配预算, `AgentDef.steps`)；模型优先级 agent `model` > 上下文模型。
- `skills` 渲染沿用 `render_skill_appendix`（global → project 查找，缺失告警跳过，不阻断）：子代理回合按 `session.agent_id`，DAG/todo 节点按节点 `role`。
- `mcp_servers` 本轮只做字段解析、目录内保存与 `agents.list_agents` 返回；不做执行期过滤。

## 3. 删除意图管理

### 后端
- 删除 `crates/api/src/intent.rs`、`crates/api/src/intent_resolver.rs`、`crates/features/src/intent_management/`、`crates/core/src/db/intent_repo.rs`；`scope_repo` 与 `resource_scopes` 仅被意图使用，一并删除；清理 `llm` 中不再被引用的 intent 路由/scope 残留。
- `AppState::new` 不再播种内置意图；会话模型去掉 `intent_domain_id` / `intent_domain_mode`；`session.rs` 去掉领域提示块、`turn_intent` 解析、`intent_tasks`/`parse_turn_intents`、`intent_json` 写入。
- `todo_runner`/`dag_runner`：去掉 `intent` 解析参数、`default_subagent` 覆盖 role、`max_turns` 覆盖；节点只按 `role` 解析；`ResolvedRole` 扩展为携带 `model`/`steps`/`permissions`(编译为 `RunPolicy`)/`skills`，`node_runtime` 与 `TodoExecutor` 全部按角色定义应用；`resolve_allowed_tools` / 子代理预算只读 `AgentDef`。
- 工具：`plan_dag`/`todo_write` 删除 `intent_id` 字段、`allowed_intents` 白名单与校验；`SubagentBrief` 删除 `source_intent_id`。
- `orchestrator` 相关结构中的 `intent_id` 字段清掉。

### 协议与服务端
- 删除 `protocol::methods` 中所有 `INTENT_*` 常量与 `server::methods::intent` 模块、dispatch 分支、`server/tests/domain_intent.rs`。
- `intent.get_pending_clarification` 改为 `clarification.get_pending`（`server::methods::clarification::get_pending`），前端 API 同步。

### 前端
- 删除 `IntentManagerPage`、`SessionIntentSelector`、`api/intent.ts`（其中 `getPendingClarification` 迁到 clarification/session API 并改 RPC 名）、`ModuleBar` 管理入口与对应 store 状态。
- `TaskPanel` / `types` / `sessionSlice` 去掉 `intent_id` 标签与名称解析；`TaskPanel` 只展示 role。
- `AgentsPanel` 可展示 agent 的 `skills` / `mcp_servers`（只读展示）。
- 清理相关测试与 mock。

### DB 迁移
新增迁移（幂等判断列/表存在）：`DROP TABLE intents`、`DROP TABLE intent_domains`、`DROP TABLE resource_scopes`；`ALTER TABLE sessions DROP COLUMN intent_domain_id` / `intent_domain_mode`；`ALTER TABLE session_turn_logs DROP COLUMN intent_json`。读取模型同步删除字段，旧库不回填。

## 4. 备选与否决

- 保留意图作为“能力包 preset”：被否决——skills/mcp 改挂 AgentDef 后意图无任何独有能力，且要继续维护一套域/表/UI。
- 保留旧列不 DROP：被否决——用户要求彻底收敛；列/表不再被读写只会留脏数据。
- 暂不接 `skills` 到 AgentDef：被否决——skills 唯一消费点原本就是意图绑定的子代理回合，删意图必须给 skills 找新家；MCP 只加字段不接线（收窄另卡），避免再造死字段。

## 5. 风险

- 旧会话历史 `intent_json` 丢失（仅调试展示，可接受）。
- 旧 `subagents` brief 里带 `source_intent_id` 的历史 JSON 需可反序列化：`SubagentBrief` 不启用 `deny_unknown_fields`，README 字段删除后旧数据自动忽略。
- DAG/todo 节点失去按节点的轮次/角色覆盖，回到 role 自身配置；如后续需要，应作为 agent 字段扩展而不是引入新标签层。
