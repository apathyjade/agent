---
status: approved
date: 2026-12-04
---
# 意图每轮识别与多轮澄清 — PRD

## 1. 概述

把意图从「会话首条定终身」改为「每条用户消息都识别」：一条消息可以拆出多个意图；意图不是执行门，而是给后续计划提供**组装材料**（工具、提示词、工作流等）；信息不足时最多进行 3 轮澄清；所有任务计划**先预览、后执行**。

架构上采用**「发送即落库，追问 / 预览作为回合产物」**：用户消息在发送时立即落库，路由结果决定本回合产出聊天回复、澄清追问还是计划预览；不再使用发送前的临时拆解。

## 2. 背景与问题

| 现状 | 问题 | 代码位置 |
|------|------|----------|
| 首条消息拆解后写入 `active_plan_id`，后续消息直接复用 | 会话中途意图变化不会被重新识别 | `frontend/src/store/sessionSlice.ts:440`、`crates/api/src/session.rs:1234` |
| 零意图也会落一条 0 步计划并缓存 | 第一句「你好」会让整段对话永久跳过意图识别 | `crates/api/src/intent_plan.rs:426-431` |
| 缓存意图强制走 Fast 路径 | 深度路径只在首轮可能出现 | `crates/api/src/session.rs:1187-1192` |
| 领域是硬过滤，未绑定领域直接零意图 | 新建会话若没有活跃领域，意图能力完全不可用 | `crates/llm/src/intent/router.rs:516-545` |
| `chat` / `clarify` 两个内置意图被排除出候选 | 模型无法显式表达「这是闲聊」或「需要澄清」，只能返回空数组 | `crates/llm/src/intent/router.rs:22-24` |
| 意图记录已有 `allowed_tools` / `system_prompt_appendix` / `workflow`，但计划只取工具白名单 | 意图没有真正成为「能力包」 | `crates/api/src/intent_plan.rs:76-96` |
| 发送前拆解不落用户消息 | 多轮澄清时原消息与追问顺序无法自然落库 | `crates/api/src/intent_plan.rs:695` |
| 路由不可用只记 trace，用户无感 | 用户不知道意图识别失败 | `crates/api/src/session.rs:933` |

## 3. 目标与非目标

### 3.1 目标

- 每条用户消息都经过一次意图识别，不再使用会话级意图缓存。
- 一条消息可以识别出 0 个、1 个或多个意图。
- 信息不足时由系统追问，最多 3 轮；用户可随时说「直接做 / 就这样」提前结束。
- 意图作为能力包参与计划组装：每个意图各自展开执行步骤，步骤携带该意图的工具与提示词。
- 所有任务计划先预览、用户确认后再执行。
- 意图识别不可用时明确告知用户，不缓存结果，下一条消息可重试。
- 延迟策略：**先路由、后输出**；`chat` 流式回复，`task` 以计划预览为首个输出；路由 p95 ≤ 3s，超时按普通聊天降级。

### 3.2 非目标（V1 不做）

- **skills 维度**：本轮只做 tools / prompt / memory / workflow，skills 列为待定。
- 自动执行：不存在「不预览直接跑」的路径。
- 跨领域多意图：V1 只处理会话绑定的单个领域。
- 重做意图管理页面与 CRUD。
- 跨会话记忆意图或用户偏好。
- 多意图并行执行：V1 顺序执行；V1 不做执行回滚。

## 4. 核心概念

### 4.1 意图 = 能力包

一个意图（`IntentRecord`）本身已经携带组装材料：

- `allowed_tools`：该意图允许的工具集合。
- `system_prompt_appendix`：该意图附加的系统提示词。
- `workflow`：`chat` / `clarify` / `tool_execute` 等工作流类型。
- `path`：`fast` / `deep`。
- `model_id` / `max_iterations`：该意图的模型与迭代上限。
- `scope`：**遗留字符串字段**，不等同于运行时作用域。
- `IntentScopeV1`（`crates/llm/src/intent/scope.rs:80`）：运行时作用域，包含 `ToolScope` / `PromptScope` / `MemoryScope` / `ScopeBudget`。

