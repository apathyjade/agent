# 意图强制工具调用与领域锁定 Implementation Plan

> **状态：进行中**
> **设计：** `docs/design/2026-12-05-intent-tool-binding-design.md`

**目标：** 每轮路由改为强制工具调用返回结构化意图；意图只按 `turn_id` 落库、不写会话；会话领域必须在第一条消息前选定，发出首条消息后不可修改。

## 约束

- 命令只用 `cargo make <task>`；注释中文、IPC 名英文；禁止 `unwrap`/`expect`（测试除外）、`as any`。
- TDD：先失败测试再实现。
- 三个 lane 写作用域互不重叠：llm / core+api / frontend。

## 契约

- `ProviderBox::call_tool(preamble, prompt, tool, schema, force) -> Result<Value>`；`force=false` 用 `ToolChoice::Auto`。
- 工具名 `bind_turn_intent`，参数 `{ intents: [{ intent_id, instruction, confidence }] }`；`intent_id` 必须属于本回合候选。
- `session_turn_logs.intent_json TEXT`（迁移）。
- 发送首条消息时领域为空 → `AppError::InvalidInput("intent domain must be selected before the first message")`。
- 已有消息后修改领域 → `AppError::InvalidInput("intent domain is locked after the first message")`。
- 新会话不再自动绑定全局 active 领域。

## 任务

### T1 llm：工具调用通道
Files: `crates/llm/src/provider.rs`、`crates/llm/src/rig.rs`
Test: `crates/llm/src/rig.rs` 或 classifier 内 fake provider；`cargo make rust-test-one-pkg agent-llm call_tool`

### T2 llm：分类器改用工具调用
Files: `crates/llm/src/intent/classifier.rs`、`crates/llm/src/intent/router.rs`
Test: fake provider 返回 tool args；候选外 id 被丢弃；`force` 失败降级 `Auto`；再失败回退旧解析

### T3 core：turn 意图落库
Files: `crates/core/src/db/repository.rs`、`crates/core/src/db/turn_logs.rs`（如有）
Test: `cargo make rust-test-one-pkg agent-core turn_intent`

### T4 api：领域必选与锁定
Files: `crates/api/src/session.rs`、`crates/api/src/intent.rs`
Test: 无领域发送被拒；有消息后改领域被拒；新会话不自动绑定；`cargo make rust-test-one-pkg agent-api intent_domain`

### T5 frontend：领域选择与锁定
Files: `crates/desktop/frontend/src/components/session/SessionIntentSelector.tsx`、`ChatInput.tsx`、`store/sessionSlice.ts`
Test: 无领域时发送被拦截并提示；首条消息后选择器只读

## 验证

- `cargo make rust-check`
- `cargo make rust-test-one-pkg agent-llm <name>` / `agent-core` / `agent-api`
- `cargo make ui-typecheck` + 相关 `ui-test-one`
