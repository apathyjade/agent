---
status: approved
date: 2026-12-07
---
# 思考链增强与多 Agent 编排需求

> **文档状态（2026-12-31 标注）：历史 PRD，正文中的文件路径、行号与意图配置描述已过时，仅作背景参考。**
>
> 当前实现与替代文档：
> - 意图管理（领域、意图、能力包、`intent.*` RPC 与相关数据表）已于 2026-12-19 整体移除，能力收敛到 `agents/*.md` 的 `AgentDef`，见 `docs/design/2026-12-19-remove-intent-management-design.md` 与 `docs/agents/business.md`。
> - 会话执行路径改为显式任务模式（fast / deep / plan / dag 等），见 `docs/design/2026-12-11-session-task-modes-design.md`。
> - 回合执行与提示词以统一回合 harness、prompt registry 为准，见 `docs/prd/unified-turn-harness.md`、`docs/design/2026-12-15-session-turn-workflow.md`、`docs/design/2026-12-15-prompt-registry-design.md`。
> - 当前架构与模块位置见 `docs/architecture.md`（`crates/api/src/session/`、`crates/agent/src/fast_loop.rs` 等）。

> 范围：`crates/llm`、`crates/agent`、`crates/api`、`crates/features`、`crates/desktop/frontend`

## 1. 背景

当前会话每轮由意图路由决定走两条路径之一，两者都存在结构性缺陷：

- **Fast**：单个 `ToolLoop` 的 ReAct 循环，流式回答（`crates/api/src/session.rs:2628-2795`）。系统提示只有 session + persona + intent appendix + memory（`crates/api/src/session.rs:967-982`），没有任何显式推理脚手架。
- **Deep**：`LlmPlanner` 一次性生成 JSON 计划，`ExecutionRuntime` 顺序执行（`crates/api/src/session.rs:2964-3102`、`crates/agent/src/orchestrator/runtime.rs:210-339`）。每个 `agent_task` 步是独立重启的 `ToolLoop`（`crates/agent/src/orchestrator/runtime/executor.rs:372-458`）。

同时仓库内已有一套未接线的多 agent 编排器：7 个 worker、`Dispatcher`、`TaskGraph`、`CriticAgent` 全部注册（`crates/api/src/state.rs:991-1003`），但入口 `process_goal` 只创建一个 Thinker 节点（`crates/agent/src/orchestrator/agent.rs:378-397`），且 `orchestrate.rs` 自认是旁路（`crates/api/src/orchestrate.rs:3-4`）。

## 2. 现状问题

### 2.1 思考链

1. **步骤间无上下文传递**：`runtime.rs:308-339` 只收集步骤结果用于展示，不注入后续步骤；planner 生成计划时也看不到执行结果。多步执行实际是冻结的固定流水线。
2. **无反思 / 重规划 / 验证环节**：执行失败只返回 partial 或降级 fast（`session.rs:3068-3100`）；`review` 仅写日志统计（`session.rs:3055-3063`），不是 LLM 自评。
3. **planner 无推理脚手架**：直接要求输出 steps JSON（`crates/agent/src/orchestrator/planner.rs:442-474`）；已有的 5 步 COT 提示词（`crates/agent/src/workers/thinker.rs:14-31`）未接入聊天路径。
4. **fast 无升级机制**：zero-intent、低置信、`explain/lookup/execute/chat` 全部走 fast（`crates/features/src/intent_management/seeds.rs:436-447`）；`auto_escalate` 执行侧未消费。
5. **思考过程不可见、不可控**：前端只有 `thinking` / `deep_think` 两个 phase（`session.rs:794`、`2674`），无 reasoning 展示、无 thinking budget。

### 2.2 多 Agent

1. **编排器空转**：`process_goal` 只建一个 Thinker 节点（`agent.rs:380-396`），缺少 goal → DAG 的拆解器。
2. **调度串行**：`for node_id in ready_ids { run_node().await }`（`agent.rs:147-149`），DAG 并行潜力未利用。
3. **节点无数据流**：`TaskNode::to_sub_task` 永远传 `context: None`（`crates/agent/src/orchestrator/task_graph.rs:65-77`），边只表达依赖不传值。
4. **评审只在节点级**：Critic 使用通用 5 维标准（`crates/agent/src/critic/agent.rs:36-51`），无角色 rubric、无全局/合成评审。
5. **worker 各有一套工具语义**：Explorer/Editor/Shell 各自解析 `@@command` DSL（`workers/code_explorer.rs:1-9`、`workers/code_editor.rs:1-10`、`workers/shell.rs:1-8`），与聊天路径的 Rig `ToolRegistry` 不统一。
6. **产出无结构**：所有 worker 的 `WorkerResult.metadata` 均为 `None`（8 处），下游无法自动消费或评审。