计划步骤（`PlanStep`）已经带 `intent_id` / `confidence` / `uncertain`（`crates/agent/src/orchestrator/plan_types.rs`）。本轮让每个步骤携带完整能力包（`IntentScopeV1` 序列化）。

### 4.2 发送即落库（turn-scoped）

- 用户消息在发送时由 `load_turn_inputs` 落库（`crates/api/src/session.rs:1109-1134`），路由属于该回合。
- 意图结果不写回会话级缓存；`active_plan_id` 只表示「用户已确认、正在执行的计划」。
- 追问与回答都作为普通消息落库，历史自然连续。

### 4.3 澄清会话（clarification）

多轮追问可能跨多条用户消息。用 `clarification_id` 把「问题 → 回答 → 再问」串起来，记录轮次、原消息与已收集信息；`sessions.pending_clarification_id` 指向未完成的澄清。

### 4.4 四类结果

| 结果 | 触发 | 行为 |
|------|------|------|
| `chat` | 模型显式判定为闲聊 | 普通对话，无计划、无工具、不追问 |
| `clarify` | 信息不足 / 指代不明 / 低置信 | 正常回复 + 1 个追问，`round += 1` |
| `task` | 1 个或多个达标的工程意图 | 按意图组装计划 → 预览 → 等待确认 |
| `unavailable` | 超时、调用失败、无可用候选 | 普通聊天 + 提示，不落计划、不缓存 |

**术语约定**：「0 意图」特指模型返回空数组；`chat` 是模型显式命中的闲聊意图，两者不等价。

### 4.5 置信度与优先级

- `confident(intent) = !intent.uncertain && intent.confidence >= intent.confidence_threshold`。
  `uncertain` 已在 `router.rs:454` 按 `confidence < confidence_threshold` 计算。
- 优先级：**有 confident `task` → `task`**；否则有 `clarify` 或全部 `task` 低置信 → `clarify`；否则 `chat`；空数组 → `chat` + 软追问。
- `chat` / `clarify` 与 `task` 同时出现时，**`task` 优先**，不采用「取最高置信」。
- 多意图聚合置信度取所有入选意图的 `min`，与现有 `evidence.llm_confidence` 一致。

## 5. 回合时序

### 5.1 发送与分支

1. 用户发送消息 → `load_turn_inputs` 落用户消息，创建 `turn_id`。
2. `prepare_turn` 执行路由（如有 `pending_clarification_id`，带上澄清上下文）。
3. 按 `TurnIntentOutcome` 分支：
   - `Chat`：流式生成回复，回合结束。
   - `Clarify`：生成 1 个追问 → 落 assistant 消息 → 创建 / 更新 `clarification_sessions` → 回合结束。
   - `Task`：按意图组装 pending 计划 → 落库 → emit 预览 → **不执行**，回合结束。
   - `Unavailable`：普通回复 + 提示，回合结束，不缓存。

### 5.2 确认与执行

- 预览确认：前端调用 `intent_plan.execute_plan(plan_id)`；后端校验计划属于当前会话且仍为 pending，写入 `active_plan_id` 后执行。
- 取消：`intent_plan.cancel_plan(plan_id)`，不写 `active_plan_id`。
- 编辑：预览阶段可调用 `update_plan_step` / `remove_plan_step`，执行开始后不可编辑。
- **不再使用 `send_message(..., plan_id)` 触发执行**，避免重复落用户消息。

### 5.3 旧入口处理

- `intent_plan.decompose_message` 停用，或降级为只读预览（不落库、不建计划），保证只有一条路由路径。
- 迁移期如需兼容旧前端，由配置开关控制。

## 6. 用户流程

### 6.1 明确单意图

1. 用户发消息。
2. 路由命中 1 个 confident `task` 意图。
3. 按该意图组装计划（工具 = `intent.allowed_tools ∩ 会话工具白名单`）。
4. 展示计划预览。
5. 用户确认 → `execute_plan` → 执行 → 结果回写。

