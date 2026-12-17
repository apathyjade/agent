# 可复用澄清流程（Clarification Flow）实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给任务规划回合提供一条可复用的结构化澄清通道：模型调用 `ask_user`，用户在输入框上方做单选/多选（可叠加兜底输入），答案作为工具结果回到同一回合。

**Architecture:** 数据契约放 `agent-core`；带回调的澄清 broker（`oneshot` + pending 表）放 `agent-engine`，事件与 RPC 通道完全照抄工具审批；`ask_user` 工具只在任务规划回合作为 extra 注入，DAG 节点回合天然没有；前端新增非模态 `ClarificationBar`，与 `ToolApprovalBar` 同位置挂载。

**Tech Stack:** Rust（Tokio / rig 0.46 / serde / schemars）、React 19 + TypeScript + antd 6 + TailwindCSS 3、Tauri 2 IPC、JSON-RPC daemon。

**Spec:** `docs/design/2026-12-17-clarification-flow-design.md`

## Global Constraints

- **永久等待，不设任何超时。** 出口只有三个：用户提交、用户跳过、回合被用户中止（`Cancelled`）。
- 兜底自由输入与选中选项**可叠加**，一起返回给模型。
- 跨会话的澄清请求**照常显示**（badge 标注），不得静默丢弃。
- `ask_user` **不触发工具审批**；单回合最多 3 次；一次调用 1-6 题、每题 0-8 个选项（0 仅当 allow_freeform=true）；自由输入 ≤ 2000 字符。
- **DAG 节点回合不暴露 `ask_user`**（节点回合隔离、静默）。
- 事件 topic：`clarification_request`；RPC 方法：`clarification.respond`。
- 注释/文档用简体中文；`clippy.toml` 禁止 `unwrap`/`expect`；前端禁止 `as any` / `@ts-ignore` / `@ts-expect-error`。
- 一律用 `cargo make <task>`，不直接写 cargo / pnpm / npx 裸命令。

## Review Focus

- 未答全的题被提交（每题既无选项也无自由输入）→ 前端禁用提交，后端校验拒绝，不得把空答案回给模型。
- 回合中止/工具 future 被丢弃后 pending 泄漏 → `respond` 返回 `false`，表内不残留。
- 两个 pending 请求并发、答复乱序 → 按 id 各自路由，不串答案。
- 选项 label 重复 / 题量或选项超限 → 返回可读错误文本，不 panic。
- 自由输入超长（>2000 字符）→ 明确拒绝并提示，不静默截断。
- 新事件无人监听（旧前端/其他窗口）→ 组件本地 `listen`，不影响其它功能。

---

### Task 0: 流程准备（看板卡 + OpenSpec change）

**Files:**
- Create: `docs/tasks/items/clarification-flow.md`
- Create: `openspec/changes/clarification-flow/proposal.md`
- Create: `openspec/changes/clarification-flow/tasks.md`
- Create: `openspec/changes/clarification-flow/specs/clarification/spec.md`

**Interfaces:**
- Consumes: 设计文档 `docs/design/2026-12-17-clarification-flow-design.md`。
- Produces: change 名 `clarification-flow`，后续所有任务的提交都挂在它下面。

- [ ] **Step 1: 建看板卡**

`docs/tasks/items/clarification-flow.md`，frontmatter 照 `docs/tasks/items/shell-background-process.md`：

```markdown
---
type: task
status: 待办
id: clarification-flow#1
change: clarification-flow
progress: 0/8
---
# 可复用澄清流程（ask_user）

任务规划时模型可通过 `ask_user` 抛结构化问题（单选/多选 + 兜底输入），输入框上方面板作答，答案同回合回填；broker 带业务回调，可供后续其它接入方复用。

设计与计划：`docs/design/2026-12-17-clarification-flow-design.md`、`docs/plans/2026-12-17-clarification-flow.md`
```

开工时把 `status` 改为 `进行中`。

- [ ] **Step 2: 建 OpenSpec change**

- `proposal.md`：frontmatter `grade: standard`，正文写动机（规划阶段歧义只能文本反问）与范围。
- `specs/clarification/spec.md`：至少覆盖「结构化澄清请求」「永久等待与三出口」「可复用 broker 回调」「DAG 节点不暴露」四条需求。
- `tasks.md`：按本计划 Task 1-7 列 checklist。

