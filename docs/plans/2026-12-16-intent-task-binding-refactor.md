# 意图模块重构：单段产出 + 每任务 1:1 绑意图 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: 用 superpowers:subagent-driven-development（推荐）或 superpowers:executing-plans 逐任务实现。步骤用 `- [ ]` 勾选跟踪。

**Goal:** 把每轮意图识别改为「模型单段产出有序任务清单、每任务 1:1 绑一个意图」，并让每个任务执行时按其意图从 `resource_scopes` 解析并下发 skills / MCP / 工具 / 模型。

**Architecture:** 复用现有 `Domain ⊃ Intent ⊃ Step` 三层与 `IntentScopeV1` 收窄机制。`skills` 轴由占位 `Value` 类型化为 `SkillScope`；拆解 LLM 直接产出任务清单，`assemble_plan` 退化为无 LLM 的确定性物化并移除 deep 二次展开；执行器按 `step.intent_id` 解析能力下发。

**Tech Stack:** Rust（Tokio / Rig 0.46 / rusqlite）+ React 19 / TypeScript / antd 6；命令一律 `cargo make`。

**Spec:** `docs/design/2026-12-16-intent-task-binding-refactor-design.md`

## Global Constraints

- `crates/desktop/clippy.toml` 禁 `unwrap`/`expect`；CI `-D warnings`。
- 注释/文档简体中文；标识符、`log::`、错误 Display、IPC 事件名英文；`#[tauri::command]` 上方必须有 `///`。
- 禁 `as any` / `@ts-ignore` / `@ts-expect-error`；Rust 优先强类型枚举。
- 命令只用 `cargo make <task>`：`rust-check` / `rust-clippy` / `rust-test` / `rust-test-one <name>` / `ui-typecheck` / `ui-test-one <file>` / `docs-check`。
- 禁止按字节截断字符串，统一 `core::util::truncate_chars`。
- 意图能力只走 `resource_scopes(owner=intent)`；`intents.allowed_tools` 仅只读回落，不删列。
- scope 只收窄不放宽；安全策略最后执行、不可被 scope 绕过。
- 前端包管理器 pnpm；不产生 `package-lock.json`。
- AI 只做到本地 commit，禁止 `git push`。

## Review Focus

- **链路窄视图**：确认意图候选只来自当前会话 `intent_domain_id` 领域；跨领域 id 必须被服务端拒绝（不能凭模型返回就信）。
- **单段/无二次 LLM**：deep 意图不得再触发第二次 LLM；一次消息恰好一次规划 LLM（零意图除外）。用计数型 fake 断言。
- **skills 卸载悬空**：绑定 skill 被卸载后执行须跳过并告警、不阻断；不得 panic。
- **scope 不可放宽**：意图 scope 的 `Allow` 不得等于"无限制"；`Deny`/安全策略始终胜利。
- **旧数据兼容**：旧 `intent_json`（意图数组）、旧 `IntentScopeV1.skills=null`、缺 `resource_scopes` 行都必须容错读取，不得反序列化失败。

---

### Task 1: skills 轴类型化与解析

**Files:**
- Modify: `crates/llm/src/intent/scope.rs`（`IntentScopeV1.skills`、`SkillScope`、`ResourceCatalog`、`ResolvedScope`、`resolve`）
- Test: 同文件 `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub struct SkillScope { pub mode: ScopeMode, pub selectors: Vec<String> }`（`Default`，serde default）
  - `IntentScopeV1.skills: Option<SkillScope>`
  - `ResourceCatalog { ..., pub skills: Vec<String> }`（已安装 skill id 列表）
  - `ResolvedScope { ..., pub skills: Vec<String> }`
- Consumes: 现有 `ScopeMode`、`matching_ids`、`resolve` 的 allow/deny 归并逻辑。

- [ ] **Step 1: 写失败测试（scope.rs 测试模块）**