### 6.2 闲聊（显式 `chat`）

1. 模型命中 `chat`。
2. 正常回复，不追问、不落计划、不进入澄清。

### 6.3 0 意图（空数组）

1. 模型返回空数组。
2. 正常回复 + 1 个软追问（「你是想让我做 X 吗？」）。
3. 该软追问计入 `round`（`round += 1`）。
4. 用户回答后重新路由；仍为空则继续普通对话，直到轮次用尽。

### 6.4 需要澄清

1. 模型返回 `clarify`，或全部 `task` 低置信。
2. 正常回复 + 1 个针对性追问，`round += 1`。
3. 用户回答后重新路由。
4. 满足任一条件停止追问：
   - 出现 confident `task` 意图；
   - `round >= 3`；
   - 用户明确说「直接做 / 就这样 / 按你说的」。
5. 停止后按当前最高置信意图组装预览；若仍无可用意图，普通对话并提示可手动指定领域/意图。

### 6.5 多意图

1. 路由返回 ≥2 个 `task` 意图。
2. 每个意图各自展开子计划，步骤携带自己的工具与提示词。
3. 合并为一个带顺序的预览。
4. 用户确认后顺序执行。

### 6.6 路由不可用

1. 超时、调用失败或无可用候选 → `Unavailable`。
2. 不落计划、不写 `active_plan_id`。
3. 本条消息按普通聊天处理，并提示「意图识别暂时不可用」。
4. 下一条消息重新尝试。

### 6.7 打断 / 切换话题

- 澄清过程中，若新消息命中 confident 的非 `clarify` 任务，视为话题切换：放弃旧澄清、`round` 重置为 0。
- 澄清过程中，若新消息是普通回答，继续当前澄清。
- 正在生成追问时再次发送 → 返回 `Busy`（沿用 `turn_logs` 互斥，`session.rs:499-503`）。
- 预览阶段可编辑、删除步骤或取消；取消不执行、不写 `active_plan_id`。

## 7. 状态机

```
Routing
  ├─ chat            → Chat（普通回复，结束）
  ├─ unavailable     → Chat + 提示（不落计划，结束）
  ├─ clarify / 全低置信 / 空
  │     ├─ 空 → Chat + 软追问（round = 1）
  │     └─ clarify / 全低置信 → Clarifying（round = 1）
  │           ├─ 回答 → Routing
  │           ├─ round >= 3 或「直接做」→ Resolved（取最高置信）
  │           └─ 仍无意图 → Chat（结束）
  └─ confident task(1..N) → Resolved
Resolved → Assembling → Preview
Preview
  ├─ 确认 → Executing → Done
  └─ 取消 → Cancelled
```

**轮次规则**

- `round` = 已发出的澄清问题数，初始 0；初始路由不计。
- `clarify`、全低置信、空结果软追问都 `+1`；用户回答不计数。
- `round >= max_rounds`（默认 3）后不再发新问题，直接 Resolved 或 Chat。
- 用户「直接做」立即停止；话题切换重置为 0。

**状态落库**：`clarification_sessions` 记录 `phase`、`round`、`candidates_json`、`answers_json`、`resolved_json`；进入 `Resolved` / `Chat` / `Cancelled` 后清空 `sessions.pending_clarification_id`。

## 8. 功能需求

### FR-1 每轮识别

- 每条用户消息都调用路由，不再读 `active_plan_id` 作为意图缓存。
- 路由结果绑定当前 `turn_id`。
- **验收**：会话已有 `active_plan_id` 时发新消息，仍会产生新的路由结果。

### FR-2 显式 chat / clarify

- 把 `builtin.software_dev.chat`、`builtin.software_dev.clarify` 从 `EXCLUDED_INTENT_IDS` 移出；同时作为**系统级兜底意图**注入候选，保证自定义领域也能用。
- `chat` / `clarify` 与 confident `task` 互斥；同时出现时 `task` 优先。
- **验收**：说「你好」返回 `chat`；说「帮我弄一下」返回 `clarify` 或低置信 `task`。