- [ ] **Step 3: 校验**

Run: `cargo make board-check` 与 `cargo make flow-check`
Expected: 两个都 PASS（无 error 输出）。

- [ ] **Step 4: Commit**

```bash
git add docs/tasks/items/clarification-flow.md openspec/changes/clarification-flow docs/design/2026-12-17-clarification-flow-design.md docs/plans/2026-12-17-clarification-flow.md
git commit -m "docs(clarification-flow): 设计文档、实施计划与 change 骨架"
```

---

### Task 1: core 澄清数据契约

**Files:**
- Create: `crates/core/src/clarify.rs`
- Modify: `crates/core/src/lib.rs`（`pub mod clarify;`，放在 `pub mod events;` 之后）

**Interfaces:**
- Produces（后续任务全部依赖这些名字）:

```rust
pub struct ClarificationOption { pub label: String, pub description: Option<String> }
pub struct ClarificationQuestion {
    pub id: String, pub header: Option<String>, pub prompt: String,
    pub options: Vec<ClarificationOption>, pub multi: bool, pub allow_freeform: bool,
}
pub struct ClarificationAnswer {
    pub question_id: String, pub selected: Vec<String>, pub freeform: Option<String>,
}
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClarificationOutcome {
    Answered { answers: Vec<ClarificationAnswer> },
    Skipped,
    Cancelled,
}
pub struct ClarificationRequestEvent {
    pub id: String, pub session_id: Option<String>,
    pub title: Option<String>, pub questions: Vec<ClarificationQuestion>,
}
```

- [ ] **Step 1: 写失败测试**（`clarify.rs` 内 `#[cfg(test)]`）

```rust
#[test]
fn outcome_serializes_with_kind_tag() {
    let answered = ClarificationOutcome::Answered { answers: vec![ClarificationAnswer {
        question_id: "q1".into(), selected: vec!["粗粒度".into()],
        freeform: Some("再加一个文档任务".into()),
    }]};
    let value = serde_json::to_value(&answered).expect("outcome 必须可序列化");
    assert_eq!(value["kind"], "answered");
    assert_eq!(value["answers"][0]["freeform"], "再加一个文档任务");
    assert_eq!(
        serde_json::to_value(ClarificationOutcome::Skipped).expect("skipped").to_string(),
        r#"{"kind":"skipped"}"#
    );
}

#[test]
fn request_event_carries_questions() {
    let event = ClarificationRequestEvent {
        id: "req-1".into(), session_id: Some("sess-1".into()), title: None,
        questions: vec![ClarificationQuestion {
            id: "q1".into(), header: Some("粒度".into()), prompt: "拆多细？".into(),
            options: vec![ClarificationOption { label: "粗".into(), description: None }],
            multi: false, allow_freeform: true,
        }],
    };
    let value = serde_json::to_value(&event).expect("event 必须可序列化");
    assert_eq!(value["questions"][0]["id"], "q1");
    assert_eq!(value["questions"][0]["allow_freeform"], true);
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one clarify`
Expected: 编译失败（类型未定义）。

- [ ] **Step 3: 实现**

按 Interfaces 中签名实现；全部 `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`，`ClarificationRequestEvent` 只需 `Serialize`。每个类型/字段写简体中文 `///` 文档。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one clarify`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/clarify.rs crates/core/src/lib.rs
git commit -m "feat(core): 澄清请求/回答数据契约"
```

---

### Task 2: 可复用澄清 broker（带业务回调）

**Files:**
- Create: `crates/agent/src/clarify.rs`
- Modify: `crates/agent/src/lib.rs`（`pub mod clarify;`）

**Interfaces:**
- Consumes: Task 1 的全部类型。
- Produces:

```rust
pub type ClarificationCallback = Box<dyn FnOnce(ClarificationOutcome) + Send>;

pub struct ClarificationPrompt {
    pub session_id: Option<String>, pub title: Option<String>,
    pub questions: Vec<ClarificationQuestion>,
}

impl ClarificationBroker {
    pub fn new(events: Arc<dyn EventSink>) -> Self;
    pub async fn ask(&self, prompt: ClarificationPrompt) -> ClarificationOutcome;
    pub fn ask_with(&self, prompt: ClarificationPrompt, callback: ClarificationCallback) -> String;
    pub fn respond(&self, id: &str, outcome: ClarificationOutcome) -> bool;
    pub fn cancel_turn(&self, session_id: &str) -> usize;
}
```

- [ ] **Step 1: 写失败测试**（`#[tokio::test]`，参照 `approval.rs` 现有异步测试；事件断言用 `agent_core::events::RecordingSink`）

```rust
#[tokio::test]
async fn ask_then_respond_returns_answers() {
    let sink = Arc::new(RecordingSink::default());
    let broker = Arc::new(ClarificationBroker::new(sink.clone()));
    let waiting = tokio::spawn({ let broker = broker.clone(); async move {
        broker.ask(prompt_one_question(None)).await
    }});
    let id = first_event_id(&sink);              // 从 "clarification_request" 事件载荷取 id
    assert!(broker.respond(&id, answered_one("粗粒度")));
    assert_eq!(waiting.await.expect("不 panic"), answered_one("粗粒度"));
}

#[tokio::test]
async fn respond_unknown_id_is_false() {
    let broker = ClarificationBroker::new(Arc::new(RecordingSink::default()));
    assert!(!broker.respond("nope", ClarificationOutcome::Skipped));
}

#[tokio::test]
async fn concurrent_pending_requests_route_by_id() {
    // 两个 pending（一个 sess-1、一个 sess-2），乱序 respond：
    // 先 answer 后发起的，再 answer 先发起的；各自 ask 拿到自己的答案，不串。
}

#[tokio::test]
async fn cancel_session_resolves_every_pending_of_that_session() {
    // 两个 pending（sess-1、sess-2），cancel_session("sess-1") 返回 1；
    // sess-1 的 ask 得到 Cancelled；sess-2 仍可 respond。
}

#[tokio::test]
async fn dropped_ask_cleans_pending() {
    // spawn ask，取到 id 后 abort 任务并 yield；随后 respond(id, Skipped) 必须返回 false。
}

#[tokio::test]
async fn ask_with_runs_callback_on_respond() {
    // Arc<Mutex<Option<ClarificationOutcome>>> 记录回调结果；
    // ask_with 返回 id，respond(id, Skipped) 后回调已执行且值为 Skipped。
}
```

测试辅助函数（`prompt_one_question`、`answered_one`、`first_event_id`）定义在该测试模块内。

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one clarify`
Expected: 编译失败（broker 未定义）。

- [ ] **Step 3: 实现**

- `pending: Mutex<HashMap<String, Pending>>`；`Pending { session_id: Option<String>, resolver: Resolver }`，
  `Resolver::Wait(oneshot::Sender<ClarificationOutcome>)` 或 `Resolver::Callback(ClarificationCallback)`。
- `ask`：生成 `Uuid` id，插入 `Wait`，`emit_serde(sink, "clarification_request", session_id, None, &ClarificationRequestEvent { .. })`，
  然后 `rx.await.unwrap_or(ClarificationOutcome::Cancelled)`（发送端被丢弃视为取消）。**不加任何 timeout。**
- `ask_with`：同上但 `Resolver::Callback`，立即返回 id。
- `respond`：移除条目；`Wait` 发结果，`Callback` 直接执行；找不到返回 `false`。
- `cancel_session`：收集并移除 `session_id` 匹配的条目，逐个以 `Cancelled` 解决，返回数量。
- **Drop 守卫**：`ask` 内用 `struct PendingGuard<'a> { pending: &'a Mutex<...>, id: String }`，`Drop` 时移除条目，保证 future 被丢弃不留残留。
- `Mutex` 中毒用 `unwrap_or_else(|poisoned| poisoned.into_inner())`（同 `approval.rs`）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one clarify`
Expected: PASS（6 个测试）。

- [ ] **Step 5: Commit**

```bash
git add crates/agent/src/clarify.rs crates/agent/src/lib.rs
git commit -m "feat(engine): 可复用澄清 broker（oneshot + 业务回调）"
```

---