### 2.3 意图配置

意图配置同时承担 what 与 how，与角色化 agent 冲突：

| 字段 | 现状 | 冲突 |
|------|------|------|
| `default_agent` | 意图 → 单个 worker（`seeds.rs:72-199`），执行侧未消费 | 1 个意图对 1 个 agent，与 1 目标对 N 角色冲突 |
| `enabled_tools` / `allowed_tools` | 会话与意图白名单并集取交集后整轮透传（`session.rs:2344-2361`） | 与每角色工具集冲突，Explorer 会拿到 write |
| `model_id` | 第一个意图决定整轮模型（`session.rs:2209-2240`） | 与角色 model tier 冲突 |
| `max_iterations` | 取第一个意图，整轮一个值（`session.rs:1573-1575`） | 与 per-role 轮数冲突 |
| `system_prompt_appendix` | 拼入整轮 system 提示（`session.rs:1005-1039`） | 污染角色身份提示 |
| `path` | per-intent fast/deep，任一 deep 则整轮 deep（`crates/llm/src/intent/mod.rs:343-351`） | 与 per-node 执行器选择冲突 |
| `workflow` | 仅写入 `PlanStep.workflow`（`crates/api/src/intent_plan.rs:273,304`），runtime 不读 | 与 PlanCompiler 争夺 DAG 定义权 |
| `auto_escalate` | 语义为「自主会话模式」（`mod.rs:38-40`），未消费 | 与「升级到 orchestrate」混淆 |

## 3. 目标与非目标

### 目标

- G1：让 deep 具备真正的链式推理：步骤间传递上下文、失败可重规划、结果可验证。
- G2：提供 fast / deep-single / orchestrate 三级执行路径，按任务形状升级。
- G3：把多 agent 编排器从空转变为可用：goal → DAG、并行调度、节点数据流、角色评审。
- G4：把子 agent 按职责拆分，角色由配置定义而非新类型。
- G5：收敛意图配置语义，使 intent 只描述 what/why 与资源上限。
- G6：统一工具执行内核与结构化产出契约。

### 非目标

- 不引入 agent 之间自由对话或递归 spawn。
- 不做「每个工具一个 agent」。
- 不在本期实现跨会话持久化 DAG 或分布式执行。
- 不改变现有 IPC 事件名与前端既有渲染分支（仅增量字段）。

## 4. 功能需求

### FR-1 统一工具执行内核

- FR-1.1 所有角色（worker）复用同一套 `ToolLoop + ToolRegistry`，替换各自的 `@@command` 解析。
- FR-1.2 副作用工具（write/edit/delete/move/shell）统一走现有审批闸门。
- FR-1.3 保留 `WorkerAgent` trait 与 `WorkerKind`，不改调用方签名。

### FR-2 角色体系（AgentProfile）

- FR-2.1 新增 `AgentProfile` 配置：`kinds: Vec<WorkerKind>`（主角色在首位，用于跨 Web/Memory 的 Researcher）、`system_prompt`、`tools`、`output_schema`、`concurrency`、`review_rubric`、`model_tier`、`max_rounds`。
- FR-2.2 定义 6 个主角色 + 1 个可选：

| 角色 | WorkerKind | 职责 | 工具 | 产出 metadata | 并发类 | 审批 |
|------|-----------|------|------|--------------|--------|------|
| Planner | Thinker | 拆目标、选角色、建 DAG、汇总 | 无 | `plan{steps,edges,rationale}` | 串行独占 | 否 |
| Explorer | CodeExplorer | 定位、读码、给证据 | read/grep/glob/tree | `findings[{path,line,why}]` | 并行 | 否 |
| Editor | CodeEditor | 按 plan 改文件 | read/write/edit/move/delete | `files_changed[{path,kind,summary}]` | 串行 | 是 |
| Runner | Shell | 跑测试/构建/git | shell/git | `commands[{cmd,exit,summary}]` | 串行 | 是 |
| Reviewer | Critic 升级 | 对照目标审改动 | read/grep/git diff | `verdict{decision,issues,score}` | 并行 | 否 |
| Researcher | Web（主）+ Memory（备） | 外部资料/记忆召回 | web/memory | `sources[{uri,quote}]` | 并行 | 否 |
| Integrator（可选） | Planner 兼任 | 汇总最终答案 | 无 | `final{...}` | 串行 | 否 |

