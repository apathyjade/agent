# 子代理显式意图与执行策略声明设计

> 日期：2026-12-15
> 状态：设计草案（待评审）
> 关联：[会话完整工作流程](2026-12-15-session-turn-workflow.md)、[子代理模式设计](2026-12-09-subagent-mode-design.md)、[会话任务模式设计](2026-12-11-session-task-modes-design.md)

## 1. 背景与架构意图

架构意图：**主 agent 负责意图分析，子 agent 带着明确意图执行。**

主会话承担"理解用户要什么"的职责：调用意图路由器拆解意图、决定澄清或计划、选择执行路径。被 `subagent` 工具启动的子代理不该重复这套分析，而应接收主 agent 已经明确的意图（目标、约束、产出要求），按自身 agent 定义声明的执行策略（系统提示、工具、权限、模型、轮次）直接执行。

现状与此相悖：子代理回合仍走完整意图路由，且主 agent 的"明确意图"只以一段自由文本 `prompt` 传给子代理，没有任何结构化承载或落库记录。本设计补齐三点：

1. 主 agent 通过 `subagent` 工具显式声明意图简报（brief）。
2. agent 定义（frontmatter）可声明默认执行策略，子代理回合据此合成 `ExecutionPolicy`，不再调用意图路由器。
3. 子代理会话的系统提示、模型、工具、轮次边界按 agent 定义与声明策略确定，与主会话的 persona/路由产物彻底隔离。

## 2. 现状（代码事实）

| 环节 | 现状 | 位置 |
|------|------|------|
| 子代理启动 | `subagent` 工具参数只有 `agent`、`prompt`、`task_id`，无意图字段 | `crates/agent/src/tools/subagent.rs:45-53` |
| 子代理运行 | `BackgroundRuns::run` 校验 mode 后建子会话，`tokio::spawn` 调 `session::send_message_stream(state, child_id, prompt, Some(true), None, None, None)` | `crates/api/src/subagent_runner.rs:107-237` |
| 意图分析 | `prepare_turn_with_inputs` 对所有会话无条件调用 `resolve_turn_intents`（含 LLM 拆解、scope 收窄、trace `stage=route`），无 `kind == "subagent"` 短路 | `crates/api/src/session.rs:1291-1292`、`:1811`、`:1956` |
| 澄清/计划 | 仅受 `plan_id.is_none() && per_turn_routing` 控制，不区分 `session.kind`；子代理路径 `plan_id=None` | `crates/api/src/session.rs:1313`、`:1415` |
| 策略投影 | `ExecutionPolicy::from_decomposition(&decomposition)`；下游 `intent_context_block`、`resolve_turn_model`、`resolve_allowed_tools`、`fast_reasoning_scaffold`、`allowed_subagents` 白名单全部消费它 | `crates/api/src/session.rs:1341`、`:1443-1535`、`:2572-2647` |
| 系统提示 | `create_subagent_session` 写 `system_prompt: None`，`resolve_system_prompt` 回落到 `SESSION_DEFAULT`；`AgentDef.system` 在运行时装配中未被引用 | `crates/core/src/db/session_repo.rs:33-68`、`crates/api/src/session.rs:2091-2101` |
| 工具边界 | `resolve_allowed_tools` 先做 router 意图上限并集，子会话再按 `AgentDef.tools` 做 `intersect_ceiling` 硬收窄 | `crates/api/src/session.rs:2354-2401` |
| 权限/递归 | `subagent_run_config` 用 agent `permissions` 编译 `RunPolicy`，对子会话返回 `subagent_agents=None`（禁止递归） | `crates/api/src/session.rs:2572-2647` |
| 模型与轮次 | 子会话创建时用 agent `ModelSpec`（否则继承父会话）；但回合内 `resolve_turn_model` 顺序是意图模型 → persona → 会话 → 默认；`resolve_max_iterations` 未被 `build_tool_loop` 调用（`#[allow(dead_code)]`），`build_tool_loop` 只用 harness 的 `per_segment_turns` | `crates/api/src/subagent_runner.rs:157-176`、`crates/api/src/session.rs:1480-1481`、`:2408-2427`、`:2660-2677` |
| 意图域 | `create_subagent_session` 传 `intent_domain_id: None`，建表 SQL 用 `COALESCE` 取活跃域；`load_turn_inputs` 在有消息时要求已有意图域 | `crates/core/src/db/session_repo.rs:33-68`、`crates/core/src/db/repository.rs:676-677` |
| agent 文件 | `AgentFrontmatter` 支持 `name/description/mode/model/tools/permissions/steps/hidden/color/disabled`，body 即 `system` | `crates/features/src/agents/discovery.rs:13-56` |

