# 意图每轮识别与多轮澄清 Implementation Plan

> **状态：草案（未开工）**
> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把意图从「会话首条定终身」改为每回合重新识别，支持 0 意图软追问、最多 3 轮澄清、多意图各自组装能力包，并且所有任务计划先预览后执行。

**Architecture:** 用户消息在 `load_turn_inputs` 落库后立即路由；新增纯函数 `classify_outcome` 把 `Decomposition` 映射为 `IntentDecision::{Chat, Clarify, Task, Unavailable}`，再由回合层补 id/问题文本生成 `TurnIntentOutcome`。澄清跨消息状态存 `clarification_sessions` 表，`sessions.pending_clarification_id` 作锁。执行入口从 `send_message(..., plan_id)` 拆出独立的 `execute_plan(plan_id)`，`active_plan_id` 只在确认执行后写入。

**Tech Stack:** Rust（Tokio / rusqlite / serde / rig 0.46）、Tauri IPC → agent-server JSON-RPC、React 19 + TypeScript + Zustand。

**Spec:** `docs/prd/intent-per-turn-clarification.md`

## Global Constraints

- 所有命令经 `cargo make <task>`；禁止裸 `cargo` / `pnpm` / `npx`。
- 注释与文档用简体中文；标识符、字符串字面量、`log::` 消息、IPC 事件名保持英文。
- `crates/desktop/clippy.toml` 禁止 `unwrap` / `expect`；CI 以 `-D warnings` 跑 clippy。
- 禁止 `as any`、`@ts-ignore`、`@ts-expect-error`；Rust 优先强类型枚举。
- 工具白名单只做 `intent.allowed_tools ∩ 会话工具` 交集，任何路径都不放宽。
- 字符串截断只用 `core::util::truncate_chars`，禁止按字节切。
- AI 只做本地 `commit`，禁止 `git push`。
- 灰度开关默认关闭：`intent.per_turn_routing=false`，开关关闭时行为与当前版本一致。
- **与 PRD §9 的偏差**：`PlanStep` 经 `execution_plans.plan_json` 整体序列化（`crates/core/src/db/repository.rs:298-325`），因此能力包只需加 `PlanStep` 字段，**不加** `plan_steps.scope_json` 列；Task 7 同步修正 PRD 该段。

## Review Focus

- **首条消息是「你好」后发工程任务**：必须仍然识别并出预览，不能因历史计划短路。
- **澄清中途 daemon 重启**：`clarification_sessions` 未完成时，下一句话要续上原问题与轮次，而不是当新话题从 0 开始。
- **用户说「直接做」**：必须立即停止追问，按当前最高置信意图出预览；不能因为是第 1 轮就继续问。
- **同时命中 chat 和 confident task**：必须走 task，不能被「取最高置信」或 chat 抢先。
- **路由超时**：消息必须按普通聊天正常回复并提示，且不写 `active_plan_id`、不缓存结果。
- **多步执行中途失败**：后续步骤不执行，且用户能看到失败步并提供 retry/skip/cancel。

---

### Task 1: 路由候选纳入 chat / clarify（含系统级兜底）

**Files:**
- Modify: `crates/llm/src/intent/router.rs:22-24`（`EXCLUDED_INTENT_IDS`）、`:516-553`（`select_candidates` / `decompose_candidates`）
- Modify: `crates/features/src/intent_management/seeds.rs:269-312`（确认两个内置意图字段，必要时补 `workflow`）
- Test: `crates/llm/src/intent/router.rs`（`mod tests`，`:1061` 起）

**Interfaces:**
- Consumes: `IntentRecord`、`select_candidates(domain_id, ...) -> Option<Vec<IntentRecord>>`。
- Produces: `fn fallback_intents() -> Vec<IntentRecord>`（返回 `builtin.software_dev.chat` 与 `builtin.software_dev.clarify`），`select_candidates` 在有领域时把这两个追加到候选尾部（若领域本身已含同 id 则不重复）。

- [ ] **Step 1: 写失败测试**

在 `router.rs` 的 `mod tests` 里加：

```rust
#[test]
fn candidates_include_system_fallbacks_without_duplicates() {
    let candidates = select_candidates_for_test("custom.domain");
    let ids: Vec<_> = candidates.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"builtin.software_dev.chat"));
    assert!(ids.contains(&"builtin.software_dev.clarify"));
    assert_eq!(ids.iter().filter(|id| **id == "builtin.software_dev.chat").count(), 1);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one candidates_include_system_fallbacks`
Expected: FAIL（`chat` / `clarify` 不在候选里）

- [ ] **Step 3: 实现**