```rust
#[test]
fn skill_scope_allow_keeps_only_selected() {
    let scope = SkillScope { mode: ScopeMode::Allow, selectors: vec!["review".into()] };
    let layer = IntentScopeV1 { skills: Some(scope), ..IntentScopeV1::default() };
    let catalog = ResourceCatalog { tools: vec![], skills: vec!["review".into(), "plan".into()] };
    let out = resolve(&catalog, ScopeLayers { intents: &[&layer], ..ScopeLayers::default() });
    assert_eq!(out.skills, vec!["review".to_string()]);
}

#[test]
fn skill_scope_none_keeps_all_installed() {
    let layer = IntentScopeV1::default();
    let catalog = ResourceCatalog { tools: vec![], skills: vec!["a".into(), "b".into()] };
    let out = resolve(&catalog, ScopeLayers { intents: &[&layer], ..ScopeLayers::default() });
    assert_eq!(out.skills, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn legacy_skills_placeholder_deserializes_to_none() {
    let s: IntentScopeV1 = serde_json::from_str(r#"{"schema_version":1,"skills":null}"#).unwrap();
    assert!(s.skills.is_none());
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one skill_scope_allow_keeps_only_selected`
Expected: FAIL（`SkillScope` / `skills` 字段不存在）。

- [ ] **Step 3: 实现 `SkillScope`、改字段与 `resolve`**

在 `scope.rs`：把 `IntentScopeV1.skills: Option<serde_json::Value>` 改为 `Option<SkillScope>`；`ResourceCatalog` 加 `pub skills: Vec<String>`（`Default` 兼容旧构造处）；`ResolvedScope` 加 `pub skills: Vec<String>`；在 `resolve` 里对 `layers.intents` 的 `skills` 做与 tools 相同的 allow 并集 / deny 移除（skills 目录取 `catalog.skills`）。注释说明「skills 是可见性，非权限」。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one skill_scope`
Expected: PASS（3 条）。

- [ ] **Step 5: `cargo make rust-check` 保证其它构造点仍编译**

对 `ResourceCatalog`/`ResolvedScope` 的所有构造处补 `skills: Vec::new()` / 默认值。Expected: 通过。

- [ ] **Step 6: Commit**

```bash
git add crates/llm/src/intent/scope.rs
git commit -m "feat(intent): type skills axis and resolve it into ResolvedScope"
```

---

### Task 2: 单段产出契约（提示词 + 解析）

**Files:**
- Modify: `crates/llm/src/intent/classifier.rs`（`build_decompose_prompt`、`decompose_with_clarify_traced` 解析）
- Modify: `crates/llm/src/intent/mod.rs`（`DecomposedIntent` 文档语义改为「一条任务」；如需要新增 `PlannedTask` 别名）
- Test: `classifier.rs` 测试模块

**Interfaces:**
- Consumes: Task 1 的候选 `&[IntentRecord]`。
- Produces: `decompose_traced` 仍返回 `DecomposeOutcome::Parsed(Vec<DecomposedIntent>)`，但每项语义为「一条任务 = {intent_id, instruction}」，顺序即执行顺序。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn decompose_prompt_requests_ordered_task_list() {
    let prompt = build_decompose_prompt(&fixtures(), &catalog());
    assert!(prompt.contains("任务清单"), "提示词必须要求产出任务清单");
    assert!(prompt.contains("每个任务") && prompt.contains("一个意图"),
        "提示词必须要求每个任务恰绑一个意图");
}

#[test]
fn parse_task_list_preserves_order() {
    let reply = r#"{"tasks":[
        {"intent_id":"builtin.software_dev.plan","instruction":"出实施计划"},
        {"intent_id":"builtin.software_dev.implement","instruction":"按计划写代码"}
    ]}"#;
    let items = parse_decompose_reply(reply, &candidates()).expect("应能解析");
    assert_eq!(items[0].intent.id, "builtin.software_dev.plan");
    assert_eq!(items[1].intent.id, "builtin.software_dev.implement");
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one decompose_prompt_requests_ordered_task_list`
Expected: FAIL（提示词不含"任务清单"或 `tasks` 键）。

- [ ] **Step 3: 改提示词模板与解析**