由此产生的实际问题：

- **重复成本与延迟**：每个子代理回合都跑一次意图路由（含 LLM rerank / scope 收窄，受 `route_timeout_ms` 约束），与"主 agent 分析、子 agent 执行"的分工不符。
- **策略越权**：路由产出的 `ExecutionPolicy` 可能带来意图模型、`preferred_roles`、`enabled_tools`、`allowed_subagents`，与 agent 定义声明的边界叠加后行为不稳定。
- **明确意图丢失**：主 agent 的意图只存在于 `prompt` 文本，无法持久化，续跑（`task_id`）时也无法保证子代理仍带着同一意图。
- **能力未接通**：`AgentDef.system`、`AgentDef.steps` 写进定义却未在子代理回合生效；主 agent 交给子代理的原始 `decomposition` 没有被显式传递。
- **事件噪音**：子代理会话也会发 `turn_intent` / `intent_resolved`、写 `understand` 日志，干扰以主会话为中心的 UI 与追踪。

## 3. 目标与非目标

### 目标

1. `session.kind == "subagent"` 的回合**完全跳过意图路由**（不调 `resolve_turn_intents`，无 `stage=route` LLM trace，无澄清/计划预览，无 `turn_intent` / `intent_resolved` 事件）。
2. 主 agent 通过 `subagent` 工具携带**结构化意图简报**（`goal` / `constraints` / `deliverable` / 可选 `source_intent_id`），子代理执行时该简报进入执行策略与提示词，并随子会话持久化。
3. `AgentDef` 增加**执行策略声明**（`execution`），与已有 `system` / `tools` / `permissions` / `model` / `steps` 一起确定子代理的确定性执行策略；子代理回合从声明 + 简报合成 `ExecutionPolicy`，下游所有消费方保持同构输入。
4. 子代理系统提示 = `AgentDef.system`；不应用 persona；模型优先 agent 定义；工具/权限/递归/轮次边界收敛到 agent 定义且只收不放。
5. 续跑语义明确：同一 `task_id` 复用子会话与已存简报，新简报覆盖旧简报。

### 非目标

- 不改变主 agent（`kind == "primary"`）的意图路由、澄清、计划预览与 `turn_intent`/`intent_resolved` 行为。
- 不改变 `subagent` 工具的异步模型（立即返回 task id、完成后 `deliver_report` 回报父会话）。
- 不在本期让子代理走 `deep` planner / `orchestrate` 路径（固定 `Fast` + `ToolLoop`）。
- 不引入"子代理调度子代理"（递归仍由 `subagent_agents=None` 禁止）。
- 不重构意图系统（路由、意图域、scope）本身。

## 4. 核心设计

### 4.1 职责边界

```
主会话（primary）
  ├─ 意图路由 / 澄清 / 计划（现有逻辑不变）
  ├─ 模型决定委派：调用 subagent 工具
  │    args: { agent, prompt, brief?, task_id? }
  │    brief: { goal, constraints[], deliverable?, source_intent_id? }
  ▼
子代理会话（kind = subagent，agent_id = X）
  ├─ 不调用意图路由器；由 (AgentDef X 的 execution 声明 + 简报) 合成 Decomposition
  ├─ 策略投影：tools ∩ def.tools、permissions → RunPolicy、model = def.model > session
  ├─ system = def.system；无 persona；无父历史（子会话自己的历史）
  ├─ path 固定 Fast；subagent_agents = None
  └─ 完成后以现有 subagent_report 机制回报父会话
```