- 从 `EXCLUDED_INTENT_IDS` 移除这两个 id（保留常量与其它排除项）。
- 新增 `fallback_intents()`，从 seeds 常量构造或克隆内置记录。
- `select_candidates` 在领域候选后追加 fallback（按 id 去重）；领域为空时返回仅 fallback（不再返回 `None`）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one candidates_include_system_fallbacks`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/llm/src/intent/router.rs
git commit -m "feat(intent): expose chat/clarify as system-level fallback candidates"
```

---

### Task 2: 纯函数决策 + `TurnIntentOutcome` 契约

**Files:**
- Create: `crates/api/src/turn_intent.rs`
- Modify: `crates/api/src/lib.rs`（`pub mod turn_intent;`）
- Test: `crates/api/src/turn_intent.rs`（`#[cfg(test)] mod tests`）

**Interfaces:**
- Consumes: `llm::intent::Decomposition`（其单条匹配类型以 `crates/llm/src/intent/mod.rs:169-187` 的定义为准，本计划统一称 `IntentMatch`；若实际类型名不同，在 `llm` 里 `pub use` 一个别名，不要复制结构）、`crate::intent_plan::DecomposedIntentPayload`、`ScopePayload`。
- Produces:
  ```rust
  pub enum ClarifyReason { Explicit, LowConfidence, Empty, NoDomain }
  pub enum IntentDecision {
      Chat,
      Clarify { reason: ClarifyReason },
      Task { intents: Vec<IntentMatch>, confidence: f32 },
      Unavailable,
  }
  pub enum TurnIntentOutcome {
      Chat,
      Clarify { clarification_id: String, question: String, round: u8, max_rounds: u8 },
      Task { plan_id: String, intents: Vec<DecomposedIntentPayload>, scope: ScopePayload },
      Unavailable,
  }
  pub fn is_confident(m: &IntentMatch) -> bool;           // !uncertain && confidence >= threshold
  pub fn classify_outcome(d: &Decomposition) -> IntentDecision;
  pub fn aggregate_confidence(intents: &[IntentMatch]) -> f32; // 取 min
  ```

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn confident_task_beats_chat_and_clarify() {
    let d = decomposition(vec![chat(0.99), task_confident(0.7), clarify(0.95)]);
    assert!(matches!(classify_outcome(&d), IntentDecision::Task { .. }));
}

#[test]
fn all_low_confidence_task_goes_clarify() {
    let d = decomposition(vec![task_uncertain(0.1)]);
    assert!(matches!(classify_outcome(&d), IntentDecision::Clarify { reason: ClarifyReason::LowConfidence }));
}

#[test]
fn explicit_chat_alone_is_chat() {
    assert!(matches!(classify_outcome(&decomposition(vec![chat(0.9)])), IntentDecision::Chat));
}

#[test]
fn empty_decomposition_is_clarify_empty() {
    assert!(matches!(classify_outcome(&decomposition(vec![])), IntentDecision::Clarify { reason: ClarifyReason::Empty }));
}