模板 `routing.decompose`：把输出契约从"意图数组"改为"`{"tasks":[{intent_id, instruction}]}`，按执行顺序排列，每个任务恰一个意图，无匹配返回空数组"。解析：读 `tasks`（兼容旧 `intents` 键作为回落），逐项映射到 `DecomposedIntent`，服务端校验 `intent_id ∈ candidates`，越界丢弃该任务。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one parse_task_list_preserves_order`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/llm/src/intent/classifier.rs crates/llm/src/intent/mod.rs
git commit -m "feat(intent): single-pass task-list output contract"
```

---

### Task 3: 确定性物化（移除默认 deep 二次展开）

**Files:**
- Modify: `crates/api/src/intent_plan.rs`（`assemble_plan` → 物化；默认 `DeepExpander` 分支移除）
- Test: `crates/api/src/intent_plan.rs` 测试模块

**Interfaces:**
- Consumes: Task 2 的 `Decomposition.intents`（每条=任务）。
- Produces: `assemble_plan(decomposition, ctx, _expander)` 对每条任务生成恰一个 `PlanStep`（`intent_id` = 该任务意图），带 `scope` 快照；不再对 `PathSelection::Deep` 调 `expander.expand`。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn each_task_maps_to_one_step_with_single_intent() {
    let decomp = two_task_decomposition(); // plan + implement
    let plan = assemble_plan(&decomp, &ctx(), &NoopExpander).await;
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.steps[0].intent_id.as_deref(), Some("builtin.software_dev.plan"));
    assert_eq!(plan.steps[1].intent_id.as_deref(), Some("builtin.software_dev.implement"));
}

