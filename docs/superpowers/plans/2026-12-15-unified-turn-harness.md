# 统一会话执行链路（TurnHarness）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 将会话执行收敛为单一 `TurnHarness` + `ToolLoop` 段执行器，支持回合内自动续跑、完成验收与预算收尾，并移除旧执行器。

**Architecture:** `crates/api/src/turn_harness.rs` 提供纯决策内核（预算、续跑简报、closure、收尾文本）；`ToolLoop` 将 Rig 的 max turns 错误映射为 `SegmentEnd::HitTurnLimit`，不再作为失败；`crates/api/src/session.rs` 的流式/非流式入口统一驱动段循环；意图分类模型缺失时回退默认模型；旧 planner 执行/worker/dispatcher/task graph/orchestrate 入口删除。

**Tech Stack:** Rust（agent-llm / agent-engine / agent-api / agent-core / agent-server）、Rig 0.46、React 19 / TypeScript / Vitest。

**Spec:** `docs/superpowers/specs/2026-12-15-unified-turn-harness-design.md`

## Global Constraints

- 注释/文档用简体中文；标识符/日志/IPC 事件名用英文。
- `crates/desktop/clippy.toml` 禁止 `unwrap`/`expect`（测试代码按现有惯例）；CI 以 `-D warnings` 跑 clippy。
- 前端禁止 `as any`、`@ts-ignore`、`@ts-expect-error`。
- Rig 0.46 裸依赖 `rig = "0.46"`，不加 provider feature。
- `AppConfig` 新字段一律 `#[serde(default)]`，旧配置必须可加载。
- 命令一律 `cargo make <task>`；AI 只做本地 commit，禁止 `git push`。
- 事件契约不变：`stream_chunk`（phase: thinking/planning/deep_think/executing_tool/done）、`execution_log`、`task_state_updated`、`intent_resolved`、`subagent_report`。
- 流程门：PRD `docs/prd/unified-turn-harness.md`（approved）+ OpenSpec change `openspec/changes/unified-turn-harness/`（grade: large）+ 看板卡已建，通过 `cargo make board-check` / `flow-check` 后开工。
- 注释与 `.md` 中禁止按字节截断字符串，统一 `agent_core::util::truncate_chars`。

## Review Focus

- 流式与非流式两条入口都必须把 max turns 错误识别为段结束；`stream_with_tools` 创建失败/流中途错误/`prompt_with_tools` 错误任一路径漏掉都会重新出现失败回合。
- 段预算边界：`max_segments=1`、`turns_used == total_turns`、`per_segment_turns=0` 时不得死循环或越界续跑；续跑段数事件编号从 1 开始且不超过 `max_segments`。
- 预算耗尽与硬错误区分：provider/取消必须失败（`failed`），预算耗尽必须 `completed` 且正文包含已完成/未完成清单。
- Closure 待办读取：模型未调用 `todo_write` 时待办为空，不得误判未完成；有 `pending`/`in_progress` 时最多追加 1 次核对段，之后必须收尾。
- Shell 超时：`timeout_secs=None` 也必须受默认超时约束并清理整个子进程树；后台服务命令不能无限挂起下一次工具调用。

---

### Task 1: 段上限结构化（LLM 层 + ToolLoop）

**Files:**
- Modify: `crates/llm/src/provider.rs`（新增公共判定函数与内联测试）
- Modify: `crates/agent/src/fast_loop.rs`（`SegmentEnd`/`SegmentResult`、`StreamEvent::TurnLimitReached`、`run_segment`、错误分类）
- Test: 上述两文件内联 `#[cfg(test)]`

