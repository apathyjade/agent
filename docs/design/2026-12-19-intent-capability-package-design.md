# 意图能力包整理设计

> 状态：草案，待确认
> 日期：2026-12-19

## 1. 目标

把「意图管理」收敛成一个清晰、可执行、没有死字段的模型：

**意图 = 稳定标签 + 可解析的能力包。**

标签负责被选中，能力包负责命中后如何执行；任何携带意图标签的执行单元，都通过同一个入口解析出同一份能力配置，用来收窄本次执行的可选项。

非目标：

- 本轮不实现 agent 绑定工作流（见 §9 待定）。
- 本轮不做工作流引擎替换或框架选型。

## 2. 概念分层

1. **Domain（领域）**：意图标签的候选集合 + 领域说明，只决定「这一轮哪些意图可选」，不承载能力配置。
2. **Intent（意图）**：标签 + 能力包。
   - 识别面：`name`、`description`、`examples`、`enabled`、`sort_order`。
   - 能力包：见 §3。
3. **落点（carrier）**：携带 `intent_id` 的执行单元——DAG 节点、todo 条目、子代理、以及后续的「本轮手动指定意图」。落点只存意图 id，执行前统一解析为 `ResolvedIntent` 快照。

## 3. 能力包（执行面）

只保留以下 7 项：

| 项 | 语义 |
|---|---|
| 工具权限 | 每个工具三态：`允许` / `需确认` / `拒绝`。未配置的工具跟随系统默认，只配例外。 |
| MCP 服务器 | 收窄本次可用的 MCP 服务器。 |
| 绑定 Skill | 勾选的 skill 在该意图执行时注入提示词，作为快速收窄 skill 的方式，不把全量 skill 给模型。 |
| 提示词附录 | 命中该意图时追加到提示词的文本。 |
| 默认执行子 agent | 单选。该意图默认使用哪个子 agent 执行；留空沿用现有选择。 |
| 模型覆盖 | 覆盖默认模型。 |
| 轮数上限 | 覆盖最大轮数。 |

### 3.1 工具权限

- 三态：`允许`（免确认直接执行）/ `需确认` / `拒绝`。
- 只管审批策略，不管工具是否存在；工具是否可用由角色/agent 的 `tools`、会话上限决定。
- 优先级：**系统/角色硬拒绝 > 意图拒绝 > 意图允许 > 意图需确认 > 系统默认**。意图可以把系统默认的「需确认」提为「允许」，也可以把「允许」压成「需确认/拒绝」，但压不动系统硬拒绝。
- 未配置的工具跟随系统默认。
- 旧 `allowed_tools` 布尔集合语义废弃，改为按工具存三态（DB 列做兼容迁移）。
- UI 文案从「工具权限（勾选免确认，未勾选需确认）」改为按工具选择三态的权限配置。

### 3.2 默认执行子 agent

- 单选，表示「该意图默认用哪个子 agent 执行」。
- 配置后，命中该意图的任务默认交给该 agent 执行；留空则沿用现有角色/执行器选择。
- 多角色编排不属于意图能力包。

### 3.3 绑定 Skill

- 勾选的 skill 在执行提示词中注入其内容（带 `[skill: 名字]` 标记）。
- 作为快速收窄：配置了绑定 skill 时，该意图执行时的 skill 集合收窄为已勾选项，不把全量 skill 交给大模型；未配置则沿用默认行为。
- 拼装顺序：角色系统提示 → 意图提示词附录 → 绑定 Skill（按绑定顺序）→ 任务指令。
- Skill 是指令，不是权限：不能给工具授权，工具仍受系统权限与三态策略约束。
- 缺失的 skill / MCP 跳过并告警，不阻断执行。

### 3.4 通用收窄规则

- 不填 = 不额外收窄；填了 = 只能收得更窄。
- 叠加：会话与安全上限 ∩ 角色工具集 ∩ 意图能力包；安全策略最后执行。
- 能力包之外不引入 memory、prompt fragments、token budget、workflow 等未消费配置。

## 4. 解析契约

