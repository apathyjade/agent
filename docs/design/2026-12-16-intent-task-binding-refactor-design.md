# 意图模块重构：会话持有领域 + 单段产出 + 每任务 1:1 绑意图

> 已被 `docs/design/2026-12-19-intent-capability-package-design.md` 取代（superseded）。

> 状态：待批准
> 日期：2026-12-16
> 关联：`docs/design/2026-12-05-intent-tool-binding-design.md`、`docs/design/intent-decomposition-baseline.md`

## 1. 背景与问题

现状里"意图"一词被用在两个层面，核对代码后结论如下：

- **意图模块（持久目录）**：`Domain ⊃ Intent(IntentRecord)`，存 DB。领域是路由第一层分类，意图是领域内的处理路径，同时携带执行配置（`allowed_tools`、`role_config`、`system_prompt_appendix`、`workflow`、`model_id`）。（`core/db/models.rs:330-435`）
- **"确认意图"（每轮拆解）**：每轮从**当前会话所绑领域**的启用意图中选出 0..N 个。领域经 `prior_domain` 传入（`api/session.rs:2137`），`router.rs:419` 的 `select_candidates` 按领域过滤。（`llm/intent/router.rs:400-436`）
- `DecomposedIntent.intent` 是 `IntentResult`，即 `IntentRecord` 那一行的投影（`llm/intent/mod.rs:59`）。**"确认意图"是意图目录在某一轮上的窄视图，不是另一套东西。**

已核实的三个事实，决定改动边界：

1. **会话级意图绑定不存在**：`sessions` 只存 `intent_domain_id` / `intent_domain_mode`（`models.rs:83-91`），意图只按轮落 `session_turn_logs.intent_json`（`models.rs:544`）、按步落 `PlanStep.intent_id`。所以"会话只选领域、每轮给任务绑意图"是**要维持的既有形态**，无需删除会话意图字段。
2. **任务↔意图已是 1:1**：`assemble_plan` 对每个拆解意图生成一个 step（fast 一步；deep 再调 LLM 展开多步）。（`api/intent_plan.rs:81-198`、`orchestrator/plan_types.rs:388-407`）
3. **能力收窄机制已在位，skills 是唯一缺口**：`IntentScopeV1` 已含 tools（含 `mcp_servers`）/prompts/memory/budget，`skills` 是显式占位（`llm/intent/scope.rs:81-95`）；按意图的 scope 持久化在 `resource_scopes`（`owner_kind=intent`，`core/db/scope_repo.rs`）。skills 收窄「尚未实现」。

用户诉求两条已定：(1) 走**单段产出**，模型一次给出带意图标签的任务清单；(2) 意图绑 skill/mcp/工具，执行时按任务标签下发。二者叠加后的目标形态见 §4。

## 2. 目标 / 非目标

### 目标
- 会话只持领域（已满足，加断言固化）。
- **单段产出**：每轮一次 LLM 调用，直接产出**有序任务清单**，每个任务带**恰好一个**意图标签；替代现在「拆解意图 → assemble（含 deep 二次 LLM）」两段。
- 命中的每个任务 1:1 绑定一个意图，执行时按 `intent_id` 解析 `tools / mcp_servers / skills / 模型 / 提示 / 预算` 并下发。
- skill / mcp / 工具权限统一收口到 `IntentScopeV1`（`resource_scopes`），`intents.allowed_tools` 退为只读回落。

### 非目标
- 不做多意图合并（一个任务挂多个标签 + 归并规则）。
- 不做跨领域意图。
- 不做 skill 的自动推断/匹配（由用户在意图编辑器手动绑定）。

## 3. 现状数据流（证据）

```
session.intent_domain_id ──(prior_domain)──► router.select_candidates 按领域过滤
        │                                              │
        │                              decompose（1 次 LLM，classifier.rs:100/539）
        │                                              │
        │                                  Decomposition { intents[0..N] }
        │                                              │
        ▼                                  assemble_plan（intent_plan.rs:81）
   [领域锁定]                      每 intent → step；deep 再调 DeepExpander(intent_plan.rs:31)
                                                       │
                                       PlanStep { intent_id(单值), scope(快照) }
                                                       │
                                              执行器按 step 解析能力 → LLM 调用
```