### 4.2 主 agent → 子代理：显式意图简报 `SubagentBrief`

```rust
/// 主 agent 交给子代理的结构化意图简报。
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SubagentBrief {
    /// 一句话目标（必填；缺省时回退为 prompt 原文并记录 missing_brief）。
    pub goal: String,
    /// 执行约束（可选）。
    #[serde(default)]
    pub constraints: Vec<String>,
    /// 期望产出 / 验收标准（可选）。
    #[serde(default)]
    pub deliverable: Option<String>,
    /// 主会话中此次委派对应的意图 id（可选，仅用于追踪关联）。
    #[serde(default)]
    pub source_intent_id: Option<String>,
}
```

- `crates/agent/src/tools/subagent.rs` 的 `SubagentArgs` 增加 `#[serde(default)] pub brief: Option<SubagentBrief>`，`SubagentRequest` 同步增加 `brief: Option<SubagentBrief>`；`Subagent` 权限收窄逻辑不变。
- 工具 `description` 更新：要求主 agent 在启动子代理时尽量提供 `brief`（目标/约束/产出），`prompt` 仍是执行所需的详细任务说明。
- 校验在工具侧（schema）与运行器侧（空 `goal` 视为无效）双重执行；`brief` 缺失属于兼容路径：新建子会话时以 `prompt` 作为 `goal`，并在子会话 turn log 标记 `brief_source: "prompt_fallback"`。
- 续跑（`task_id` 存在）：请求携带新 `brief` 时覆盖会话内已存简报并记录日志；未携带时沿用已存简报；子会话不存在（例如进程重启导致 `tasks` 内存表丢失）且无 `task_id` 时按新建处理。

### 4.3 Agent 定义：默认执行策略声明

`AgentDef` 增加序列化字段（`crates/agent/src/agents_catalog/agent_def.rs`）：

```rust
/// agent 声明的默认执行策略（frontmatter `execution:`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AgentExecutionSpec {
    /// 合成意图 id；缺省为 `subagent.<agent_id>`。
    #[serde(default)]
    pub intent_id: Option<String>,
    /// 合成意图名称；缺省为 `agent_id`。
    #[serde(default)]
    pub name: Option<String>,
    /// 注入意图上下文的执行指令（缺省为 `def.description`）。
    #[serde(default)]
    pub instruction: Option<String>,
    /// 意图侧额外工具收窄（只与 `def.tools` 取交集，不能放宽）。
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// 轮次上限覆盖；缺省用 `def.steps`，再缺省用 harness 预算。
    #[serde(default)]
    pub max_iterations: Option<usize>,
}
```

- `AgentDef` 增加 `#[serde(default)] pub execution: Option<AgentExecutionSpec>`；`AgentFrontmatter`（`crates/features/src/agents/discovery.rs`）增加 `execution: Option<AgentExecutionSpec>`，`parse_agent` 透传。
- 无 `execution` 声明的存量 agent 完全兼容：由 `def.description` 合成 instruction，`intent_id = subagent.<id>`，工具/模型/轮次沿用 `def.tools` / `def.model` / `def.steps`。
- 约束：子代理执行路径固定 `Fast`，声明不提供 `deep`/`orchestrate` 开关；`execution.tools` 仅收窄不放宽（与 `def.tools` 及父会话上限求交）。

### 4.4 子代理回合短路与策略合成

入口：`prepare_turn_with_inputs`（`crates/api/src/session.rs:1264`）在读取 `per_turn_routing` 之后、`resolve_turn_intents`（`:1291`）之前按会话类型分流：

```rust
let (decomposition, origin) = if inputs.session.kind == "subagent" {
    synthesize_subagent_decomposition(state, &inputs.session, content).await?
} else {
    resolve_turn_intents(state, session_id, &inputs, content, plan_id, &turn_id).await?
};
```