- FR-2.3 角色工具集与意图上限取交集：`effective = intent.tool_ceiling ∩ profile.tools ∩ session.tool_ceiling`；`None` 表示不限制，空数组合法表示无工具。
- FR-2.4 角色 model tier 与意图 override 的优先级：节点模型 = `intent.model_override ?? profile.model_tier`。
- FR-2.5 `metadata` 使用固定 JSON schema（字段见上表），并带 `schema_version`；`context` 注入 = 上游 metadata 的 JSON + 一段文本摘要。

### FR-3 计划编译（PlanCompiler）

- FR-3.1 新增 goal → 计划编译器：输入目标、intent policy、可用工具目录；输出节点（角色 + 指令 + 工具 + tier）与依赖边。
- FR-3.2 P0 先输出 `ExecutionPlan` 兼容格式（携带 role/concurrency/context 元数据），由现有 `ExecutionRuntime` 消费；P1 再切到 `TaskGraph` + `OrchestratorAgent`，避免 P0 出现「编译器产物无运行时消费」的断层。
- FR-3.3 替换 `process_goal` 中「单 Thinker 节点」实现（`agent.rs:378-397`）。
- FR-3.4 `workflow` 收敛为 `PlanTemplate`，由 PlanCompiler 优先消费；无模板时走 LLM 生成。
- FR-3.5 计划产出必须包含 rationale，并写入 trace。

### FR-4 编排调度

- FR-4.1 ready 节点按 `concurrency` 分级调度：读角色并行，写角色串行。
- FR-4.2 节点执行时把上游 `metadata` 摘要注入 `SubTask.context`。
- FR-4.3 节点失败时，用已完成结果 + 错误触发一次重规划；仍失败才返回 partial。重规划消耗计入 FR-4.4 预算。
- FR-4.4 全局预算：节点数 ≤ 5、critic 轮 ≤ 2、总 LLM 调用上限可配置；超限降级为 deep-single。
- FR-4.5 并行写必须隔离：同类写角色串行，或按工作区分区。

### FR-5 思考链增强

- FR-5.1 deep-single 路径：planner 输出 `reasoning` 字段并落入 trace；reasoning 不默认回填 prompt，避免重复计费。执行步骤间传递结果摘要。
- FR-5.2 计划末尾可自动附加 verify 步骤（对照用户目标），失败触发重试或重规划。
- FR-5.3 fast 路径：低置信或长消息时注入轻量推理脚手架；连续工具失败 N 次可升级到 deep。
- FR-5.4 把 Thinker 的 5 步 COT 接入 planner，或明确废弃并删除该提示词。

### FR-6 三级路由

- FR-6.1 新增 `orchestrate` 路径；`fast` / `deep-single` / `orchestrate` 三级。
- FR-6.2 升级判据基于任务形状：子目标数、涉及文件数、是否需要探索+编辑+验证分工；不以意图 `path` 二元决定。
- FR-6.3 混合意图由 PlanCompiler 统一生成一个 DAG，不允许每个意图各生成一个子 DAG。
- FR-6.4 `intent.default_agent` 改为 `preferred_roles`，仅作提示，不直接决定执行者。
- FR-6.5 `orchestrate` 默认关闭，复用 `per_turn_routing` 的会话级开关模式灰度（`session.rs:1342-1349`）；关闭时行为不变。

### FR-7 意图配置收敛

| 字段 | 处置 |
|------|------|
| `path` | 降为 complexity hint；执行器选择归路由/PlanCompiler |
| `default_agent` | 改为 `preferred_roles: Vec<Role>` |
| `enabled_tools` | 改为 `tool_ceiling`，参与交集 |
| `workflow` | 收编为 `PlanTemplate`，由 PlanCompiler 消费，否则删除 |
| `system_prompt_appendix` | 改为 `task_appendix`，只注入节点任务上下文 |
| `model_id` | 改为 `model_override` |
| `max_iterations` | 改为 `budget_cap`，节点轮数取 `min(profile.max_rounds, cap)` |
| `auto_escalate` | 改为 `escalation_policy` |
| `confidence_threshold` / `fallback_intent` | 保留 |

- FR-7.1 字段迁移采用「先双读兼容、后切写路径」：旧字段继续可读，新字段缺失时回落到旧语义；DB/JSON 迁移单独一步并可回滚。
- FR-7.2 `tool_ceiling ∩ profile.tools` 为空时不得静默放行或静默拒绝：记录 warn 并按「无工具」执行，由 Planner 换角色或降级。
- FR-7.3 `preferred_roles` 语义为排序偏好：PlanCompiler 优先选用，但可在计划不合理时覆盖。

### FR-8 可观测性

- FR-8.1 前端可折叠展示 planner reasoning 与节点结果。
- FR-8.2 phase 增加 `planning` / `verifying`；编排展示 DAG 进度（复用现有 `OrchestrationEvent` 与 event bridge）。前端对未知 phase 必须有兜底。
- FR-8.3 降级（planner 失败、预算超限）必须给用户明确标记，不允许静默降级。