- 新增统一 resolver：输入（会话上下文、角色、`intent_id`），输出 `ResolvedIntent`（解析后的工具三态、skills、MCP、附录、执行 agent、模型、轮数上限）。
- DAG、todo、子代理及后续落点共用同一个 resolver，不允许各自拼装。
- `intent_id` 不存在 / 意图禁用时：按未命中处理并记录告警，不阻断。
- 资源缺失（skill / MCP / agent）跳过并告警。
- 命中的意图 id 与解析后的快照写入任务状态 / `turn_logs.intent_json`，便于追溯。
- 子代理 brief 中的 `source_intent_id` 真正参与解析。

## 5. 识别面与提示词

- 候选意图提示词包含：`id`、`name`、`description`、`examples`（当前 examples 已保存但未进入提示词，需补上）。
- `task_appendix` / 提示词附录不再注入候选清单（当前被注入到每条候选意图，位置错误），只在命中后注入执行提示词。
- 手动指定意图（后续）视为携带标签的落点，走同一 resolver。

## 6. 字段去留

**保留并接入能力包**：

- `name`、`description`、`examples`、`enabled`、`sort_order`
- 旧 `allowed_tools` → 工具三态权限
- 旧 `skills`、`mcp_servers` → 绑定 Skill / MCP
- 旧 `system_prompt_appendix` → 提示词附录
- 旧 `role_config` / `preferred_roles` → 默认执行子 agent（单选）
- 旧 `model_override` / `model_id` → 模型覆盖
- 旧 `budget_cap` / `max_iterations` → 轮数上限

**下线或移除**：

- `path`、`confidence_threshold`、`fallback_intent`、`auto_escalate`
- `workflow`（见 §9）
- `default_agent`、`scope`（只存不用）
- `llm/intent` 路由、分类、探测、指标代码栈
- `config.intent` 中无调用方的路由开关（`per_turn_routing`、`orchestrate`、`route_timeout_ms`、embedding/rerank/probe 等）
- 未消费的 memory / prompt fragments / token budget 配置

## 7. 现有问题修复

- `allowed_tools` 空列表语义矛盾（文档说「无工具」，`from_allowed_tools` 把空当「不限制」、`validate` 拒绝 deep+empty）→ 随三态改造删除旧语义。
- `delete_intent` / 删除领域不清理 `resource_scopes` → 补上级联清理。
- 导入/导出只处理 `intents` 行，skills 与 MCP 绑定会漏掉 → 一并导出导入。
- `turn_logs.intent_json` 的 `tasks` 永远为空、`parse_turn_intents`/`TurnTaskEntry` 基本未用 → 补写入或清理。
- `session.rs` 中 `skill_appendix: None` 写死、`render_skill_appendix` 无生产调用方 → 接入 resolver。
- 编辑器「仅存储字段」提示与过时的 workflow 文案 → 随字段清理移除。

## 8. 界面与功能

- 意图编辑器拆成「识别」与「能力包」两区：
  - 识别：名称、描述、示例、启用、排序。
  - 能力包：工具三态权限表、绑定 Skill、MCP 服务器、提示词附录、默认执行子 agent（单选）、模型覆盖、轮数上限。
- 列表卡片展示绑定摘要；悬空绑定（引用的 skill/MCP/agent 不存在）给出提示。
- 可选「有效配置预览」：展示会话默认 × 角色 × 意图包叠加后的最终结果。
- 任务面板显示意图名称而非原始 `intent_id`。
- turn log 记录每个任务命中的意图与解析后的快照。

## 9. 待定

- **工作流**：暂时搁置。`workflow` 字段从意图中移除；「agent 配工作流」的语义（agent 固定按工作流执行 / agent 可调用工作流 / 工作流里调 agent）以及是否引入 Duroxide 等框架，另起一轮设计，不混入本轮。

## 10. 验证方式

- 单元测试覆盖 resolver 的叠加优先级（系统硬拒绝 > 意图拒绝 > 意图允许 > 意图需确认 > 系统默认）。
- 单元测试覆盖未配置 = 跟随系统默认、资源缺失告警跳过、意图禁用/不存在降级。
- DAG、todo、子代理三条执行路径均走同一 resolver 的集成测试。
- 导入导出往返测试（含 skills/MCP 绑定）。
- 删除意图/领域后 `resource_scopes` 无孤儿行测试。
- 前端类型检查与意图编辑器交互验证。