#[tokio::test]
async fn deep_intent_does_not_trigger_second_llm_expand() {
    let counter = CountingExpander::new();
    let decomp = one_deep_task_decomposition();
    let plan = assemble_plan(&decomp, &ctx(), &counter).await;
    assert_eq!(counter.calls(), 0, "单段产出下不得二次展开");
    assert_eq!(plan.steps.len(), 1);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one deep_intent_does_not_trigger_second_llm_expand`
Expected: FAIL（当前 deep 分支调用 expander）。

- [ ] **Step 3: 实现物化**

把 `assemble_plan` 的 `for item` 循环体改为：构造 `IntentPolicy` → 计算 `allowed_tools`（保持 session∩intent∩resolved 求交）→ 一律 `single_step(&policy, allowed_tools)`；删除 `PathSelection::Deep` 的 `expander.expand` 分支。`DeepExpander` 形参保留为 `_expander`（过渡期不引用），或标注 `#[allow(dead_code)]`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one intent_plan`
Expected: PASS（新测试 + 既有 assemble 测试）。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/intent_plan.rs
git commit -m "refactor(intent): deterministic task-to-step materialization, drop deep expand"
```

---

### Task 4: 执行期解析并下发 skills / MCP

**Files:**
- Modify: `crates/api/src/intent_plan.rs`（step 物化时把 `resolved.skills`/mcp 写入 `step.scope` 快照；若 `step.scope` 未含 skills，扩展写入）
- Modify: `crates/agent/src/fast_loop.rs`（`run` 接收并注入 skills、纳入 mcp servers）
- Modify: `crates/agent/src/orchestrator/planner.rs`（工具集纳入 intent mcp）
- Test: `crates/agent/src/fast_loop.rs` 测试模块 + `intent_plan.rs`

**Interfaces:**
- Consumes: Task 1 `ResolvedScope.skills`；Task 3 的 `step.scope`。
- Produces:
  - `fast_loop::run(model_id, messages, tools_enabled, allowed_tools, skills: &[String], mcp_servers: &[String])`
  - 提示词末尾注入选中 SKILL.md 内容（每 skill 一段，标题为其 id）。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn run_injects_selected_skills_into_prompt() {
    let runtime = FakeRuntime::capturing();
    run_with(runtime.clone(), &["review"], &[]).await.unwrap();
    let sent = runtime.last_prompt();
    assert!(sent.contains("[skill: review]"), "命中 skill 必须注入提示词");
}

#[tokio::test]
async fn uninstalled_skill_is_skipped_not_fatal() {
    // selectors 含未安装 "ghost"
    let res = run_with(FakeRuntime::capturing(), &["ghost"], &[]).await;
    assert!(res.is_ok(), "未安装 skill 只跳过不阻断");
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one run_injects_selected_skills_into_prompt`
Expected: FAIL（签名无 skills）。

- [ ] **Step 3: 实现注入与 mcp 纳入**

`fast_loop::run` 增参 `skills: &[String]`、`mcp_servers: &[String]`；用 `features::skills` 的安装目录把 skill id 解析为 SKILL.md 内容（缺失即 `log::warn!` 跳过），拼到 system 提示词；mcp servers 纳入可用工具集（复用现有 mcp 过滤）。`intent_plan` 物化时把 `resolved.skills` 写进 `step.scope`。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one run_injects_selected_skills_into_prompt`
Expected: PASS（两条）。

- [ ] **Step 5: Commit**

```bash
git add crates/agent/src/fast_loop.rs crates/agent/src/orchestrator/planner.rs crates/api/src/intent_plan.rs
git commit -m "feat(intent): resolve and inject intent-bound skills and mcp at execution"
```

---

### Task 5: 意图编辑器 IPC + 前端绑定 UI

**Files:**
- Modify: `crates/api/src/intent.rs`（create/update intent 增 `scope`：skills/mcp_servers/tools，写 `resource_scopes(owner=intent)`）
- Modify: `crates/server/src/methods/intent.rs`（透传字段）
- Modify: `crates/desktop/frontend/src/api/intent.ts`（`IntentInfo` 增 `skills`/`mcp_servers` 入参类型）
- Modify: `crates/desktop/frontend/src/components/management/IntentManagerPage.tsx`（三个多选区）
- Test: `crates/api/src/intent.rs`（往返）+ `IntentManagerPage.test.tsx`

**Interfaces:**
- Consumes: Task 1 `SkillScope`；skills 目录 `features::skills::SkillsService::list_installed`；mcp 配置。
- Produces: `IntentScopeInput { skills: Vec<String>, mcp_servers: Vec<String>, allowed_tools: Vec<String> }` 解析入库到 `resource_scopes`。

- [ ] **Step 1: 写失败测试（后端往返）**

```rust
#[tokio::test]
async fn update_intent_persists_skill_and_mcp_binding() {
    let state = test_state().await;
    let id = seed_intent(&state).await;
    update_intent_scope(&state, &id, vec!["review".into()], vec!["linear".into()], vec!["read".into()]).await.unwrap();
    let scope = load_intent_scope(&state, &id).await.unwrap();
    assert_eq!(scope.skills.as_ref().unwrap().selectors, vec!["review".to_string()]);
    assert_eq!(scope.tools.mcp_servers, vec!["linear".to_string()]);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one update_intent_persists_skill_and_mcp_binding`
Expected: FAIL（无该字段/IPC）。

- [ ] **Step 3: 实现后端入库**

`api/intent.rs` 的创建/更新增 `scope: IntentScopeInput`，组装 `IntentScopeV1 { tools: ToolScope{ selectors: allowed_tools, mcp_servers, ..}, skills: Some(SkillScope{mode: Allow, selectors}), .. }` 并 `db.set_scope(OWNER_INTENT, id, json, now)`。server `methods/intent.rs` 透传。

- [ ] **Step 4: 写失败前端测试并实现 UI**

`IntentManagerPage.test.tsx`：断言存在「技能 / MCP 服务器 / 工具」三个多选框，选中后提交调用含对应字段。实现：三处 `Select mode="multiple"`，数据源分别为 `list_installed`、mcp 配置、工具目录。

- [ ] **Step 5: 运行确认通过**

Run: `cargo make rust-test-one update_intent_persists_skill_and_mcp_binding` 与 `cargo make ui-test-one IntentManagerPage`
Expected: PASS。

- [ ] **Step 6: Commit**

```bash
git add crates/api/src/intent.rs crates/server/src/methods/intent.rs crates/desktop/frontend/src/api/intent.ts crates/desktop/frontend/src/components/management/IntentManagerPage.tsx
git commit -m "feat(intent): edit skills/mcp/tools bindings on intent"
```

---

### Task 6: 落库与评测夹具适配任务清单

**Files:**
- Modify: `crates/api/src/session.rs`（`intent_json` 存任务清单；容错读旧格式）
- Modify: `crates/desktop/tests/fixtures/intent_decomposition_eval.json`（标注改为任务清单）
- Modify: `crates/desktop/tests/intent_decomposition_eval.rs`（指标按任务/意图集合计算）
- Test: `crates/api/tests/turn_intent_flow.rs`

**Interfaces:**
- Consumes: Task 2 任务清单结构。
- Produces: `session_turn_logs.intent_json = {"tasks":[...],"source":...}`；旧 `{"intents":[...]}` 读取时映射为 tasks。

- [ ] **Step 1: 写失败测试（旧格式兼容 + 新格式落库）**

```rust
#[test]
fn legacy_intent_json_reads_as_tasks() {
    let legacy = r#"{"intents":[{"intent_id":"a","instruction":"x"}]}"#;
    let tasks = parse_turn_intents(legacy);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].intent_id, "a");
}

