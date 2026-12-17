# 会话轮次展示聚合与子代理事件隔离 Implementation Plan

**Goal:** 会话页按轮折叠展示，连续工具合并集合卡，子代理事件不串主会话，默认回合预算调大。

**Architecture:** 后端 `StreamChunk` 增加可选 `session_id` 并在流式发射时写入；前端过滤非当前会话分片；`sessionTimeline.ts` 新增 `groupConsecutiveTools` / `buildTurnBlocks` 纯函数；新增 `ToolGroupCard`、`TurnActivity` 组件并由 `ChatArea`、`SubagentDetailView` 使用；`HarnessAppConfig` / `HarnessBudget` 默认值改为 40/5/200。

**Spec:** `openspec/changes/turn-activity-display/specs/session-activity/spec.md`

## Global Constraints
- TDD：先写失败测试再实现。
- 注释用简体中文；前端不用 `as any` / `@ts-ignore`。
- 命令用 `cargo make <task>`，禁止 `git push`。

## Review Focus
- 缺 `session_id` 的旧分片不得被误丢。
- 活动区默认折叠且不泄露工具结果文本。
- 子会话流不改变主会话 `streamingContent` / `activeToolCalls` / `currentPhase`。
- `subagent` 详情轮询在 `running=false` 时不得启动、卸载时清理定时器。

### Task 1: 后端 StreamChunk 会话隔离与预算默认值
- 文件：`crates/core/src/ipc.rs`、`crates/api/src/session.rs`、`crates/api/src/config.rs`、`crates/api/src/turn_harness.rs`
- 步骤：补 `session_id` 字段与序列化/发射测试（先红）→ 实现 → 改默认预算并更新默认值测试 → `cargo make rust-check` 与相关测试通过。

### Task 2: 前端轮次聚合纯逻辑与分片过滤
- 文件：`types/index.ts`、`store/streamChunk.ts`、`components/session/sessionTimeline.ts`
- 步骤：补流分片过滤与聚合单测（先红）→ 实现 `groupConsecutiveTools` / `buildTurnBlocks` → `cargo make ui-test-one sessionTimeline.test.ts`、`streamChunk.test.ts` 通过。

### Task 3: 前端组件（ToolGroupCard / TurnActivity / ChatArea / SubagentDetailView）
- 文件：`components/session/{ToolGroupCard.tsx,TurnActivity.tsx,ChatArea.tsx,SubagentDetailView.tsx}` 及对应测试
- 步骤：组件测试先红 → 实现 → `cargo make ui-typecheck` / `ui-lint` / `ui-test` 通过。

### Task 4: 全量验证与收尾
- `cargo make ui-test`、`ui-typecheck`、`ui-lint`、`docs-check`、`board-check`、`flow-check`，相关 rust 测试通过；更新 `tasks.md`、任务卡 `verified`，归档。