## 5. 非功能需求

- NFR-1 兼容：不破坏现有会话历史、IPC 事件与前端渲染；新增字段均可选。
- NFR-2 安全：所有写操作保持审批与工作区约束；日志不打印敏感值。
- NFR-3 成本：单轮最坏情况 LLM 调用数有硬上限；超限必须降级而非继续。
- NFR-4 可测试：PlanCompiler、调度并发、上下文注入、工具交集均需单测。
- NFR-5 规范：注释/文档用简体中文；遵循 `cargo make ci` 与 `clippy.toml`（禁 unwrap/expect）。
- NFR-6 可回滚：`orchestrate` 与字段迁移都必须能通过开关回退到当前行为。

## 6. 验收标准

- AC-1 一个跨 3 个文件的需求可被编译为 DAG：无依赖的读节点（Explorer/Researcher）并发执行；Editor → Runner 串行链；Reviewer 在 Runner 完成后执行，并与其他独立读节点并发；节点间能看到上游结论。
- AC-2 Runner 失败后触发一次重规划，最终输出包含修复结果而非直接 partial。
- AC-3 Explorer 节点的可用工具不包含 write/edit；Editor 节点包含；由 `tool_ceiling ∩ profile.tools` 保证。
- AC-4 升级判据可机械判定：子目标 ≥2、或涉及文件 ≥3、或需要 ≥2 类角色时进入 orchestrate；否则不进入。用固定样例集验证。
- AC-5 planner 失败与预算超限在前端有明确标记。
- AC-6 `cargo make ci` 通过；新增逻辑有对应单测，覆盖 PlanCompiler、工具交集、上下文注入、并发分级。

## 7. 分期

### P0（打通与修复）

- FR-1 统一工具内核
- FR-2 角色配置与工具交集
- FR-3.1-3.3 计划编译器最小版（输出 ExecutionPlan 兼容格式）
- FR-4.2 节点数据流
- FR-7 字段语义迁移（先兼容读）

### P1（质量闭环）

- FR-3.4-3.5 workflow 收编与 rationale
- FR-4.1 并行调度
- FR-4.3 失败重规划
- FR-5.1-5.2 步骤上下文与 verify
- FR-4.4 全局预算
- FR-8 可观测性

### P2（路由与体验）

- FR-6 三级路由
- FR-5.3 fast 升级阀
- FR-4.5 写隔离
- FR-5.4 COT 接入或清理

## 8. 风险

- R1 双工具体系并存期间行为漂移：必须先完成 FR-1，再做角色拆分。
- R2 并行写冲突：FR-4.5 未落地前不得开启并行写。
- R3 成本放大：N 角色 × critic 轮次；用 FR-4.4 硬预算兜底。
- R4 兼容回归：意图字段语义迁移需先读兼容，再切写路径。
- R5 `path` 语义变化影响现有路由测试与前端徽标，需要同步更新。

## 9. 开放问题

- Q1 `workflow` 模板与 LLM 生成的 DAG，谁优先？是否允许模板缺失时降级？
- Q2 Reviewer 与节点级 Critic 是否合并，还是两级评审都保留？
- Q3 fast 升级到 deep 的判据用规则还是用小模型分类器？
- Q4 角色 `model_tier` 的映射是否需要暴露给用户配置？
- Q5 多意图目标下，`confidence_threshold` 与 `fallback_intent` 是否仍参与执行路由，还是只影响展示？

## 10. 需求评审修正记录（2026-12-07）

自检发现并已修正的缺陷：

1. AC-1 原写「Explorer 与 Reviewer 并发」，但 Reviewer 依赖 Runner → 依赖 Editor → 依赖 Explorer，不可能并发；已改为「无依赖读节点并发、Editor→Runner 串行、Reviewer 在 Runner 后」。
2. P0 原让 PlanCompiler 产出 `TaskGraph`，但 P0 未接 `OrchestratorAgent`，产物无运行时消费；已改为 P0 输出 `ExecutionPlan` 兼容格式（FR-3.2）。
3. `AgentProfile.kind` 为单值，无法表达 Researcher 的 Web+Memory；已改为 `kinds: Vec<WorkerKind>`（FR-2.1）。
4. 缺字段迁移、灰度、空交集边界、metadata schema、reasoning 成本策略；已补 FR-2.5、FR-3.2、FR-6.5、FR-7.1-7.3、FR-5.1、NFR-6。
5. AC-4 原「复杂任务」不可测；已改为可机械判定的阈值。