### FR-3 多轮澄清

- 追问由路由模型基于原消息、已问答、最近 6 条历史与候选生成。
- 最多 3 轮；confident 单意图或用户要求「直接做」提前结束。
- **验收**：连续 3 次模糊回答后不再追问；第 4 条消息直接进入组装或普通对话。

### FR-4 能力包组装

- 每个计划步骤携带其意图的 `allowed_tools`、`system_prompt_appendix`、`workflow`、`model_id`、`max_iterations`，以及 `IntentScopeV1` 作用域。
- 工具取 `intent.allowed_tools ∩ 会话工具白名单`，不放宽。
- **验收**：两个不同意图的步骤，工具集合与提示词片段不同。

### FR-5 多意图各自展开

- ≥2 个 `task` 意图时，每个意图独立展开子计划。
- 步骤保留 `intent_id` / `confidence` / `uncertain`。
- **验收**：「先看代码再改」拆成 review + implement 两步，各自工具集正确。

### FR-6 先预览后执行

- 所有 `task` 计划都返回可编辑预览，用户确认后才执行。
- 预览可编辑步骤指令、删除步骤、取消。
- **验收**：未确认前不产生任何工具调用。

### FR-7 不可用降级

- `Unavailable` 不落计划、不写 `active_plan_id`、不缓存。
- 用户可见提示；下一条消息重试。
- **验收**：模拟路由超时后，消息按聊天发送，提示出现，第二条消息重新路由。

### FR-8 `active_plan_id` 语义收紧

- 只在用户调用 `execute_plan` 确认计划后写入。
- 计划完成 / 取消 / 失败后按现有执行状态机清理。
- **验收**：普通聊天、0 意图、不可用都不写 `active_plan_id`。

### FR-9 前端交互

- 删除 `sessionSlice.ts:440` 的 `active_plan_id` 短路。
- 追问以消息气泡或卡片展示，标注「1/3」；回答后自动续轮。
- 继续复用 `IntentResolvedBadge` / `IntentUncertaintyNotice` 展示解析结果。
- **验收**：首条消息是「你好」后，第二条工程消息仍会触发识别与计划预览。

### FR-10 延迟与降级

- **先路由、后输出**；`chat` 流式回复，`task` 以预览为首个输出。
- 路由模型可单独配置为小模型；预算默认 3s。
- 超时按 `Unavailable` 降级，不投机流式。
- **验收**：路由 p95 ≤ 3s；超时后用户先看到普通回复，不被阻塞。

### FR-11 并发与恢复

- `pending_clarification_id` 作为澄清锁：普通回答续轮；confident 新任务视为切换；过期行清空重路由。
- 重启 / 页面刷新后从 `clarification_sessions` 恢复追问与轮次。
- **验收**：澄清中途重启 daemon，下一条消息仍能续上原澄清。

### FR-12 多步失败

- 默认 fail-fast：失败步标记 `Failed`，后续步保持 `Pending`，停止执行。
- 提供 `retry / skip / cancel`；V1 不做回滚。
- **验收**：第 2 步失败后第 3 步不执行；选择 skip 后从第 3 步继续。

## 9. 数据模型

```sql
-- 澄清会话（跨消息）
CREATE TABLE clarification_sessions (
    id              TEXT PRIMARY KEY,
    session_id      TEXT NOT NULL,
    turn_id         TEXT NOT NULL,
    original_content TEXT NOT NULL,
    phase           TEXT NOT NULL,            -- routing|clarifying|resolved|cancelled
    round           INTEGER NOT NULL DEFAULT 0,
    max_rounds      INTEGER NOT NULL DEFAULT 3,
    candidates_json TEXT NOT NULL DEFAULT '[]',
    answers_json    TEXT NOT NULL DEFAULT '[]',
    resolved_json   TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE INDEX idx_clarification_session ON clarification_sessions(session_id, phase);

-- 至多一条进行中的澄清：由 clarification_repo 的 latest_pending 查询保证，
-- 不额外维护 sessions.pending_clarification_id 指针。

-- 计划步骤的能力包：随 PlanStep 一起序列化进 plan_steps.plan_json，
-- 不新增列（PlanStep 上新增 scope / prompt_appendix / workflow 三个可选字段）。
```