### Task 3: `ask_user` 工具

**Files:**
- Create: `crates/agent/src/tools/ask_user.rs`
- Modify: `crates/agent/src/tools/mod.rs`（`pub mod ask_user;`）

**Interfaces:**
- Consumes: `ClarificationBroker`、`ClarificationPrompt`（Task 2）；core 类型（Task 1）。
- Produces:

```rust
pub struct AskUser { /* broker: Arc<ClarificationBroker>, session_id: Option<String>, asks: Arc<AtomicU8> */ }
impl AskUser { pub fn new(broker: Arc<ClarificationBroker>, session_id: Option<String>) -> Self }
// rig Tool 实现：Args = AskUserArgs, Output = String
pub(crate) fn validate_args(args: &AskUserArgs) -> Result<Vec<ClarificationQuestion>, String>;
pub(crate) fn validate_answers(answers: &[ClarificationAnswer]) -> Result<(), String>;
pub(crate) fn format_outcome(
    outcome: &ClarificationOutcome, questions: &[ClarificationQuestion],
) -> String;
```

参数 schema（面向模型，`deny_unknown_fields`）：

```rust
pub struct AskUserArgs { pub title: Option<String>, pub questions: Vec<AskUserQuestion> }
pub struct AskUserQuestion {
    pub header: Option<String>, pub prompt: String,
    #[serde(default)] pub multi: bool,
    #[serde(default = "default_true")] pub allow_freeform: bool,
    #[serde(default)] pub options: Vec<AskUserOption>,
}
pub struct AskUserOption { pub label: String, pub description: Option<String> }
```

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn rejects_empty_questions() { /* validate_args → Err 含 "至少一道题" */ }

#[test]
fn rejects_more_than_six_questions() { /* 7 题 → Err 含 "6" */ }

#[test]
fn rejects_duplicate_labels() { /* 同题两个 "A" → Err 含 "重复" */ }

#[test]
fn empty_options_only_allowed_with_freeform() {
    // options 空且 allow_freeform=false → Err；allow_freeform=true → Ok
}

#[test]
fn rejects_unanswered_question() {
    // validate_answers：某题 selected 为空且 freeform 为空 → Err 含 "未作答"
}

#[test]
fn rejects_oversized_freeform() {
    // validate_answers：freeform 为 2001 个字符 → Err 含 "2000"
}

#[test]
fn formats_answered_with_selection_and_freeform() {
    // format_outcome(...) 同时包含 "粗粒度" 与 "再加一个文档任务"
}

#[test]
fn formats_skipped_with_default_instruction() {
    // 包含 "跳过" 与 "默认"
}