#[test]
fn new_intent_json_round_trips_tasks() {
    let v = serde_json::json!({"tasks":[{"intent_id":"a","instruction":"x"}]});
    assert_eq!(parse_turn_intents(&v.to_string()).len(), 1);
}
```

- [ ] **Step 2: 运行确认失败**

Run: `cargo make rust-test-one legacy_intent_json_reads_as_tasks`
Expected: FAIL。

- [ ] **Step 3: 实现解析与落库**

`session.rs` 落库处写 `tasks`；新增 `parse_turn_intents` 兼容 `tasks`/`intents` 两键。评测夹具把每条样本的期望从"意图集合"改为"任务清单（有序）+ 每任务意图"；harness 计算 set/ordered 时取各任务的 `intent_id` 序列。

- [ ] **Step 4: 运行确认通过**

Run: `cargo make rust-test-one parse_turn_intents` 与 `cargo make rust-test-one legacy_intent_json_reads_as_tasks`
Expected: PASS。

- [ ] **Step 5: 跑评测（本地，需模型配置）**

Run: `INTENT_ROUTING_EVAL=1 cargo make rust-test-one intent_decomposition_eval`（`-- --ignored --nocapture` 视任务定义）
Expected: set/ordered 指标不低于 2026-11-09 基线（48/49 排除 ambiguous）。

- [ ] **Step 6: Commit**

```bash
git add crates/api/src/session.rs crates/api/tests/turn_intent_flow.rs crates/desktop/tests/fixtures/intent_decomposition_eval.json crates/desktop/tests/intent_decomposition_eval.rs
git commit -m "test(intent): task-list turn log and eval fixtures"
```

---

## 合并前验证

- [x] `cargo make rust-check`
- [x] `cargo make rust-clippy`
- [x] `cargo make rust-test`
- [x] `cargo make ui-typecheck` 与 `cargo make ui-test`
- [x] `cargo make docs-check`
- [ ] （需模型，未跑）`intent_decomposition_eval` 指标不回归 → 手动跑 `INTENT_ROUTING_EVAL=1 cargo make rust-test-one intent_decomposition_eval`

## Self-Review 记录

- 覆盖 design §4.2 四块：skills 轴(Task1)、单段契约(Task2/3)、单一绑定面(Task5)、执行下发(Task4)；验收项映射到 Task1/3/4/6。
- 类型一致：`SkillScope`/`ResolvedScope.skills` 在 T1 定义，T4/T5 消费；`step.intent_id` 单值贯穿 T3。
- Review Focus 五项各有测试承接（T2 候选校验、T3 计数 expander、T4 未安装 skill、T1 deny/allow、T6 旧格式）。