- 会话：`Session.intent_domain_id / intent_domain_mode`（`models.rs:83-91`），`pinned` 锁定；旧 `auto` 归一为 `pinned`（`models.rs:139-144`）。
- 每轮：`session.rs:2106 decompose_with_session_traced` → `router.rs:419 select_candidates` → `decompose_traced`。
- 计划：`intent_plan.rs:81 assemble_plan`，`allowed_tools = session_tools ∩ intent.enabled_tools ∩ resolved.tools`（`:90-100`）。
- 步骤：`PlanStep.intent_id: Option<String>`、`PlanStep.scope: Option<IntentScopeV1>`（`plan_types.rs:388-401`）。
- scope：`IntentScopeV1 { tools: ToolScope{mode,selectors,mcp_servers,on_demand_mcp}, prompts, memory, budget, skills: Option<Value>(占位) }`（`scope.rs:31-95`）。
- 持久化：`resource_scopes(owner_kind, owner_id, scope_json)`，owner 可为 `intent`/`domain`/`session`（`scope_repo.rs`）。
- 工具下发：`agent/fast_loop.rs:284+`、`planner.rs:454 filter_allowed_tools`。
- skills：外部 `skills` CLI 安装的 SKILL.md，`InstalledSkill{id,name}`（`features/skills/list.rs:41`）、`SkillsService::list_installed`（`features/skills/mod.rs:115`），scope 分 `global`/`project`。

## 4. 方案（已选）

### 4.1 概念模型（钉死三层）

```
Domain 领域     ← 会话级，pin + 锁定；"确认意图"的范围边界
  └ Intent 意图  ← 一行两用：动作标签 + 能力包（tools/mcp/skills/模型/提示/预算）
       └ Task 任务 step ← 模型单段产出的一条任务，1:1 带一个意图标签
```

### 4.2 四块改动

**(1) 单段产出——合并 decompose 与 assemble 的 LLM 部分**

- 新契约：本轮一次 LLM 调用，输出「有序任务清单」`tasks: [{ intent_id, instruction }]`（`intent_id` 取自本会话领域候选，服务端二次校验；`confidence` 可选保留供展示）。每个任务 1:1 一个 `intent_id`。
- `classifier.rs` 的 `build_decompose_prompt`/`decompose_traced` 改为产出任务清单（而非"意图列表 + 事后装配"）；`Decomposition` 语义从"命中的意图"变为"待执行的任务"（空 `tasks` = 零意图/纯聊天，仍走兜底）。
- `assemble_plan` 退化为**确定性物化**：对每条 task，取 `IntentRecord` + `resource_scopes(intent)`，构造 `PlanStep{ intent_id, scope 快照, model_id, prompt_appendix }`。**不再有 LLM**。
- `DeepExpander`（`intent_plan.rs:31`）在默认路径**移除**：任务粒度由模型在单段产出里决定，无需二次展开；保留 trait 仅作过渡/回退开关（默认关）。

**(2) skills 轴类型化**

- `IntentScopeV1.skills: Option<serde_json::Value>` → `Option<SkillScope>`，`SkillScope { mode: ScopeMode, selectors: Vec<String> }`。
- `selectors` = **已安装 skill 的 id/名**（来源 `features/skills` 的 `list_installed`）。执行时「id → 已装 skill → 读 SKILL.md → 注入本次任务提示词」。
- 语义同 tools：**可见性收窄，非权限；安全策略最后执行，scope 不可放宽**。
- 已定策略：① 意图只允许绑定**已安装** skill（不能填任意路径/内联文本）；② 绑定后 skill 被卸载，执行时**跳过并告警**，不阻断任务。

**(3) 单一绑定面**

- 意图的 tools / mcp_servers / skills / 提示 / 预算全部落在 `resource_scopes(owner=intent, owner_id=<intent id>)` 的 `IntentScopeV1`。
- `intents.allowed_tools` 保留只读回落（`IntentScopeV1::from_allowed_tools` 已有，`scope.rs:127`）；新写入只走 scope（呼应归档任务 `intent-config-convergence`）。

**(4) 执行契约**

执行 step 前解析 `resolve_capabilities(step.intent_id)`：
- `allowed_tools` = 会话白名单 ∩ intent tools ∩ resolved scope（沿用现有求交）
- `mcp_servers` = `ToolScope.mcp_servers`
- `skills` = `SkillScope` 命中的 SKILL.md，注入本次任务提示词
- `model_id` / `prompt_appendix` / `budget` = intent 配置

### 4.3 备选与取舍