`synthesize_subagent_decomposition`：

1. 从 `state.agents` 目录按 `session.agent_id` 取 `AgentDef`；缺失时失败关闭（`AppError::Execution`）。
2. 读取子会话已存 `SubagentBrief`（缺省 `goal = content`、其余为空）。
3. 构造单意图 `Decomposition`：
   - `IntentResult.id = spec.intent_id.unwrap_or("subagent.<agent_id>")`
   - `name = spec.name.unwrap_or(agent_id + 简短描述)`
   - `description = def.description`
   - `domain_id = session.intent_domain_id`（随子会话继承，见 4.6）
   - `config`：
     - `enabled_tools = def.tools ∩ spec.tools`（两者都缺省时为 `None`）
     - `model_id = def.model.model`（若声明了模型）
     - `budget_cap = spec.max_iterations.or(def.steps)`
     - `preferred_roles = []`（子代理不再二次选角色）
     - `allowed_subagents = []`（递归由运行层禁止）
     - 其余 `None` / `false`
   - `path = PathSelection::Fast`
   - `confidence = 1.0`、`uncertain = false`
   - `DecomposedIntent.instruction` = 简报的可读文本：`goal` + 逐条 `constraints` + 可选 `deliverable`
   - `Decomposition.source = DecisionSource::Fallback`（不新增枚举值，避免事件/序列化兼容问题）；`evidence` 记 `llm_calls = 0`、`elapsed_ms = 0`；`scope = None`、`scope_status = NotRequested`；`origin = IntentOrigin::Subagent`（`IntentOrigin` 新增变体，仅内部使用，不序列化）
4. 后续统一走 `ExecutionPolicy::from_decomposition(&decomposition)`，`intent_context_block`、`assemble_fast_messages`、`resolve_turn_model` 等无需分支即可拿到"意图"。

在子代理分支中同时跳过：

- `resolve_clarification_turn`（`:1314`）：即使全局 `per_turn_routing = true` 也不触发；
- `build_plan_preview`（`:1416`）与 `emit_turn_intent`（`:1325`、`:1428`）；
- `emit_intent_resolved`（由 `resolve_turn_intents` 内调用，`:1860`）：子代理不产生路由事件；
- `resolve_turn_intents` 内的 `stage=route` LLM trace 与 `route_timeout_ms` 等待；
- `turn_path` 编排分支：子代理强制 `PathSelection::Fast`（`select_path` 仅用于主会话路径；子代理分支直接设 `path = Fast` 并写日志）；
- `plan_id`：子代理不允许挂计划；`send_message_stream` 入口对 `kind == "subagent"` 且 `plan_id.is_some()` 返回错误（失败关闭）。

`turn_logs.set_intent` 仍写入（供日志/调试查看），payload 增加 `"source": "subagent"`、`"brief_source": "brief" | "prompt_fallback"`、`"agent_id"`；删除/跳过子代理的 `understand` 日志，`route` 日志写一条"子代理执行（agent X · brief/definition）"并带 `path: fast`、`zero_intent: false`。

### 4.5 系统提示、人设、模型、工具、轮次