#[test]
fn aggregate_confidence_is_min_of_selected() {
    let intents = vec![task_confident(0.9), task_confident(0.5)];
    assert!((aggregate_confidence(&intents) - 0.5).abs() < f32::EPSILON);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one confident_task_beats_chat_and_clarify`
Expected: FAIL（模块/函数不存在）

- [ ] **Step 3: 实现**

`classify_outcome` 规则（顺序即优先级）：

1. `d.unavailable == true` → `Unavailable`。
2. 存在 `intent_id` 在 `EXCLUDED` 之外且 `is_confident` 的 `task` 意图 → `Task`（保留全部 confident task，含低置信 task 仅当与 confident 同属一个组合时丢弃）。
3. 候选里显式命中 `clarify` → `Clarify { Explicit }`。
4. 有 `task` 但全不 confident → `Clarify { LowConfidence }`。
5. 显式命中 `chat` → `Chat`。
6. 空 → `Clarify { Empty }`。

`is_confident` 复用 `IntentMatch.uncertain`（`router.rs:454` 已按阈值计算），不要重算阈值。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one classify_outcome`（或逐个跑上面 5 个）
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/turn_intent.rs crates/api/src/lib.rs
git commit -m "feat(intent): add turn-scoped outcome classification"
```

---

### Task 3: 去掉会话级意图缓存

**Files:**
- Modify: `crates/api/src/session.rs:1144-1263`（`resolve_turn_intents` / `resolve_decomposition`）
- Modify: `crates/api/src/session.rs:1187-1193`（`turn_path`）
- Test: `crates/api/tests/session_send.rs`

**Interfaces:**
- Consumes: `intent_plan::decompose_message` 仅供只读预览（Task 9 后废弃主路径）。
- Produces: `resolve_turn_intents` 每次调用都执行 `decompose_message`；`turn_path(policy, origin, has_plan)` 只在 `has_plan` 时强制 `Fast`。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn new_message_reroutes_even_when_active_plan_exists() {
    let (state, dir) = test_state_with_session().await;
    set_active_plan_id(&state, &SESSION, "plan-old").await;
    let turn = prepare_turn(&state, &SESSION, "帮我看下路由逻辑", None, None, None, "turn-2", false).await.expect("turn");
    assert_ne!(turn.origin, DecompositionOrigin::Cached);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one new_message_reroutes_even_when_active_plan_exists`
Expected: FAIL（`origin == Cached`）

- [ ] **Step 3: 实现**

- 删除 `resolve_decomposition` 中「读 `active_plan_id` 命中缓存则直接返回」的分支；保留 DB 中历史计划，但不再作为路由输入。
- `turn_path`：`if has_plan { Fast } else { policy.path }`，删除 `origin == Cached` 条件（`DecompositionOrigin::Cached` 变体保留，供旧数据兼容）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one new_message_reroutes`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/session.rs crates/api/tests/session_send.rs
git commit -m "refactor(session): route intent on every turn instead of caching per session"
```

---

### Task 4: 澄清会话表与仓储

**Files:**
- Create: `crates/core/src/db/clarification_repo.rs`
- Modify: `crates/core/src/db/mod.rs`（导出）、`crates/core/src/db/repository.rs:539-557`（照现有 `pragma_table_info` 写法追加迁移）
- Test: `crates/core/src/db/clarification_repo.rs`（`#[cfg(test)]`，用 `Connection::open_in_memory()`）

**Interfaces:**
- Produces:
  ```rust
  pub struct ClarificationSession {
      pub id: String, pub session_id: String, pub turn_id: String,
      pub original_content: String, pub phase: String,
      pub round: u32, pub max_rounds: u32,
      pub candidates_json: String, pub answers_json: String,
      pub resolved_json: Option<String>,
      pub created_at: String, pub updated_at: String,
  }
  pub struct NewClarification<'a> { pub session_id: &'a str, pub turn_id: &'a str, pub original_content: &'a str, pub max_rounds: u32, pub candidates_json: &'a str }
  impl ClarificationRepo {
      pub fn create(conn: &Connection, new: NewClarification<'_>) -> Result<ClarificationSession>;
      pub fn get(conn: &Connection, id: &str) -> Result<Option<ClarificationSession>>;
      pub fn latest_pending(conn: &Connection, session_id: &str) -> Result<Option<ClarificationSession>>;
      pub fn push_round(conn: &Connection, id: &str, question: &str, answer: Option<&str>) -> Result<ClarificationSession>;
      pub fn finish(conn: &Connection, id: &str, phase: &str, resolved_json: Option<&str>) -> Result<()>;
      pub fn cancel_stale(conn: &Connection, older_than_hours: u32) -> Result<usize>;
  }
  ```

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn push_round_increments_and_persists_answer() {
    let conn = Connection::open_in_memory().expect("mem");
    Database::migrate_tables(&conn).expect("migrate");
    let c = ClarificationRepo::create(&conn, NewClarification { session_id: "s1", turn_id: "t1", original_content: "帮我弄一下", max_rounds: 3, candidates_json: "[]" }).expect("create");
    let c = ClarificationRepo::push_round(&conn, &c.id, "想改哪个模块？", Some("路由")).expect("push");
    assert_eq!(c.round, 1);
    assert!(c.answers_json.contains("路由"));
    assert_eq!(ClarificationRepo::latest_pending(&conn, "s1").expect("q").expect("some").id, c.id);
}

#[test]
fn finish_clears_pending_lookup() {
    let conn = Connection::open_in_memory().expect("mem");
    Database::migrate_tables(&conn).expect("migrate");
    let c = ClarificationRepo::create(&conn, NewClarification { session_id: "s2", turn_id: "t1", original_content: "x", max_rounds: 3, candidates_json: "[]" }).expect("create");
    ClarificationRepo::finish(&conn, &c.id, "resolved", None).expect("finish");
    assert!(ClarificationRepo::latest_pending(&conn, "s2").expect("q").is_none());
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one push_round_increments_and_persists_answer`
Expected: FAIL（表/模块不存在）

- [ ] **Step 3: 实现**

建表（`migrate_tables` 中 `CREATE TABLE IF NOT EXISTS`）：

```sql
CREATE TABLE IF NOT EXISTS clarification_sessions (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    turn_id TEXT NOT NULL,
    original_content TEXT NOT NULL,
    phase TEXT NOT NULL DEFAULT 'clarifying',
    round INTEGER NOT NULL DEFAULT 0,
    max_rounds INTEGER NOT NULL DEFAULT 3,
    candidates_json TEXT NOT NULL DEFAULT '[]',
    answers_json TEXT NOT NULL DEFAULT '[]',
    resolved_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_clarification_session ON clarification_sessions(session_id, phase);
```

`answers_json` 存 `[{ "question": "...", "answer": "..." }]`；`push_round` 追加一条并 `round = round + 1`。`latest_pending` 只查 `phase = 'clarifying'` 且按 `updated_at` 倒序取 1。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one clarification_repo`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/core/src/db/
git commit -m "feat(db): persist cross-message clarification sessions"
```

---

### Task 5: 澄清回合与轮次状态机

**Files:**
- Create: `crates/api/src/clarification.rs`
- Modify: `crates/api/src/session.rs`（`prepare_turn` 分支处，`:906-935`）
- Modify: `crates/core/src/db/repository.rs`（`sessions.pending_clarification_id` 迁移，照 `:539-544` 写法）
- Test: `crates/api/src/clarification.rs`（`#[cfg(test)]`）

**Interfaces:**
- Consumes: `ClarificationRepo`（Task 4）、`IntentDecision`（Task 2）。
- Produces:
  ```rust
  pub const DIRECT_EXECUTE_PATTERNS: [&str; 4] = ["直接做", "就这样", "按你说的", "直接开始"];
  pub enum RoundAction { Ask, Resolve }
  pub fn wants_direct_execute(content: &str) -> bool;
  pub fn is_topic_switch(previous: &ClarificationSession, decision: &IntentDecision) -> bool;
  pub fn next_round(prev_round: u32, max_rounds: u32) -> RoundAction;
  pub fn next_round_for(content: &str, prev_round: u32, max_rounds: u32) -> RoundAction; // 先判「直接做」再判轮次
  ```

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn stops_asking_at_max_rounds() {
    assert_eq!(next_round(2, 3), RoundAction::Ask);   // 第 3 次问题
    assert_eq!(next_round(3, 3), RoundAction::Resolve);
}

#[test]
fn direct_execute_overrides_rounds() {
    assert!(wants_direct_execute("别问了，直接做"));
    assert_eq!(next_round_for("直接做", 0, 3), RoundAction::Resolve);
}

#[test]
fn confident_task_switches_topic_and_resets() {
    let prev = pending_session("帮我弄一下", 1);
    let d = decomposition(vec![task_confident(0.9)]);
    assert!(is_topic_switch(&prev, &classify_outcome(&d)));
}

#[test]
fn plain_answer_is_not_topic_switch() {
    let prev = pending_session("帮我弄一下", 1);
    assert!(!is_topic_switch(&prev, &IntentDecision::Clarify { reason: ClarifyReason::LowConfidence }));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one stops_asking_at_max_rounds`
Expected: FAIL

- [ ] **Step 3: 实现**

- `prepare_turn` 改成：`load_turn_inputs` → 读 `pending_clarification_id`（有则取 `ClarificationSession`）→ 路由（带澄清上下文，Task 6）→ `classify_outcome`。
- `Clarify` 分支：`round < max_rounds` 且 `!wants_direct_execute` → 生成追问、`ClarificationRepo::push_round`、落 assistant 消息、写 `sessions.pending_clarification_id`、返回 `TurnIntentOutcome::Clarify`。
- `round >= max_rounds` 或 `wants_direct_execute` → 取最高置信 task 继续组装；仍无可用意图 → `Chat` 并 `finish(phase='cancelled')`。
- `is_topic_switch` 为真 → 旧澄清 `finish(phase='cancelled')`，清空 `pending_clarification_id`，按新消息重新从 round 0 开始。
- 任何 `Task` / `Chat` 分支结束都清空 `pending_clarification_id`。
- `clarify_stale` 在 `prepare_turn` 入口调用一次（24h）。

追问文本生成本步先用固定模板（`round == 1` 问目标，`round == 2` 问范围，`round == 3` 问验收标准），模型生成留到 Task 6 之后迭代。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one clarification::`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/clarification.rs crates/api/src/session.rs crates/core/src/db/
git commit -m "feat(intent): add 3-round clarification state machine"
```

---

### Task 6: 澄清上下文注入路由 + 追问生成

**Files:**
- Modify: `crates/llm/src/intent/mod.rs:169-187`（`RouteContext` / `Decomposition` 区域）
- Modify: `crates/llm/src/intent/classifier.rs:545` 附近（prompt 组装）
- Modify: `crates/llm/src/intent/router.rs`（`decompose` 透传）
- Test: `crates/llm/src/intent/classifier.rs`（`mod tests`）

**Interfaces:**
- Produces:
  ```rust
  pub struct ClarifyRound { pub question: String, pub answer: String }
  pub struct ClarifyContext { pub original_content: String, pub rounds: Vec<ClarifyRound>, pub round: u32 }
  // RouteContext 增加 pub clarify: Option<ClarifyContext>
  ```
- 分类 prompt 增加固定段落：原消息 + 每轮 Q&A + 候选（id/name/description/examples）；最近历史仍为 6 条，Q&A 不占该配额；整体用 `truncate_chars` 截到 3000 字符。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn prompt_includes_original_message_and_qa() {
    let ctx = RouteContext { clarify: Some(ClarifyContext {
        original_content: "帮我弄一下".into(),
        rounds: vec![ClarifyRound { question: "想改哪个模块？".into(), answer: "路由".into() }],
        round: 1,
    }), ..Default::default() };
    let prompt = build_classify_prompt(&ctx, &candidates());
    assert!(prompt.contains("帮我弄一下"));
    assert!(prompt.contains("想改哪个模块？"));
    assert!(prompt.contains("路由"));
}

#[test]
fn prompt_truncates_long_clarification_context() {
    let ctx = RouteContext { clarify: Some(ClarifyContext { original_content: "长".repeat(5000), rounds: vec![], round: 0 }), ..Default::default() };
    let prompt = build_classify_prompt(&ctx, &candidates());
    assert!(prompt.chars().count() <= 3000 + 500); // 模板余量
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one prompt_includes_original_message_and_qa`
Expected: FAIL

- [ ] **Step 3: 实现**

- `RouteContext` 加字段（`#[serde(default)]`，避免旧调用点全改）。
- `build_classify_prompt` 拼 `<clarification>` 段；`decompose` 透传。
- 追问生成：`LlmReranker` 增加 `fn clarify_question(&self, ctx: &ClarifyContext, candidates: &[IntentRecord]) -> Result<String>`，失败时回落到 Task 5 的模板。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one classifier::`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/llm/src/intent/
git commit -m "feat(intent): feed clarification history into routing prompt"
```

---

### Task 7: 能力包随计划步骤持久化

**Files:**
- Modify: `crates/agent/src/orchestrator/plan_types.rs:217-240`（`PlanStep`）
- Modify: `crates/api/src/intent_plan.rs:76-96`（`assemble_plan`）
- Modify: `docs/prd/intent-per-turn-clarification.md` §9（删掉 `plan_steps.scope_json` 的说法）
- Test: `crates/api/src/intent_plan.rs`（`mod tests`，`:1279` 附近）

**Interfaces:**
- Consumes: `llm::intent::scope::IntentScopeV1`。
- Produces: `PlanStep { ..., pub scope: Option<IntentScopeV1>, pub prompt_appendix: Option<String>, pub workflow: Option<String> }`；`scope` 参与 serde 序列化，旧计划反序列化为 `None`。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn plan_step_roundtrips_scope_through_json() {
    let step = PlanStep { scope: Some(IntentScopeV1::default()), prompt_appendix: Some("只改路由".into()), workflow: Some("tool_execute".into()), ..sample_step() };
    let json = serde_json::to_string(&step).expect("ser");
    let back: PlanStep = serde_json::from_str(&json).expect("de");
    assert_eq!(back.scope, step.scope);
    assert_eq!(back.prompt_appendix.as_deref(), Some("只改路由"));
}

#[test]
fn assemble_plan_attaches_bundle_per_intent() {
    let plan = assemble_plan(&sample_session(), &[review_intent(), implement_intent()], "x");
    assert_eq!(plan.steps[0].scope.as_ref().map(|s| s.tools.len()), Some(1));
    assert_ne!(plan.steps[0].workflow, plan.steps[1].workflow);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one plan_step_roundtrips_scope`
Expected: FAIL（字段不存在）

- [ ] **Step 3: 实现**

- `PlanStep` 加三个 `#[serde(default, skip_serializing_if = "Option::is_none")]` 字段。
- `assemble_plan` 用 `IntentScopeV1::from_record(intent)`（`crates/llm/src/intent/scope.rs` 里已有的构建入口；若无则新增）填充每步。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one plan_step_roundtrips_scope`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/agent/src/orchestrator/plan_types.rs crates/api/src/intent_plan.rs docs/prd/intent-per-turn-clarification.md
git commit -m "feat(plan): carry intent bundle on each plan step"
```

---

### Task 8: 多意图各自展开 + 工具交集

**Files:**
- Modify: `crates/api/src/intent_plan.rs:76-140`（`assemble_plan`）
- Test: `crates/api/src/intent_plan.rs`（`mod tests`）

**Interfaces:**
- Consumes: Task 7 的 `PlanStep.scope`、`IntentRecord.allowed_tools`。
- Produces: `fn intersect_tools(session_tools: &[String], intent_tools: &[String]) -> Vec<String>`（已存在于 `router.rs:125` 附近，按名复用，不新写第二份）。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn multi_intent_steps_hold_their_own_tools() {
    let plan = assemble_plan(&session_with_tools(&["read_file", "write_file", "run_cmd"]),
        &[review_intent(&["read_file"]), implement_intent(&["read_file", "write_file"])], "先看再改");
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.steps[0].scope.as_ref().expect("scope").tools, vec!["read_file"]);
    assert_eq!(plan.steps[1].scope.as_ref().expect("scope").tools, vec!["read_file", "write_file"]);
}

#[test]
fn intent_tools_never_widen_session_tools() {
    let plan = assemble_plan(&session_with_tools(&["read_file"]),
        &[implement_intent(&["read_file", "write_file"])], "改");
    assert!(!plan.steps[0].scope.as_ref().expect("scope").tools.contains(&"write_file".to_string()));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one multi_intent_steps_hold_their_own_tools`
Expected: FAIL

- [ ] **Step 3: 实现**

每个入选意图生成独立步骤（`intent_id` / `confidence` / `uncertain` 保留），步骤 `scope.tools = intersect(session_tools, intent.allowed_tools)`；`deep` 路径交 planner 时把 step 的 `prompt_appendix` 与 `workflow` 一起传下去。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one multi_intent`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/intent_plan.rs
git commit -m "feat(plan): expand one step per intent with its own tool scope"
```

---

### Task 9: `execute_plan` 独立执行入口

**Files:**
- Modify: `crates/api/src/intent_plan.rs`（新增 `pub async fn execute_plan`）
- Modify: `crates/api/src/session.rs:2239`（`execute_planned_turn` 改为接受 `plan_id` + 已组装上下文，不落用户消息）
- Modify: `crates/server/src/dispatch.rs:492`（`EXECUTION_EXECUTE_PLAN` 指向新入口）
- Modify: `crates/desktop/frontend/src/api/plan.ts`（新增 `executePlan`）
- Test: `crates/api/tests/session_send.rs`

**Interfaces:**
- Produces: `pub async fn execute_plan(state: &AppState, app: &AppHandle, session_id: &str, plan_id: &str) -> Result<()>`。
  - 校验计划属于 `session_id` 且 `status == pending`（复用 `load_confirmable_plan`，`intent_plan.rs:482`）；
  - 写入 `sessions.active_plan_id`；
  - 调用执行器，不 `insert_message`。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn execute_plan_does_not_duplicate_user_message() {
    let (state, _dir) = test_state_with_pending_plan("把路由改成每轮").await;
    let before = message_count(&state, SESSION).await;
    execute_plan(&state, &app_handle(), SESSION, PLAN_ID).await.expect("exec");
    assert_eq!(message_count(&state, SESSION).await, before);
    assert_eq!(active_plan_id(&state, SESSION).await.as_deref(), Some(PLAN_ID));
}

#[tokio::test]
async fn execute_plan_rejects_non_pending_plan() {
    let (state, _dir) = test_state_with_confirmed_plan().await;
    assert!(execute_plan(&state, &app_handle(), SESSION, PLAN_ID).await.is_err());
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one execute_plan_does_not_duplicate_user_message`
Expected: FAIL（函数不存在）

- [ ] **Step 3: 实现**

- `execute_plan` 组装 `PreparedTurn` 时复用 `prepare_turn(..., plan_id=Some(plan_id), ...)` 的既有逻辑，但不调 `load_turn_inputs`（拆出一个 `prepare_planned_turn`）。
- `send_message_stream(..., plan_id)` 保留一个版本周期：内部改为校验后转调 `execute_plan`，不再重复落消息。
- `dispatch.rs:492` 的 handler 增加 `session_id` 参数（缺省从计划行取）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one execute_plan`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/intent_plan.rs crates/api/src/session.rs crates/server/src/dispatch.rs crates/desktop/frontend/src/api/plan.ts
git commit -m "feat(plan): add explicit execute_plan entry without re-inserting user message"
```

---

### Task 10: 前端按 outcome 分发

> **实现修正（T9 落地后发现）**：按 PRD §5.1/§5.3，路由发生在发送路径，`decompose_message`
> 应降级为只读预览。当前后端缺口：
> 1. `TurnIntentOutcome`（`crates/api/src/turn_intent.rs:52`）已定义但**没有任何调用点**，
>    前端拿不到 outcome。
> 2. 发送路径（`session.rs` 的 `run_stream_turn`）只处理 `Ready`/`Clarify`：
>    `Task` 走普通生成，不会产出计划预览；计划组装仍在旧入口 `intent_plan::decompose_message`。
> 3. 因此 T10 必须**先补后端**：`prepare_turn` 产出 outcome；`Task` 分支组装 pending 计划并
>    emit 预览事件后**不执行**；`Unavailable` 走普通回复 + 提示。随后前端才能按 outcome 分发。
> 4. 事件契约（建议）：`turn_intent`，payload `{ session_id, outcome }`，`outcome` 直接序列化
>    `TurnIntentOutcome`（`kind: chat|clarify|task|unavailable`；`task` 带 `plan_id` + `intents`；
>    `clarify` 带 `clarification: { id, question, round, max_rounds }`）。
> 5. 澄清判定已经在发送路径（`resolve_clarification_turn`）里，不要重复实现。

**Files:**
- Modify: `crates/desktop/frontend/src/store/sessionSlice.ts:434-475`
- Modify: `crates/desktop/frontend/src/api/intent.ts`（`IntentResolvedEvent` 加 `outcome` / `clarification`）
- Create: `crates/desktop/frontend/src/components/session/ClarifyPrompt.tsx`
- Modify: `crates/desktop/frontend/src/components/session/ChatArea.tsx:416-422`（渲染澄清卡）
- Test: `crates/desktop/frontend/src/store/sessionSlice.test.ts`、新建 `ClarifyPrompt.test.tsx`

**Interfaces:**
- Consumes: `TurnIntentOutcome` 的 JSON 形状（`kind: "chat" | "clarify" | "task" | "unavailable"`）。
- Produces: `ClarifyPrompt({ clarificationId, question, round, maxRounds })`；`sessionSlice` 的 `sendMessage` 返回 `'chat' | 'clarify' | 'task' | 'unavailable'`。

- [ ] **Step 1: 写失败测试**

```tsx
it('不因已有 active_plan_id 而跳过识别', async () => {
  const store = makeStore({ active_plan_id: 'plan-old' });
  const outcome = await store.getState().sendMessage('帮我看下路由');
  expect(outcome).not.toBe('chat');
});

it('clarify 时展示轮次', () => {
  render(<ClarifyPrompt clarificationId="c1" question="想改哪个模块？" round={1} maxRounds={3} />);
  expect(screen.getByText('1/3')).toBeInTheDocument();
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make ui-test-one sessionSlice`
Expected: FAIL

- [ ] **Step 3: 实现**

- 删除 `sessionSlice.ts:440` 的 `if (session.active_plan_id) return 'chat'`。
- `sendMessage` 按 `outcome.kind` 分发：`task` 存 pending 计划并打开预览；`clarify` 存 `clarificationId` 并渲染 `ClarifyPrompt`；`unavailable` 显示一次性提示条。
- 确认按钮改调 `executePlan(planId)`，取消仍 `cancelPlan`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make ui-test-one ClarifyPrompt`
Run: `cargo make ui-typecheck`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/desktop/frontend/src/
git commit -m "feat(ui): dispatch turn outcome into chat, clarify card or plan preview"
```

---

### Task 11: 配置开关、路由超时与可观测

**Files:**
- Modify: `crates/api/src/config.rs:70`（`IntentAppConfig` 加三个字段）
- Modify: `crates/api/src/state.rs:727-741`（映射进 `RouterConfig`）
- Modify: `crates/api/src/session.rs:1144-1151`（`tokio::time::timeout` 包裹路由）
- Modify: `crates/api/src/turn_intent.rs`（trace 字段）
- Test: `crates/api/tests/session_send.rs`、`crates/api/src/config.rs`（反序列化默认值）

**Interfaces:**
- Produces: `IntentAppConfig { pub per_turn_routing: bool /*default false*/, pub clarify_max_rounds: u8 /*3*/, pub route_timeout_ms: u64 /*3000*/ }`。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn intent_config_defaults_are_conservative() {
    let cfg: IntentAppConfig = serde_json::from_str("{}").expect("de");
    assert!(!cfg.per_turn_routing);
    assert_eq!(cfg.clarify_max_rounds, 3);
    assert_eq!(cfg.route_timeout_ms, 3000);
}

#[tokio::test]
async fn routing_timeout_degrades_to_unavailable() {
    let (state, _dir) = test_state_with_route_delay(Duration::from_secs(5)).await;
    let turn = prepare_turn(&state, SESSION, "帮我改路由", None, None, None, "t1", false).await.expect("turn");
    assert!(matches!(turn.outcome, TurnIntentOutcome::Unavailable));
    assert!(active_plan_id(&state, SESSION).await.is_none());
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one routing_timeout_degrades_to_unavailable`
Expected: FAIL

- [ ] **Step 3: 实现**

- `timeout(route_timeout_ms, decompose)` 超时 → `Decomposition::unavailable()`。
- `per_turn_routing == false` 时走旧路径（读 `active_plan_id` 缓存），保证灰度可回滚。
- trace 增加 `outcome`、`clarification_id`、`round`、`preview_confirmed`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one routing_timeout`
Run: `cargo make rust-test-one intent_config_defaults`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/
git commit -m "feat(intent): add per-turn routing switch, route timeout and outcome trace"
```

---

### Task 12: 多步失败 fail-fast

**Files:**
- Modify: `crates/api/src/session.rs`（`execute_planned_turn` 的步骤循环）
- Modify: `crates/api/src/intent_plan.rs`（新增 `skip_plan_step` / `retry_plan_step`）
- Test: `crates/api/tests/session_send.rs`

**Interfaces:**
- Produces: `pub async fn skip_plan_step(state, session_id, plan_id, step_id) -> Result<()>`；`retry_plan_step` 同签名。失败步 `status = Failed`，后续步保持 `Pending`，整计划 `status = Failed`。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn step_failure_stops_later_steps() {
    let (state, _dir) = test_state_with_failing_second_step().await;
    execute_plan(&state, &app_handle(), SESSION, PLAN_ID).await.expect("exec");
    let plan = get_plan(&state, PLAN_ID).await;
    assert_eq!(plan.steps[1].status, StepStatus::Failed);
    assert_eq!(plan.steps[2].status, StepStatus::Pending);
}

#[tokio::test]
async fn skip_resumes_from_next_pending_step() {
    let (state, _dir) = test_state_with_failing_second_step().await;
    execute_plan(&state, &app_handle(), SESSION, PLAN_ID).await.expect("exec");
    skip_plan_step(&state, SESSION, PLAN_ID, "step-2").await.expect("skip");
    assert_eq!(get_plan(&state, PLAN_ID).await.steps[2].status, StepStatus::Done);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one step_failure_stops_later_steps`
Expected: FAIL

- [ ] **Step 3: 实现**

循环遇 `Err` 即停，标记 `Failed` 并落 `error`；`skip_plan_step` 标记 `Skipped` 后继续执行剩余 pending 步；`retry_plan_step` 重跑该步及其后。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one step_failure_stops_later_steps`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/
git commit -m "feat(plan): fail fast on step error with retry and skip"
```

---

### Task 13: 集成与 eval 收口

**Files:**
- Modify: `crates/desktop/tests/intent_decomposition_eval.rs`（补 chat / clarify 用例）
- Create: `crates/api/tests/turn_intent_flow.rs`
- Test: 同上

**Interfaces:**
- Consumes: Task 1–12 全部公开入口。

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn greeting_then_task_still_previews() {
    let (state, _dir) = test_state().await;
    assert!(matches!(send(&state, "你好").await, TurnIntentOutcome::Chat));
    assert!(matches!(send(&state, "把路由改成每轮识别").await, TurnIntentOutcome::Task { .. }));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one greeting_then_task_still_previews`
Expected: FAIL（Task 3 前会返回 `Chat` 短路之外的旧行为，确认失败原因正确）

- [ ] **Step 3: 实现**

补 eval 用例：`你好` → `chat`；`帮我弄一下` → `clarify`；`先看代码再改路由` → 2 个 intent；`直接做` 在第 1 轮 → `task` 预览。

- [ ] **Step 4: 全量验证**

Run: `cargo make ci`
Run: `cargo make docs-check`
Expected: 全绿（CI 不跑 `docs-check` / `ui-lint`，需手动跑）

- [ ] **Step 5: 提交**

```bash
git add crates/api/tests/ crates/desktop/tests/intent_decomposition_eval.rs
git commit -m "test(intent): cover per-turn routing and clarification flows end to end"
```

---

## 依赖顺序

```
Task 1 ─┐
Task 2 ─┼─> Task 3 ─> Task 5 ─> Task 6
        │              ↑
Task 4 ─┘              │
Task 7 ─> Task 8 ─> Task 9 ─┐
Task 10 ───────────────────┼─> Task 11 ─> Task 12 ─> Task 13
```

- Task 1/2/4/7 可并行（无共享写文件）。
- Task 3 依赖 1、2；Task 5 依赖 2、4；Task 8 依赖 7；Task 9/10 依赖 5、8。