- **多意图合并（一对多 + 归并规则）**：否决——一次 LLM 调用只能有一个模型，必须定义"谁赢"；跨动作任务由单段产出直接拆成多条任务更干净。
- **拆两层（动作标签 ≠ 能力包）**：否决——现有种子意图（plan/implement/review/debug/test/lookup/execute）已是"动作即能力载体"，再拆层为当前不存在的需求付成本。
- **保留两段（decompose→assemble）**：曾为默认，用户改选单段。取舍：单段省一次 LLM、模型自己决定任务粒度、更贴合最初表述；代价是改动面更大（评测集、`intent_json` 落库、确认卡、`PlanStep` 物化都要动），且计划质量更依赖拆解模型（原 deep 展开的对冲被移除）。

## 5. 改动面（按 crate）

- `llm`：`classifier.rs` 提示词与解析改为任务清单契约；`scope.rs` 的 `skills` 类型化为 `SkillScope`，`ResolvedScope` 纳入 skills，校验选择器须在已安装集；`router.rs` 产出结构对齐。
- `api`：`intent_plan.rs` 的 `assemble_plan` 改为确定性物化 task→step，移除默认 DeepExpander；`intent.rs` 意图编辑器 IPC 增 skills/mcp 读写；`session.rs` 的拆解落库 `intent_json` 改存任务清单；确认卡渲染对齐多任务；会话仍只写 `intent_domain_id/mode`。
- `agent`：`fast_loop` / `planner` 执行时消费 `step.scope.skills` 与 `mcp_servers`，注入 skills、纳入 mcp 服务器。
- `core`：`resource_scopes` 无建表；`IntentScopeV1` 反序列化向后兼容；`intents.allowed_tools` 不删列。
- `desktop/frontend`：意图编辑页增"技能 / MCP 服务器 / 工具"多选绑定区；确认卡展示"任务 → 意图"清单。
- 测试：`intent_decomposition_eval` 夹具从"意图集合"扩为"任务清单 + 每任务意图"，保留 set/ordered 指标；新增单段产出契约测试、skills 下发断言。

## 6. 数据与迁移

- `resource_scopes` 表已存在，无需建表；skills 写入新的 `IntentScopeV1` JSON。
- `IntentScopeV1.skills` 从占位 `Value` 类型化为 `SkillScope`：`#[serde(default)]`，旧 `None`/未知形状反序列化为 `None`，向后兼容。
- `intents.allowed_tools` 保留，读时经 `from_allowed_tools` 回落；不删列、不破坏迁移。
- `session_turn_logs.intent_json` 内容从"意图数组"过渡为"任务清单数组"；旧行按历史格式容错读取。
- 无 `sessions` 结构变更。

## 7. 执行契约（伪代码）

```text
on_turn(message):
    candidates = select_candidates(session.intent_domain_id)
    tasks = llm_plan(message, candidates)          # 单段产出，每任务 1 个 intent_id
    plan  = materialize(tasks)                      # 确定性：task → PlanStep(+scope 快照)

on_step_execute(step):
    scope  = load_intent_scope(step.intent_id)      # resource_scopes(owner=intent)
    tools  = intersect(session_tools, scope.tools.selectors, resolved.tools)
    mcp    = scope.tools.mcp_servers
    skills = resolve_skills(scope.skills, installed)  # SKILL.md 注入提示词
    model  = scope/step model_override ?: session.model
    run_llm(tools, mcp, skills, model, step.prompt_appendix, scope.budget)
```

## 8. 验收标准

1. 会话仅存 `intent_domain_id` / `intent_domain_mode`；测试断言无其它会话级意图字段。
2. **单段产出**：一轮只调一次 LLM，直接得到有序任务清单；无 deep 二次 LLM 展开（默认路径）。
3. 每条任务恰有一个 `intent_id`（1:1），服务端校验 id ∈ 本会话领域候选；零任务仍走普通聊天兜底。
4. 物化后每个 `step.scope` 快照含 tools/mcp/skills；执行时 LLM 调用的工具白名单、MCP、skills 注入、模型均来自身 `intent_id` 绑定（trace 可断言）。
5. scope 只收窄不可放宽；安全策略最后执行、不可被 scope 绕过。
6. skills：只允许绑已安装 skill；卸载后执行跳过并告警、不阻断。
7. `intent_decomposition_eval` 适配任务清单后，set/ordered 指标不回归。

## 9. 遗留 / 后续

- 跨领域意图合并。
- `allowed_tools` → scope 的彻底收敛（去列）与历史数据迁移。
- skill 与意图的自动匹配（当前仅手动绑定）。
- 单段产出质量若不足，评估是否引入"计划自检"而非回退 deep 二次展开。