| 维度 | 子代理回合规则 | 改动点 |
|------|----------------|--------|
| 系统提示 | 取 `AgentDef.system`（非空）否则 `SESSION_DEFAULT`；不把 `system` 固化进子会话行，回合时按 `agent_id` 实时解析（agent 文件热更新生效） | `resolve_system_prompt` 增加子代理分支，查 `state.agents`；`prepare_turn_with_inputs:1438` 调用 |
| 人设 | 子代理跳过 `resolve_persona_context`（不解析、不注入 persona 块，不用 persona 模型） | `session.rs:1440` 分支 |
| 模型 | 合成意图携带 `def.model.model` → `resolve_turn_model` 现有优先级（意图 > persona > 会话 > 默认）自动选出 agent 模型；未声明时落到会话模型（创建时已按 agent/父会话填充） | 复用 `resolve_turn_model:2464` 附近；`subagent_runner.rs:157-176` 不改语义 |
| 工具 | 子代理不走 router 的 `resolve_union_tools`；`allowed_tools = def.tools ∩ execution.tools`；`subagent` 工具仍不注入（`subagent_run_config` 返回 `None`） | `resolve_allowed_tools:2354` 增加子代理先行分支 |
| 权限 | 不变：`compile_policy(def.permissions)` 生成 `RunPolicy`（`crates/agent/src/tools/policy.rs`） | 无 |
| 轮次 | 子代理工具循环上限 = `min(harness.per_segment_turns, execution.max_iterations.or(def.steps))`；harness 总预算仍生效 | `build_tool_loop:2660` / `execute_harness_streaming:2983` 用策略 `budget_cap` 收紧 |
| 记忆/历史 | 记忆召回保持现状（可选后续收敛）；历史只取子会话自身消息，不引入父历史 | 无 |
| `fast_reasoning_scaffold` | 合成意图 `uncertain = false`；长消息仍可能触发（按现有逻辑） | 无 |

### 4.6 会话、持久化与意图域

- **新建子会话参数**：`create_subagent_session` 增加 `brief: Option<&SubagentBrief>`（或写入后调用新增的 `update_subagent_brief`）；`sessions` 表新增 nullable 列 `subagent_brief TEXT`（JSON），走 `crates/core/src/db/repository.rs` 现有 `ALTER TABLE sessions ADD COLUMN` 增量迁移模式；`Session`/`DbSession` 模型增加对应字段并同步 `session_repo.rs` 所有 SELECT/INSERT 语句。
- **意图域**：`create_subagent_session` 改为读取父会话的 `intent_domain_id` 并显式传入，不再依赖建表 SQL 的"取活跃域"兜底；`load_turn_inputs` 对 `kind == "subagent"` 跳过"必须先选意图域"的校验（子代理不参与意图路由）。
- **恢复与续跑**：`BackgroundRuns::run` 现有 `tasks` 内存表保持不变；重启后模型可用旧 `task_id` 重新启动时，`TaskSlot` 丢失会把 `task_id` 当新建任务处理（现状），本设计不新增跨重启任务表；简报以会话列为准，只要 `session_id` 可查到即可沿用。若后续需要跨重启续跑，可再按 `task_id` 列建索引。
- **计划互斥**：子代理会话不产生、不接受 `plan_id`。

### 4.7 事件与可观测性

- 子代理会话**不发送** `turn_intent`、`intent_resolved`、`plan_progress`（计划路径本就禁用）。
- 子代理回合的 turn log：
  - 不写 `understand` 拆解条目（无路由）；
  - `route`：`"子代理执行"`，payload 含 `agent_id`、`source: "subagent"`、`brief_source`、`path: "fast"`；
  - `prepare`：保留，`model_id`、`allowed_tools`、`subagent: true`、`zero_intent: false`；
  - LLM trace：`execute` stage 不变，不出现 `route` stage。
- 父会话侧回报协议不变：`subagent_report` 事件 + 持久化 assistant 消息（`deliver_report` / `deliver_now`，`crates/api/src/subagent_runner.rs:266-330`）。

### 4.8 前端与协议影响

- 子代理会话在 UI 中按 `kind == "subagent"` 识别，需确认前端不依赖子代理会话的 `turn_intent`/`intent_resolved` 渲染气泡或澄清状态（改造前检查 `crates/desktop/frontend/src` 中对这两个事件与 `agent_id`/`parent_session_id` 的处理；若存在依赖，改为仅在主会话展示）。
- `subagent` 工具 schema 新增可选 `brief`，对模型是向后兼容的新增字段；IPC 命令签名不变。

## 5. 备选方案与取舍