#[tokio::test]
async fn caps_asks_per_turn_at_three() {
    // 连续 3 次 call 得到正常结果（每次由测试端 respond），第 4 次返回 Err 文本包含 "3 次"。
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one ask_user`
Expected: 编译失败。

- [ ] **Step 3: 实现**

- `validate_args`：题数 1-6、每题选项 ≤8、label 题内唯一、`options.is_empty() && !allow_freeform` → Err；题目 id 依次为 `q1..q6`，选项 value = label。
- `MAX_ASKS_PER_TURN: u8 = 3`；`asks.fetch_add(1, Ordering::SeqCst)` 超限返回 Err 文本 `"本回合已澄清 3 次，请自行决策并继续。"`。
- `validate_answers`：每题必须有选中项或非空 freeform；freeform 超过 2000 字符 → Err。
- `format_outcome`：逐题输出 `Q1 <header>：<prompt> → 选中：a、b；补充：xxx`；`Skipped` → `"用户跳过澄清，请按最合理的默认方案继续。"`；`Cancelled` → `"澄清已取消。"`。
- `Tool::call`：`validate_args` → 计数 → `broker.ask(prompt).await` → 若 `Answered` 则 `validate_answers` → `format_outcome`。
- 参照 `crates/agent/src/tools/todo_write.rs` 的 rig `Tool` 实现写法。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one ask_user`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/agent/src/tools/ask_user.rs crates/agent/src/tools/mod.rs
git commit -m "feat(engine): ask_user 澄清工具（校验、格式化、回合上限）"
```

---

### Task 4: AppState、api 响应入口、协议方法、server 路由

**Files:**
- Modify: `crates/api/src/state.rs`（字段 + `new()` 构造 + 所有 `Self { .. }` 构造点）
- Modify: `crates/api/src/lib.rs`（`pub mod clarification;`，紧邻现有 `pub mod tool;`）
- Create: `crates/api/src/clarification.rs`
- Modify: `crates/protocol/src/methods.rs:232` 附近
- Create: `crates/server/src/methods/clarification.rs`
- Modify: `crates/server/src/methods/mod.rs`
- Modify: `crates/server/src/dispatch.rs:385` 附近

**Interfaces:**
- Consumes: broker（Task 2）。
- Produces:

```rust
// protocol
pub const CLARIFICATION_RESPOND: &str = "clarification.respond";

// AppState
pub clarification: Arc<agent_engine::clarify::ClarificationBroker>,

// api（不依赖整个 AppState，便于单测）
pub fn respond(
    clarification: &ClarificationBroker, id: String, outcome: ClarificationOutcome,
) -> Result<()>;

// server
pub async fn respond(state: &AppState, params: &Value) -> Result<Value, RpcError>;
```

- [ ] **Step 1: 写失败测试**

`crates/api/src/clarification.rs`：

```rust
#[tokio::test]
async fn respond_unknown_id_is_not_found() {
    let broker = ClarificationBroker::new(Arc::new(RecordingSink::default()));
    let err = respond(&broker, "nope".into(), ClarificationOutcome::Skipped)
        .expect_err("未知 id 必须报错");
    assert!(err.to_string().contains("not found"));
}

#[tokio::test]
async fn respond_resolves_waiting_ask() {
    // spawn broker.ask(...) → 从 sink 取 id → respond(&broker, id, Skipped) 返回 Ok
    // → 等待中的 ask 结果为 Skipped。
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one clarification`
Expected: 编译失败。

- [ ] **Step 3: 实现**

- `state.rs`：构造 `let clarification = Arc::new(agent_engine::clarify::ClarificationBroker::new(events.clone()));`（放在 `approval` 附近），加入结构体与初始化列表。
- `api::clarification::respond`：镜像 `crates/api/src/tool.rs:88-100` 的 `NotFound` 语义。
- `protocol`：加常量与中文文档注释。
- `server::methods::clarification::respond`：取 `params["id"]` 字符串与 `params["outcome"]`，用 `serde_json::from_value::<ClarificationOutcome>` 解析，调用 `agent_api::clarification::respond`；解析失败返回 `RpcError`（参照 `crates/server/src/methods/tool.rs:50` 的写法）。
- `dispatch.rs`：加分支 `methods::CLARIFICATION_RESPOND => clarification_methods::respond(&self.state, &request.params).await`（参照 385 行 tool 分支）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one clarification`；`cargo make rust-check`
Expected: PASS；check 0 error。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/state.rs crates/api/src/lib.rs crates/api/src/clarification.rs crates/protocol/src/methods.rs crates/server/src/methods crates/server/src/dispatch.rs
git commit -m "feat(rpc): clarification.respond 通道与 AppState 接线"
```

---

### Task 5: 接入任务规划回合

**Files:**
- Modify: `crates/api/src/task_protocol.rs`（`allowed_task_tools` 与测试）
- Modify: `crates/api/src/session.rs:2198-2331`（`build_task_tool_entries` 签名与调用点、测试）
- Modify: `crates/api/src/dag_runner.rs:176`（节点回合剔除 `ask_user`）

**Interfaces:**
- Consumes: `AskUser::new`（Task 3）、`AppState.clarification`（Task 4）。
- Produces: 规划回合的工具 extra 列表包含 `ask_user`；`build_task_tool_entries` 新增参数
  `clarification: Option<Arc<ClarificationBroker>>` 与 `session_id: &str`。

- [ ] **Step 1: 写失败测试**

`task_protocol.rs`：

```rust
#[test]
fn allowed_task_tools_by_mode() {
    assert_eq!(allowed_task_tools(TaskMode::Auto), &["todo_write", "plan_dag", "ask_user"]);
    assert_eq!(allowed_task_tools(TaskMode::Todo), &["todo_write", "ask_user"]);
    assert_eq!(allowed_task_tools(TaskMode::Dag), &["plan_dag", "ask_user"]);
}
```

`session.rs` 测试（参照 3802-3836 现有写法）：broker 用 `RecordingSink` 构造并传入后，auto/todo/dag 的 entries 名称包含 `ask_user`；subagent 会话仍为 `None`。

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one task_protocol`；`cargo make rust-test-one task_tool_entries`
Expected: FAIL（列表不含 ask_user）。

- [ ] **Step 3: 实现**

- `allowed_task_tools`：三个模式各加 `"ask_user"`（放末尾）。
- `build_task_tool_entries`：新增 `"ask_user"` 分支：

```rust
"ask_user" => clarification.as_ref().map(|broker| {
    agent_engine::tools::convert::into_dynamic(
        agent_engine::tools::ask_user::AskUser::new(broker.clone(), Some(session_id.to_string())),
    )
}),
```

- 调用点（`session.rs:2288`）：

```rust
build_task_tool_entries(
    mode, turn_state, dag_executor, todo_executor, &turn.intent_ids,
    Some(state.clarification.clone()), &turn.session.id,
)
```

- `dag_runner.rs:176`：

```rust
allowed.retain(|name| name != "todo_write" && name != "plan_dag" && name != "ask_user");
```

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one task_protocol`；`cargo make rust-test-one task_tool_entries`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/api/src/task_protocol.rs crates/api/src/session.rs crates/api/src/dag_runner.rs
git commit -m "feat(api): 任务规划回合注入 ask_user，DAG 节点剔除"
```

---

### Task 6: 前端澄清面板

**Files:**
- Modify: `crates/desktop/frontend/src/types/index.ts:331` 附近（类型）
- Create: `crates/desktop/frontend/src/components/session/ClarificationBar.tsx`
- Modify: `crates/desktop/frontend/src/components/session/ChatArea.tsx:386`（`<ToolApprovalBar />` 旁挂 `<ClarificationBar />`）
- Create: `crates/desktop/frontend/src/components/session/__tests__/ClarificationBar.test.tsx`

**Interfaces:**
- Consumes: 事件 `clarification_request`（Task 2 发出，字段见 Task 1 `ClarificationRequestEvent`）；RPC `clarification.respond`（Task 4）。
- Produces（`types/index.ts`）:

```ts
export interface ClarificationOption { label: string; description?: string }
export interface ClarificationQuestion {
  id: string; header?: string; prompt: string;
  options: ClarificationOption[]; multi: boolean; allow_freeform: boolean;
}
export interface ClarificationRequest {
  id: string; session_id?: string; title?: string; questions: ClarificationQuestion[];
}
export type ClarificationOutcome =
  | { kind: 'answered'; answers: { question_id: string; selected: string[]; freeform?: string }[] }
  | { kind: 'skipped' };
```

- [ ] **Step 1: 写失败测试**（参照 `__tests__/ToolApprovalBar.test.tsx` 的 `vi.mock('@tauri-apps/api/event')` + `vi.mock('../../../api/rpc')` 写法）

```tsx
it('renders nothing without a request', ...);
it('renders questions after the event', ...);        // data-testid="clarification-bar"
it('single question records one option', ...);       // 点第二个选项再点第一个，只保留第一个
it('multi question records several options', ...);
it('combines selections with freeform text', ...);   // 提交载荷里 selected 与 freeform 同时存在
it('disables submit until every question is answered', ...);
it('sends skipped outcome', ...);                    // rpc('clarification.respond', { id, outcome: { kind: 'skipped' } })
it('sends exact answered payload', ...);             // 逐字段断言
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make ui-test-one ClarificationBar`
Expected: FAIL（模块不存在）。

- [ ] **Step 3: 实现**

- 组件结构照 `ToolApprovalBar.tsx`：`useEffect` 里 `listen<ClarificationRequest>('clarification_request', ...)` 入队；`current = queue[0]`；提交/跳过后 `setQueue(rest => rest.slice(1))`；`session_id` 与当前会话不同则渲染「来自其它会话」badge。
- 每题状态 `Record<string, { selected: string[]; freeform: string }>`：
  - 单选：antd `Radio.Group`；多选：antd `Checkbox.Group`。
  - `allow_freeform` 时渲染 `Input`（placeholder「其他（可补充）」）。
  - 切换 `current.id` 时重置答案（`useEffect` on id）。
- 提交按钮禁用条件：存在未答题（`selected.length === 0 && !freeform.trim()`）。
- 提交：`rpc('clarification.respond', { id: current.id, outcome: { kind: 'answered', answers } })`；跳过：`{ kind: 'skipped' }`；失败只 `console.error` 并照常出队（同审批）。
- `data-testid`：`clarification-bar`、`clarification-option-<qid>-<idx>`、`clarification-freeform-<qid>`、`clarification-submit`、`clarification-skip`。
- 样式沿用审批条的 Tailwind 卡风格（不用 amber 警示色，用中性色）。

- [ ] **Step 4: 跑测试与类型检查**

Run: `cargo make ui-test-one ClarificationBar`；`cargo make ui-typecheck`
Expected: PASS；0 error。

- [ ] **Step 5: Commit**

```bash
git add crates/desktop/frontend/src/types/index.ts crates/desktop/frontend/src/components/session/ClarificationBar.tsx crates/desktop/frontend/src/components/session/ChatArea.tsx crates/desktop/frontend/src/components/session/__tests__/ClarificationBar.test.tsx
git commit -m "feat(ui): 输入框上方澄清面板（单选/多选/兜底输入）"
```

---

### Task 7: 提示词接入

**Files:**
- Modify: `crates/core/src/prompts/builtin/task_protocol/common.md`
- Modify: `crates/api/src/task_protocol.rs`（测试）

**Interfaces:**
- Consumes: `ask_user` 工具已在本回合可用（Task 5）。
- Produces: 提示词引导模型在多方案/歧义时优先结构化澄清。

- [ ] **Step 1: 写失败测试**

`task_protocol.rs`：

```rust
#[test]
fn common_fragment_guides_structured_clarification() {
    let common = catalog().get(ids::TASK_PROTOCOL_COMMON).to_string();
    assert!(common.contains("ask_user"));
    assert!(common.contains("选项"));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one common_fragment`
Expected: FAIL。

- [ ] **Step 3: 实现**

在 `common.md` 的列表末尾追加：

```markdown
- 生成任务清单前，若存在多个合理方案或关键信息缺失，调用 `ask_user` 澄清：每题给 2-8 个具体可区分的选项（单选/多选），必要时开启兜底输入；不要用正文反问代替。
- 自己能合理决定的事不要问；同一回合澄清不超过 3 次。
```

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one common_fragment`
Expected: PASS。

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/prompts/builtin/task_protocol/common.md crates/api/src/task_protocol.rs
git commit -m "feat(prompt): 任务协议引导结构化澄清"
```

---

### Task 8: 全量验证与收尾

**Files:**
- Modify: `docs/tasks/items/clarification-flow.md`（status → 待验收/已完成）
- Modify: `openspec/changes/clarification-flow/tasks.md`

- [ ] **Step 1: 全量检查**

Run: `cargo make ci`
Expected: fmt / clippy / tsc / rust test / ui build 全绿。

Run: `cargo make docs-check`；`cargo make ui-lint`；`cargo make board-check`；`cargo make flow-check`
Expected: 全部通过。

- [ ] **Step 2: 手工 E2E（`cargo make tauri-dev`）**

- Todo 模式：让它「规划一个含糊的功能」，模型应调 `ask_user`；面板出现在输入框上方；单选 + 兜底输入提交后，清单在同一回合继续生成。
- DAG 模式：同上；另外确认节点执行阶段的回合里模型拿不到 `ask_user`。
- 跳过：点「跳过」后模型按默认方案继续。
- 不操作：面板挂着时回合保持等待，不自动消失（永久等待）。
- 中止回合：面板清除，不留 pending。

- [ ] **Step 3: 收尾**

看板卡 `status: 待验收`、填 `verified: <sha>`，然后 `cargo make board-archive`；`cargo make change-archive clarification-flow`；提交归档。

```bash
git add -A
git commit -m "chore(clarification-flow): 归档看板卡与 change"
```