**Interfaces:**
- Consumes: 无
- Produces:
  - `crates/llm/src/provider.rs`: `pub fn is_max_turns_error(message: &str) -> bool`（判断是否包含 `reached the max turns limit`）。
  - `crates/agent/src/fast_loop.rs`:
    - `pub enum SegmentEnd { Completed, HitTurnLimit, Failed(String) }`
    - `pub struct SegmentResult { pub output: String, pub end: SegmentEnd }`
    - `StreamEvent` 新增 `TurnLimitReached` 变体（流式到达 max turns 时发出，随后仍发 `Done`，不发 `Error`）。
    - `ToolLoop::run_segment(&self, model_id: &str, messages: Vec<Message>, tools_enabled: bool, allowed_tools: Option<Vec<String>>) -> SegmentResult`（非流式；正常返回 output+Completed，max turns 返回 HitTurnLimit）。
    - `fn classify_loop_error(message: &str) -> SegmentEnd`（纯函数，供测试）。

- [ ] **Step 1: 写失败测试（LLM 判定）**

在 `crates/llm/src/provider.rs` 测试模块新增：

```rust
#[test]
fn max_turns_error_is_recognized() {
    assert!(is_max_turns_error(
        "Rig agent error: reached the max turns limit of 10"
    ));
    assert!(!is_max_turns_error("connection refused"));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one max_turns_error_is_recognized`
Expected: 编译/测试失败（函数不存在）

- [ ] **Step 3: 实现 `is_max_turns_error`**

在 `crates/llm/src/provider.rs` 增加 `pub fn is_max_turns_error(message: &str) -> bool { message.contains("reached the max turns limit") }`；在 `crates/agent/src/fast_loop.rs` 增加分类测试并实现 `SegmentEnd` / `SegmentResult` / `classify_loop_error`；`run_stream` 的流创建与 `stream.next()` 错误分支若 `is_max_turns_error` 命中则发 `StreamEvent::TurnLimitReached` 而非 `Error`；新增 `run_segment`（内部复用 `run` 逻辑，`is_max_turns_error` 命中返回 `HitTurnLimit`，其余 Err 返回 `Failed`）。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one max_turns_error_is_recognized`，再跑 `cargo make rust-test-one classify_loop_error`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/llm/src/provider.rs crates/agent/src/fast_loop.rs
git commit -m "feat(agent): treat tool-loop max turns as structured segment end"
```

---

### Task 2: Harness 决策内核与预算配置

**Files:**
- Create: `crates/api/src/turn_harness.rs`
- Modify: `crates/api/src/config.rs`（`AppConfig` 增加 `harness`）
- Modify: `crates/api/src/lib.rs`（`pub mod turn_harness;`）
- Test: `crates/api/src/turn_harness.rs`、`crates/api/src/config.rs` 内联测试

**Interfaces:**
- Consumes: Task 1 的 `SegmentEnd`
- Produces:
  - `crates/api/src/config.rs`:
    - `#[derive(Debug, Clone, Serialize, Deserialize)] #[serde(default)] pub struct HarnessAppConfig { pub per_segment_turns: u32, pub max_segments: u32, pub total_turns: u32, pub wall_time_limit_secs: u64 }`
    - `Default`: `12, 4, 40, 0`
    - `pub const fn to_budget(&self) -> turn_harness::HarnessBudget`（或返回 `HarnessBudget`）
    - `AppConfig` 增加 `#[serde(default)] pub harness: HarnessAppConfig`
  - `crates/api/src/turn_harness.rs`:
    - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct HarnessBudget { pub per_segment_turns: usize, pub max_segments: usize, pub total_turns: usize, pub wall_time_limit_secs: u64 }`，`Default = 12/4/40/0`。
    - `#[derive(Debug, Clone)] pub struct SegmentSummary { pub end: SegmentEnd, pub turns_used: usize, pub text: String, pub failed_tools: usize, pub pending_todos: Vec<String> }`
    - `pub enum HarnessDecision { Continue { briefing: String }, Closure { briefing: String }, Finish { text: String, completed: bool }, Abort { error: String } }`
    - `pub struct HarnessTracker { /* private */ }`，`new(goal: impl Into<String>, budget: HarnessBudget)`、`segment_no(&self) -> usize`、`turns_used(&self) -> usize`、`on_segment(&mut self, summary: &SegmentSummary, elapsed_secs: u64) -> HarnessDecision`。
    - `pub fn build_continuation_briefing(template: &str, goal: &str, summary: &SegmentSummary, remaining_turns: usize, segment_no: usize, max_segments: usize) -> String`
    - `pub fn build_finish_text(goal: &str, completed: &[String], remaining: &[String], reason: &str) -> String`