- 能力包与步骤同存在 `plan_json`：旧计划反序列化时三个字段为 `None`，执行期按 `intent_id` 兜底。
- 生命周期：`clarify` 时创建；每轮更新；`resolved` / `cancelled` / 会话归档时清理；过期（默认 24h）标记 `cancelled`。

## 10. 接口契约

### 10.1 回合结果枚举

```rust
pub enum TurnIntentOutcome {
    Chat,
    Clarify {
        clarification_id: String,
        question: String,
        round: u8,
        max_rounds: u8,
    },
    Task {
        plan_id: String,
        intents: Vec<DecomposedIntentPayload>,
        scope: ScopePayload,
    },
    Unavailable,
}
```

- 通过 `intent_resolved` 事件或 `send_message` 的回合结果返回；前端按枚举分发。
- `DecomposeMessageResult` 不再作为主契约；迁移期可保留兼容层。

### 10.2 RPC

| 方法 | 变化 |
|------|------|
| `session.send_message` | 落用户消息后路由；可能返回 `Chat` / `Clarify` / `Task` / `Unavailable`，`Task` 不执行 |
| `intent_plan.execute_plan` | **新增**：校验并执行已确认计划，写 `active_plan_id` |
| `intent_plan.cancel_plan` | 保留 |
| `intent_plan.update_plan_step` / `remove_plan_step` | 保留，仅预览阶段可用 |
| `intent_plan.decompose_message` | 停用或降级为只读预览 |

### 10.3 前端类型

- `api/plan.ts`：新增 `TurnIntentOutcome` 对应类型与 `executePlan`。
- `api/intent.ts`：`IntentResolvedEvent` 增加 `outcome`、`clarification` 字段。
- `sessionSlice`：删除 `active_plan_id` 短路，改为按 outcome 展示追问 / 预览。

## 11. 非功能需求

- **可观测**：每轮记录 `outcome`、`source`、`candidates`、`round`、`elapsed_ms`、`llm_calls`；trace 增加 `clarification_id`、`preview_confirmed`。
- **延迟**：路由预算默认 3s；`chat` 流式；`task` 预览优先；超时降级。
- **兼容**：旧会话已有 `active_plan_id` 时按「已确认计划」处理；新消息仍重新路由。
- **安全**：工具白名单只做交集，不放宽；预览前不执行工具；澄清上下文截断使用 `core::util::truncate_chars`。
- **配置**：`intent.per_turn_routing`（默认 `false`，灰度）、`intent.clarify_max_rounds`（默认 3）、`intent.route_timeout_ms`（默认 3000）。

## 12. 验收标准

1. **Given** 会话已有 `active_plan_id`，**When** 用户发新任务，**Then** 仍会重新识别并可能产生新计划。
2. **Given** 用户说「你好」，**When** 路由完成，**Then** 返回 `Chat`，不落计划、不追问。
3. **Given** 用户说「帮我弄一下」，**When** 路由完成，**Then** 返回 `Clarify` 或进入澄清，`round = 1`。
4. **Given** 模型返回空数组，**When** 回合结束，**Then** 普通回复 + 软追问，`round = 1`。
5. **Given** 连续 3 轮模糊回答，**When** 第 3 轮结束，**Then** 不再追问，按最高置信意图预览或转普通对话。
6. **Given** 一条消息拆出 2 个意图，**When** 组装计划，**Then** 两个步骤的工具集与提示词分别来自各自意图。
7. **Given** 计划预览未确认，**When** 用户未操作，**Then** 不产生任何工具调用。
8. **Given** 路由超时，**When** 消息发送，**Then** 按普通聊天处理并提示，第二条消息重试。
9. **Given** 普通聊天 / 0 意图 / 不可用，**When** 回合结束，**Then** `active_plan_id` 不变。
10. **Given** 澄清中途重启 daemon，**When** 用户回答，**Then** 仍能续上原澄清与轮次。