| 方案 | 做法 | 优点 | 缺点 | 结论 |
|------|------|------|------|------|
| A 最小短路 | `kind == "subagent"` 跳过 `resolve_turn_intents`，用 `zero_decomposition()`，其余全走 agent 定义现状 | 改动最小（约 30 行） | 无意图上下文、主 agent 意图仍丢失、`AgentDef.system`/`steps` 仍不生效、工具逻辑仍依赖零策略 | 不选 |
| B 显式合成意图 | A + 从 agent 定义描述合成单意图 `ExecutionPolicy`，注入 `AgentDef.system` | 行为统一、模型/工具/意图块复用现有管道 | 主 agent 的意图仍只是自由文本，续跑与追踪不可见 | 不选（被 C 覆盖） |
| C 完整执行策略声明（采用） | `AgentDef.execution` + `SubagentBrief` 结构化携带并落库 + 子代理回合策略合成与短路 + 系统提示/模型/工具/轮次接通 + 事件收敛 | 真正落实"主分意图、子带意图执行"；可持久化、可追溯、边界确定 | 涉及 core 迁移、agent 目录 schema、api 回合准备、工具 schema 与前端检查，需分阶段落地 | **采用** |

## 6. 兼容性、迁移与风险

- **存量数据**：`subagent_brief` 为 nullable 新列，旧子代理会话无简报时回退为 `goal = 当轮 content`；旧 agent 文件无 `execution` 时按默认策略合成。
- **agent 定义兼容**：`AgentFrontmatter` 新增可选字段，旧文件无需修改；`serde` 默认值保证反序列化兼容。
- **行为变化风险**：
  1. 子代理不再路由意图，原本依赖"路由选中角色/意图工具上限"的边界改为完全由 agent 定义决定——需确认现有内置/用户 agent 的 `tools`/`steps` 声明完整（内置种子 `crates/agent/src/agents_catalog/profile.rs` 检查）。
  2. 注入 `AgentDef.system` 改变子代理提示词，可能与 `SESSION_DEFAULT` 内的通用约束叠加过长——需检查 `AgentDef.system` 非空时的拼接顺序（system 在前，`intent_context_block` 与任务协议在后）。
  3. 模型选择改为意图（= agent 定义）优先，若 `def.model` 在配置中不可用，`resolve_turn_model` 会回落并记入 `skipped_models`（复用现有告警）。
  4. 父会话工具上限未在子会话中二次收窄（当前实现只按 agent `tools` 硬边界）。本设计在 `execution.tools` 上只收不放；若需"父允许 ∩ 子允许"的强隔离，作为后续安全加固项，不在本期扩大范围。
  5. 续跑时新简报覆盖旧简报的语义要写入日志与测试，避免模型在续跑调用中丢失上下文。
- **失败关闭**：未知/主模式 agent、缺失 `agent_id`、子会话 agent 定义缺失、子代理携带 `plan_id` 均返回错误，不静默降级到路由。

## 7. 测试与验证计划

### 单元测试（`crates/api/src/session.rs`）

- 子代理回合不调用意图路由器：构造 `kind = "subagent"` 会话与 agent 定义，断言 `prepare_turn` 产出的 `path == Fast`、turn log 无 `understand`、LLM trace 无 `route` stage、无 `turn_intent`/`intent_resolved` 事件。
- 合成策略：`AgentDef.execution` 的 `intent_id`/`instruction`/`max_iterations` 生效；`def.description` 缺省回退；`brief` 的 `goal`/`constraints`/`deliverable` 进入 `intent_context_block`。
- 工具边界：`def.tools ∩ execution.tools`（只收不放）；子代理仍得不到 `subagent` 工具；回归现有 `subagent_session_tools_narrow_to_its_agent_definition`（`session.rs:3596`、`:3651` 附近）。
- 模型解析：agent 模型优先于会话模型；persona 不参与（构造带 persona 的会话验证不注入）。
- 系统提示：`AgentDef.system` 注入子会话；空 system 回落 `SESSION_DEFAULT`；persona 块缺失。
- 轮次：`min(per_segment_turns, def.steps/execution.max_iterations)`。
- 事件：子代理不 emit `turn_intent`/`intent_resolved`，主会话行为回归不变（现有 `intent_resolved_event_*` 测试）。