- [ ] **Step 1: 写失败测试（决策内核）**

在 `crates/api/src/turn_harness.rs` 新增测试模块：

```rust
#[test]
fn hit_turn_limit_continues_with_briefing() {
    let budget = HarnessBudget { per_segment_turns: 12, max_segments: 4, total_turns: 40, wall_time_limit_secs: 0 };
    let mut t = HarnessTracker::new("使项目运行起来", budget);
    let summary = SegmentSummary {
        end: SegmentEnd::HitTurnLimit,
        turns_used: 12,
        text: "构建中".into(),
        failed_tools: 1,
        pending_todos: vec!["运行测试".into()],
    };
    match t.on_segment(&summary, 10) {
        HarnessDecision::Continue { briefing } => {
            assert!(briefing.contains("使项目运行起来"));
            assert!(briefing.contains("运行测试"));
        }
        _ => panic!("expected continue"),
    }
}

#[test]
fn budget_exhausted_finishes_with_remaining_list() {
    let budget = HarnessBudget { per_segment_turns: 1, max_segments: 1, total_turns: 1, wall_time_limit_secs: 0 };
    let mut t = HarnessTracker::new("目标", budget);
    let summary = SegmentSummary {
        end: SegmentEnd::HitTurnLimit,
        turns_used: 1,
        text: "做了一半".into(),
        failed_tools: 0,
        pending_todos: vec!["验证端点".into()],
    };
    match t.on_segment(&summary, 5) {
        HarnessDecision::Finish { text, completed } => {
            assert!(!completed);
            assert!(text.contains("未完成"));
            assert!(text.contains("验证端点"));
        }
        _ => panic!("expected finish"),
    }
}

#[test]
fn failed_segment_aborts() {
    let mut t = HarnessTracker::new("目标", HarnessBudget::default());
    let summary = SegmentSummary {
        end: SegmentEnd::Failed("provider 401".into()),
        turns_used: 1,
        text: String::new(),
        failed_tools: 0,
        pending_todos: vec![],
    };
    assert!(matches!(t.on_segment(&summary, 1), HarnessDecision::Abort { .. }));
}

#[test]
fn pending_todos_trigger_single_closure_segment() {
    let mut t = HarnessTracker::new("目标", HarnessBudget::default());
    let summary = SegmentSummary {
        end: SegmentEnd::Completed,
        turns_used: 3,
        text: "做完了".into(),
        failed_tools: 0,
        pending_todos: vec!["检查测试".into()],
    };
    assert!(matches!(t.on_segment(&summary, 1), HarnessDecision::Closure { .. }));
    let second = SegmentSummary { pending_todos: vec!["检查测试".into()], ..summary };
    assert!(matches!(t.on_segment(&second, 2), HarnessDecision::Finish { .. }));
}
```