## 13. 边界与异常

- **领域未绑定**：`select_candidates` 当前直接返回 `None`（`router.rs:516-545`）。V1 保持「新建会话绑定活跃领域」；无活跃领域时返回 `Clarify` 提示选择领域，不静默闲聊。
- **领域被删除 / 意图被禁用**：降级为 `Unavailable` 或普通对话，并提示。
- **澄清中切换话题**：按 §6.7 重置。
- **澄清轮次用尽**：不再追问，按最高置信意图预览；低于阈值则普通对话。
- **计划执行中失败**：fail-fast，标记失败步骤，等用户 `retry / skip / cancel`。
- **会话 busy**：沿用 `turn_logs` 互斥（`session.rs:499-503`）。
- **迁移**：旧 0 步缓存计划在下一轮忽略并清空 `active_plan_id`；旧 `active_plan_id` 只对当前执行有效。

## 14. 待定项

- [ ] skills 维度：是否新增 `SkillScope`、如何解析外部 `SKILL.md`。
- [ ] 追问生成：路由模型直接生成，还是固定槽位模板 + 模型填充。
- [ ] 澄清回答是否消耗一轮（用户回答「不知道」是否算 round）。
- [ ] 多意图执行：严格顺序，还是无依赖步骤可并行。
- [ ] `chat` 命中时是否仍给一次软追问（当前设计：不追问）。

## 15. 影响范围

| 层 | 文件 |
|----|------|
| 路由 | `crates/llm/src/intent/router.rs`、`mod.rs`、`classifier.rs`、`scope.rs` |
| 回合 | `crates/api/src/session.rs`（`load_turn_inputs`、`prepare_turn`、`resolve_decomposition`、`turn_path`） |
| 计划 | `crates/api/src/intent_plan.rs`（`assemble_plan`、`execute_plan`、持久化） |
| 种子 | `crates/features/src/intent_management/seeds.rs`（chat / clarify） |
| 存储 | `crates/core/src/db/`（`clarification_sessions`、`plan_steps` 内的 `plan_json` 能力包） |
| 前端 | `frontend/src/store/sessionSlice.ts`、`components/session/IntentResolvedBadge.tsx`、`api/plan.ts`、`api/intent.ts` |
| 服务 | `crates/server/src/methods/intent_plan.rs`（`execute_plan`） |
| 配置 / 指标 | `crates/api/src/config.rs`、`crates/llm/src/intent/metrics.rs` |

## 16. 测试矩阵

| 类型 | 用例 |
|------|------|
| 状态机 | 轮次计数、`round >= 3` 停止、「直接做」提前结束、话题切换重置 |
| 优先级 | confident task 优先于 chat/clarify、全低置信转 clarify、空数组走 chat + 软追问 |
| 澄清 | 3 轮追问、重启恢复、并发消息、过期澄清清理 |
| 计划 | 多意图各自 bundle、预览不执行、`execute_plan` 写 `active_plan_id`、fail-fast + skip |
| 降级 | 路由超时、领域缺失、意图被禁用 |
| 迁移 | 旧 0 步计划忽略、旧 `active_plan_id` 重路由 |
| 前端 | 删除短路后的回归、追问轮次展示、预览编辑/取消 |
| Eval | 扩展 `crates/desktop/tests/intent_decomposition_eval.rs`，补 chat / clarify 用例 |

## 17. 里程碑

1. **M1 回合与路由**：发送即落库；去掉会话缓存；`chat` / `clarify` 纳入候选；`Unavailable` 不缓存。
2. **M2 澄清状态机**：`clarification_sessions` + 最多 3 轮 + 前端追问交互 + 重启恢复。
3. **M3 能力包与多意图**：步骤携带 `IntentScopeV1`；多意图各自展开；统一预览 + `execute_plan`。
4. **M4 降级与验证**：小模型预算、可观测指标、测试矩阵、灰度开关。