### 单元/集成测试（其他 crate）

- `crates/features/src/agents/discovery.rs`：frontmatter `execution:` 解析、缺省值、非法字段错误。
- `crates/agent/src/tools/subagent.rs`：`brief` 参数 schema 校验、缺省/空 goal 处理、权限收窄不变。
- `crates/api/src/subagent_runner.rs`：新建子会话写入简报；`task_id` 续跑沿用/覆盖简报；工具调用传 `brief` 与不传 `brief` 两条路径；未知 agent / primary agent 失败关闭。
- `crates/api/tests/agents_catalog.rs`：目录加载带 `execution` 的 agent 文件并端到端跑一轮子代理。
- `crates/core`：`subagent_brief` 列迁移与读写、意图域继承（父会话 domain 复制、无活跃域仍可执行子代理）。

### 验证命令

- `cargo make rust-test-one-pkg agent-api`、`cargo make rust-test-one-pkg agent-core`、`cargo make rust-test-one-pkg agent-engine`、`cargo make rust-test-one-pkg agent-features`
- `cargo make rust-clippy`、`cargo make docs-check`（提交前）

## 8. 实施分期（建议）

1. **声明层**：`AgentExecutionSpec` + `AgentFrontmatter` 透传 + `SubagentBrief` 类型与 `subagent` 工具 schema；补解析测试。
2. **持久化层**：`sessions.subagent_brief` 迁移、`Session` 字段、`create_subagent_session` 签名与意图域继承；补 repo 测试。
3. **回合短路层**：`prepare_turn_with_inputs` 子代理分支、`synthesize_subagent_decomposition`、跳过澄清/预览/路由事件、`IntentOrigin::Subagent`；补 `session.rs` 单测。
4. **执行边界层**：`resolve_system_prompt` 子代理分支、persona/模型/工具/轮次规则、`resolve_allowed_tools` 子代理先行分支。
5. **运行器与前端**：`subagent_runner.rs` 传递/落库简报与续跑覆盖；前端确认无子代理 `turn_intent` 依赖；全量验证与文档索引更新。

## 9. 代码索引

- `crates/api/src/session.rs`：`prepare_turn_with_inputs`（:1264）、`resolve_turn_intents`（:1811）、`resolve_decomposition_traced`（:1956）、`zero_decomposition`（:2063）、`resolve_system_prompt`（:2091）、`resolve_persona_context`（:2107）、`resolve_allowed_tools`（:2354）、`resolve_max_iterations`（:2408）、`assemble_fast_messages`（:2464）、`resolve_turn_model`（:2464 附近）、`subagent_run_config`（:2572）、`build_tool_loop`（:2660）、`execute_harness_streaming`（:2983）、`emit_turn_intent`（:1143）、`emit_intent_resolved`（:3375）。
- `crates/api/src/subagent_runner.rs`：`BackgroundRuns::run`（:107-237）、构建子会话（:157-176）、`send_message_stream`（:209-218）、`deliver_report` / `deliver_now`（:266-330）。
- `crates/agent/src/tools/subagent.rs`：`SubagentRequest`（:17）、`SubagentArgs`（:45）、工具描述与参数（:106-118）。
- `crates/agent/src/agents_catalog/agent_def.rs`：`AgentDef`（:74）、`AgentCatalog`（:104）。
- `crates/features/src/agents/discovery.rs`：`AgentFrontmatter`（:13）、`parse_agent`（:36）。
- `crates/core/src/db/session_repo.rs`：`create_subagent_session`（:33）、`update_session_config`（:249）。
- `crates/core/src/db/repository.rs`：sessions 增量迁移（:596 起、:676、:710、:769）。
- `crates/llm/src/intent/mod.rs`：`IntentConfig`、`IntentResult`、`Decomposition`、`ExecutionPolicy`、`select_path`（:432）。
- `docs/design/2026-12-15-session-turn-workflow.md`：现有回合全链路（需在实现后补充子代理分支说明）。