配置测试（`crates/api/src/config.rs`）：`serde_json::from_str::<AppConfig>(r#"{}"#)`（或缺失 `harness` 的旧配置样本）后 `harness` 等于默认值 12/4/40/0。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one hit_turn_limit_continues_with_briefing`
Expected: FAIL（模块/类型不存在）

- [ ] **Step 3: 实现配置与内核**

`config.rs` 增加 `HarnessAppConfig` 与 `AppConfig.harness`；`turn_harness.rs` 实现 `HarnessTracker`：
- `on_segment` 先累计 `turns_used` 与 `segment_no`；
- `SegmentEnd::Failed(msg)` → `Abort`；
- 若 `turns_used >= total_turns` 或 `segment_no >= max_segments` 或 `wall_time_limit_secs > 0 && elapsed_secs >= wall_time_limit_secs` → `Finish { completed: false, text: build_finish_text(...) }`，`remaining` 取 `pending_todos`（空则 `"任务未完全验证"`）；
- 若 `end == HitTurnLimit` → `Continue { briefing }`（`remaining_turns = total_turns.saturating_sub(turns_used)`）；
- 若 `pending_todos` 非空或 `failed_tools > 0` 且尚未做过 closure 且预算未耗尽 → 标记 closure 已用并返回 `Closure { briefing }`；
- 否则 `Finish { completed: true, text: summary.text }`。
- `completed_notes` 记录每段文本前 200 字符（用 `truncate_chars`），供续跑简报与收尾文本使用。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one turn_harness` 与 `cargo make rust-test-one harness_defaults`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/turn_harness.rs crates/api/src/config.rs crates/api/src/lib.rs
git commit -m "feat(api): add turn harness decision core and budget config"
```

---

### Task 3: Shell 默认超时与进程树清理

**Files:**
- Modify: `crates/agent/src/tools/shell.rs`（约 198-250 行）
- Test: `crates/agent/src/tools/shell.rs` 内联测试

**Interfaces:**
- Consumes: 现有 `kill_process_tree(pid)` 与 `timeout_secs: Option<u64>`
- Produces:
  - `pub const DEFAULT_SHELL_TIMEOUT_SECS: u64 = 300;`
  - `fn effective_timeout(timeout_secs: Option<u64>) -> Duration`（`None` 用默认值；`Some(0)` 按 1 秒或最小 1 秒，避免 0 立即超时）

- [ ] **Step 1: 写失败测试**

在 `shell.rs` 测试模块新增：

```rust
#[test]
fn none_timeout_uses_default_shell_timeout() {
    assert_eq!(effective_timeout(None), Duration::from_secs(300));
    assert_eq!(effective_timeout(Some(5)), Duration::from_secs(5));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one none_timeout_uses_default_shell_timeout`
Expected: FAIL（`effective_timeout` 不存在）

- [ ] **Step 3: 实现**

`shell.rs` 超时分支改为 `tokio::time::timeout(effective_timeout(args.timeout_secs), wait)`；超时后保持调用 `kill_process_tree(pid)` 并返回带秒数的 `ToolExecutionError::timeout`。同时确认 `wait` 的 `kill_on_drop` 与进程树清理在 Windows `taskkill /T /F` 路径生效。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one none_timeout_uses_default_shell_timeout` 及现有 shell 测试（`cargo make rust-test-one shell`）
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/agent/src/tools/shell.rs
git commit -m "fix(tools): default shell timeout and kill process tree"
```

---

### Task 4: 提示词纪律与任务模式收敛

**Files:**
- Modify: `crates/core/src/prompts/builtin/session/default.md`
- Create: `crates/core/src/prompts/builtin/session/continuation.md`
- Create: `crates/core/src/prompts/builtin/session/closure.md`
- Modify: `crates/core/src/prompts/builtin/task_protocol/common.md`、`auto.md`、`todo.md`
- Modify: `crates/core/src/task_mode.rs`
- Modify: `crates/api/src/task_protocol.rs`
- Delete: `crates/agent/src/tools/plan_dag.rs`、`crates/api/src/task_runtime.rs` 中 `TurnDagRunner`（保留 `DbTaskStateStore`）、`crates/core/src/prompts/builtin/task_protocol/dag.md`
- Modify: `crates/agent/src/tools/mod.rs` / 注册处、`crates/api/src/state.rs`（移除 plan_dag 工具注册）
- Test: `crates/core/src/task_mode.rs`、`crates/api/src/task_protocol.rs`、提示词目录测试

**Interfaces:**
- Consumes: `TaskMode`、`PromptCatalog`
- Produces:
  - `TaskMode` 仅 `Auto | Todo`；`TaskMode::parse("dag") == Some(TaskMode::Todo)`；`as_str()` 只返回 `auto` / `todo`。
  - `allowed_task_tools(mode)` 仅返回 `todo_write`（auto/todo 相同）。
  - 提示词 id：`session.continuation`、`session.closure` 可经 `PromptStore`/`PromptCatalog` 读取。

- [ ] **Step 1: 写失败测试**

- `task_mode.rs` 测试：`assert_eq!(TaskMode::parse("dag"), Some(TaskMode::Todo));`，且枚举无 Dag。
- `task_protocol.rs` 测试：`allowed_task_tools(TaskMode::Todo)` 等于 `vec!["todo_write"]`。
- 提示词目录测试（按现有 prompt 测试位置）：默认会话提示包含「验证」「完成」，且目录能取到 `session.continuation`、`session.closure`。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one dag`、`cargo make rust-test-one allowed_task_tools`
Expected: FAIL

- [ ] **Step 3: 实现**

- `default.md` 写编码代理纪律：持续执行直到目标完成、改动后必须构建/测试/运行验证、完成前核对完成标准、失败先诊断再修、无法完成时如实列出剩余项与原因、PowerShell 长命令注意超时与后台进程。
- `continuation.md` 模板占位符：`{{goal}}`、`{{completed}}`、`{{pending}}`、`{{last_failure}}`、`{{remaining_turns}}`、`{{segment_no}}`、`{{max_segments}}`；`closure.md` 要求核对未完成项并给出验证证据或明确列出剩余项。
- 注册两个新提示词（按内置提示词的现有注册方式添加到 `PromptCatalog`/`PromptStore`）。
- `common.md` 增加「完成前验证」「未完成如实列出」两条纪律；删除 `dag.md` 与 DAG 相关提示拼接。
- `task_mode.rs` 移除 `Dag`；`task_protocol.rs` 去掉 dag 分支与 `plan_dag` 暴露。
- 删除 `plan_dag.rs` 与 `TurnDagRunner`，更新 `tools/mod.rs`、`state.rs` 中工具注册及引用。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one task_mode`、`cargo make rust-test-one task_protocol`、`cargo make rust-test-one prompt`
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/core/src/prompts/builtin crates/core/src/task_mode.rs crates/api/src/task_protocol.rs crates/agent/src/tools crates/api/src/task_runtime.rs crates/api/src/state.rs
git commit -m "feat(core): add completion discipline prompts and converge task mode to todo"
```

---

### Task 5: 意图分类模型回退与不降级路由

**Files:**
- Modify: `crates/llm/src/provider.rs`（`resolve_or_default`）
- Modify: `crates/llm/src/intent/classifier.rs:172-176,242-246`（改用回退解析）
- Modify: `crates/api/src/state.rs`（构建意图路由相关解析）
- Modify: `crates/api/src/session.rs`（拆解不可用不再跳过任务协议/脚手架）
- Test: `crates/llm/src/provider.rs` 测试、`crates/api/src/session.rs` 测试

**Interfaces:**
- Consumes: `ProviderRegistry::resolve`、`ProviderRegistry::default_model_id`
- Produces:
  - `pub fn resolve_or_default(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>>`：配置 id 解析失败时 `log::warn!` 并用 `None` 重试默认模型；默认模型也不可用才返回错误。

- [ ] **Step 1: 写失败测试**

`provider.rs` 测试模块构造注册了默认模型的 `ProviderRegistry`（复用现有测试 helper），断言：
```rust
// 配置了不存在的模型 id，仍解析到默认模型
assert!(registry.resolve_or_default(Some("missing-model")).is_ok());
```
`session.rs` 测试：`unavailable_decomposition` / 零意图场景下，`prepare_turn` 产出的 `fast_messages` 用到的系统片段仍包含任务协议文本（或断言 `task_protocol_text` 被调用/包含纪律关键字）。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one resolve_or_default`
Expected: FAIL

- [ ] **Step 3: 实现**

- `provider.rs` 实现 `resolve_or_default`（在寄存器锁作用域内解析；不要重复加锁死锁）。
- `classifier.rs` 两处 `.resolve(self.model_id.as_deref())` 改为 `.resolve_or_default(...)`。
- `session.rs`：`resolve_turn_intents` 返回不可用时保留 `DecisionSource::Unavailable` 元数据但不再跳过任务协议/脚手架；确保 `prepare_turn_with_inputs` 与 `assemble_fast_messages` 在 `tools_enabled` 时始终注入 `task_protocol_text`（包括 `zero_intent`）。
- 保留 `intent_resolved` 事件结构。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one resolve_or_default`、相关 session 测试（如 `cargo make rust-test-one turn_path`、`cargo make rust-test-one intent`）
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/llm/src/provider.rs crates/llm/src/intent/classifier.rs crates/api/src/state.rs crates/api/src/session.rs
git commit -m "fix(intent): fall back to default model when classifier model is missing"
```

---

### Task 6: 会话统一接入 TurnHarness

**Files:**
- Modify: `crates/api/src/session.rs`（核心：`send_message_stream` / `run_stream_turn` / `send_message` / `execute_fast_*` / 移除 `execute_deep_*` 分支）
- Modify: `crates/api/src/turn_harness.rs`（如需辅助消息组装函数）
- Test: `crates/api/src/turn_harness.rs`、`crates/api/tests/session_send.rs`（按现有测试设施）

**Interfaces:**
- Consumes: `HarnessTracker`、`HarnessDecision`、`HarnessBudget`、`HarnessAppConfig`、`ToolLoop::run_stream` / `run_segment`、`StreamEvent::TurnLimitReached`、`PromptCatalog` 的 `session.continuation`/`session.closure` 模板、`DbTaskStateStore` / `session_task_state`。
- Produces:
  - `fn pending_todos(state: &AppState, session_id: &str) -> Vec<String>`（读 `session_task_state` 中 todo payload，返回 `pending`/`in_progress` 项；读不到返回空）。
  - `fn next_segment_messages(base: &[Message], briefing: &str) -> Vec<Message>`（在基础消息后追加续跑 user 消息，保留系统提示）。
  - `async fn execute_harness_streaming(state: &AppState, app_handle: &Ui, turn: &PreparedTurn) -> Result<String>`
  - `async fn execute_harness_non_streaming(state: &AppState, turn: &PreparedTurn) -> Result<String>`

- [ ] **Step 1: 写失败测试**

在 `turn_harness.rs` 测试：
- `next_segment_messages` 保留 system 消息并追加 briefing 为最后一条 user 消息。
- `pending_todos` 相关：若函数放在 `turn_harness.rs` 且接受 `&str` payload，写测试解析 `{"kind":"todo","todos":[{"id":"1","content":"跑测试","status":"pending"},{"id":"2","content":"改代码","status":"completed"}]}` → 返回 `["跑测试"]`。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one pending_todos`、`cargo make rust-test-one next_segment_messages`
Expected: FAIL

- [ ] **Step 3: 实现流式/非流式统一入口**

`session.rs`：
- `send_message_stream` 的主路径不再按 `turn.path` 分支：去掉 `PathSelection::Deep/Orchestrate` 与 Fast 升级 deep 的分支，统一 `execute_harness_streaming(state, ui, &turn)`；`run_stream_turn` 中 `plan_id` 分支保留接口但改为调用计划目标入口（Task 7 完成迁移，可先保留到 Task 7）。
- `execute_harness_streaming`：
  1. `let budget = state.config.read().await.harness.to_budget()` 或从可用配置源读取（按 `AppState` 现有 config 读取方式）；`HarnessTracker::new(turn.user_content.clone(), budget)`。
  2. 段循环：每段用 `ToolLoop::new(state.providers.clone(), state.tools.clone())` 配置现有 builder（`with_trace`、`with_workspace`、`with_session_id`、`with_policy`、`with_subagent_agents`、`with_task_extras`、`with_max_iterations(budget.per_segment_turns)`），调用 `run_stream`，复用旧 `execute_fast_streaming` 的事件处理（Content emit + 累积、ToolCall/ToolResult persist+emit+log、`ToolResult.is_error` 计数、记录 `turns_used` 为 ToolCall 数或 `per_segment_turns` 上限）。
  3. 段结束（`Done`）：构造 `SegmentSummary`（`TurnLimitReached` → `SegmentEnd::HitTurnLimit`；`Error` → `SegmentEnd::Failed`；其余 `Completed`；`pending_todos` 由 `pending_todos(state, &turn.session.id)` 提供），调用 `tracker.on_segment(&summary, elapsed_secs)`。
  4. 按决策执行：`Continue` / `Closure` → 读取 `session.continuation`/`session.closure` 模板并 `build_continuation_briefing`，追加 `next_segment_messages`，emit `execution_log`（`续跑 {segment_no}/{max_segments}：...`）与 `emit_phase(app_handle, "thinking")`，继续下一段；`Finish { text, completed }` → 若文本非空且未流式输出则 emit_content，记录日志，返回文本；`Abort { error }` → 返回 `Err(AppError::Provider(error))`。
  5. 段间累计最终文本（若 Finish 的 text 已流式输出则避免重复 emit；最终 assistant 消息使用累计文本或 Finish 文本）。
- `send_message` 非流式：用 `execute_harness_non_streaming` 同样段循环（`run_segment`），复用相同决策与收尾逻辑，不推流事件。
- 移除 `resolve_max_iterations` 硬上限使用（保留函数可删）与 `FAST_ESCALATE_AFTER_FAILURES` / `ToolFailureStreak`。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo make rust-test-one next_segment_messages`、`cargo make rust-test-one pending_todos`、`cargo make rust-test-one session_send`（或对应集成测试）
Expected: PASS

- [ ] **Step 5: 提交**

```bash
git add crates/api/src/session.rs crates/api/src/turn_harness.rs
git commit -m "feat(api): unify turn execution through turn harness with auto-continuation"
```

---

### Task 7: 移除旧执行链路并清理契约

**Files:**
- Delete: `crates/agent/src/orchestrator/runtime.rs`、`runtime/`、`agent.rs`、`dispatcher.rs`、`task_graph.rs`、`event_bridge.rs`、`crates/agent/src/critic/`（或其中仅旧链路使用的部分）
- Delete: `crates/agent/src/workers/` 中执行实现（`kernel.rs`、`thinker.rs`、`code_explorer.rs`、`code_editor.rs`、`shell.rs`、`web.rs`、`memory.rs`、`mcp_bridge.rs`、`mod.rs` 中执行 trait）；保留并迁移 `agent_def.rs`、`profile.rs`、`output.rs` 等被角色目录/人设引用的元数据到 `crates/agent/src/agents_catalog.rs`（或保留路径并更新引用）
- Delete: `crates/api/src/orchestrate.rs` 及 `crates/server/src/methods/orchestrate.rs` 对应入口（同步 protocol 方法注册与前端调用若存在）
- Modify: `crates/api/src/task_runtime.rs`（移除 `TurnDagRunner`，保留 `DbTaskStateStore`）
- Modify: `crates/api/src/intent_plan.rs`（`execute_plan` 改为读取已确认计划并构造目标调用 session harness；移除对 `ExecutionRuntime`/`run_deep_turn` 的依赖）
- Modify: `crates/api/src/session.rs`（删除 `execute_fast_streaming` 旧逻辑中遗留的 `execute_deep_streaming`、`run_deep_turn`、`plan_deep_turn`、`execute_planned_turn` 的旧实现，保留计划入口转发到 harness）、`crates/api/src/state.rs`（移除 worker 注册）、`crates/api/src/lib.rs`/`crates/agent/src/lib.rs` 模块声明
- Modify: `crates/feature`/`crates/api` 中引用 `workers::agent_def`、`orchestrator` 的导入（如 `crates/api/src/agents.rs`、`crates/api/src/intent.rs`、`crates/features/src/agents/*`、`crates/agent/src/tools/policy.rs`、`crates/api/src/subagent_runner.rs`）
- Delete: `crates/core/src/prompts/builtin/planner/` 及 worker 提示文件（如无其他引用）
- Test: `crates/api/tests/session_send.rs`、`crates/api/tests/agents_catalog.rs`、`crates/api/tests/turn_intent_flow.rs`、`crates/agent` 相关测试

**Interfaces:**
- Consumes: Task 6 的 `execute_harness_*`、Task 4 的 `TaskMode::{Auto, Todo}`、Task 4 提示词目录
- Produces: 无旧执行器导出；`agent_api::intent_plan::execute_plan` 保持签名 `async fn execute_plan(state: &AppState, session_id: &str, plan_id: &str) -> Result<String>`，内部通过 harness 执行已确认计划内容。

- [ ] **Step 1: 写失败测试（迁移后的行为）**

- `session_send.rs` 中 `execute_plan_reuses_decompose_turn` / `execute_plan_rejects_non_pending_plan` 调整为通过 harness 路径断言（保留明确失败断言与成功执行断言）。
- 新增/调整测试：`orchestrate.rs` 入口移除后用 `cargo make rust-check` 暴露引用；`agents_catalog` 测试验证角色目录仍可读取。

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo make rust-test-one execute_plan_reuses_decompose_turn`
Expected: FAIL（仍走旧 runtime 或接口未迁移）

- [ ] **Step 3: 删除旧执行器并更新引用**

1. 先建立 `agents_catalog.rs` 迁移 `agent_def`/`profile`/`output`，把 `crates/agent/src/lib.rs` 的 `pub mod workers` 改为按需导出，更新所有外部导入。
2. 删除 `orchestrator` 执行文件与模块声明，删除 `orchestrate.rs`、`task_runtime` 的 `TurnDagRunner`、`plan_dag` 遗留引用；`tools/policy.rs` 只保留权限策略所需的本地类型。
3. `intent_plan::execute_plan` 改为读取计划（`load_confirmable_plan`）后拼接「原始目标 + 计划步骤摘要」为 `content`，调用 session 统一回合入口（复用统一 harness，保持 `turn_id` 复用与 assistant 消息落库）；不再调用 `execute_planned_turn`/`ExecutionRuntime`。
4. 删除 `session.rs` 中遗留 `execute_deep_streaming`、`run_deep_turn`、`plan_deep_turn`、`execute_planned_turn`、`DeepAttempt`、`DeepFailureAction`、`spawn_progress_forwarder` 等未使用代码及 import；清理未使用提示文件。
5. 按 grep 逐个更新 `orchestrator`/`workers`/`orchestrate` 引用；前端若有 `orchestrate` IPC 调用则保留接口不存在时的降级或按现有命令注册清理（以 `ui-typecheck` 与测试通过为准）。

- [ ] **Step 4: 运行验证**

Run: `cargo make rust-check`、`cargo make rust-clippy`
Expected: PASS（无未使用代码/警告）

Run: `cargo make rust-test`、`cargo make ui-typecheck`、`cargo make ui-test`、`cargo make docs-check`
Expected: PASS；若 `cargo make ui-lint` 可跑也运行。

- [ ] **Step 5: 提交**

```bash
git add -A
git commit -m "refactor: remove legacy orchestration executors and unify turn entry"
```
