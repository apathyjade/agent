# 会话后台进程面板 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 后台进程列表从工具与管理页挪到会话输入区，只显示本会话运行中的进程并可关闭；`shell_output` 的 `id` 收为必填。

**Architecture:** 复用现有进程表 `ShellProcesses`、RPC `shell.list_processes` / `shell.kill_process` 与事件 `shell_process_changed`；前端新组件 `SessionShellProcessBar` 读 `shellProcessSlice`，按 `currentSession.id` 过滤。Rust 侧只收紧 `shell_output` 参数。

**Tech Stack:** Rust（rig 0.46 Tool trait / serde）、React 19 + Zustand + antd 6 + Tailwind、Vitest。

**Spec:** `docs/superpowers/specs/2026-12-17-session-shell-process-panel-design.md`

## Global Constraints

- 注释、文档用简体中文；标识符、错误 Display、RPC/事件名保持英文。
- 禁止 `unwrap` / `expect`（clippy）；只用 `cargo make <task>`，禁止裸 `cargo` / `pnpm` / `npx`。
- 禁止 `git push`；每个任务结束只做本地 `commit`。
- `shell_kill`、`shell` 后台启动、RPC、事件一律不动。

## Review Focus

1. 列表只显示 `session_id === currentSession.id` 且 `status.state === 'running'` 的进程；其他会话、已退出进程不可见。
2. 无运行中进程时不渲染入口；进程退出后入口随之消失。
3. `shell_output` 缺 `id` → 参数反序列化失败（模型能看到明确错误）；带 `id` 的增量读取、`offset` 语义不变。
4. 管理页不再有全局面板，且没有残留 import/测试。

---

### Task 0: 建卡与 change 记录

**Files:**
- Create: `docs/prd/session-shell-process-panel.md`
- Create: `docs/tasks/items/session-shell-process-panel.md`
- Create: `openspec/changes/session-shell-process-panel/{proposal,design,tasks}.md`

- [x] **Step 1: 建 PRD 与看板卡**（`status: 进行中`，挂 `change:`）
- [x] **Step 2: 建 OpenSpec change**（`grade: small`）
- [ ] **Step 3: 校验**

Run: `cargo make board-check && cargo make flow-check`
Expected: 通过。

---

### Task 1: `shell_output` 参数收紧（Rust, TDD）

**Files:**
- Modify: `crates/agent/src/tools/shell_control.rs`

- [ ] **Step 1: 先写失败测试**：新增 `shell_output_requires_id`（`serde_json::from_value::<ShellOutputArgs>(json!({}))` 必须 `is_err()`）；既有测试改为构造 `id: "bg-x".to_string()`。
- [ ] **Step 2: 跑测试确认失败**：`cargo make rust-test-one shell_output`
- [ ] **Step 3: 实现**：`ShellOutputArgs.id: String`；`call` 删 `match args.id` 分支；删 `render_list` 与 `ProcessInfo` import；描述改「查看后台 shell 进程输出与状态」。
- [ ] **Step 4: 跑测试确认通过**：`cargo make rust-test-one shell_output`
- [ ] **Step 5: commit**（本地）

---

### Task 2: 会话后台进程入口（前端, TDD）

**Files:**
- Create: `crates/desktop/frontend/src/components/session/SessionShellProcessBar.tsx`
- Create: `crates/desktop/frontend/src/components/session/__tests__/SessionShellProcessBar.test.tsx`
- Modify: `crates/desktop/frontend/src/components/session/ChatArea.tsx`（输入区，`ToolApprovalBar` 上方）

- [ ] **Step 1: 先写失败测试**（mock `api/rpc` 与 `@tauri-apps/api/event`，setState `currentSession`/`processes`）：
  - 无运行中进程 → 不渲染入口；
  - 其他会话的 running 进程 → 不渲染；
  - 本会话 running 进程 → 显示入口与命令，展开后点「关闭」→ 调 `shell.kill_process`；
  - 已退出进程 → 不渲染。
- [ ] **Step 2: 跑测试确认失败**：`cargo make ui-test-one src/components/session/__tests__/SessionShellProcessBar.test.tsx`
- [ ] **Step 3: 实现组件**：mount 时 `loadProcesses` + 订阅 `shell_process_changed`；过滤 `session_id === currentSession?.id && status.state === 'running'`，按 `started_at_ms` 排序；折叠条（Terminal 图标 + 数量 + chevron），展开为小列表（命令、pid、关闭按钮，kill 中禁用）。
- [ ] **Step 4: 接入 `ChatArea`**：`<SessionShellProcessBar />` 放在 `<ToolApprovalBar />` 上方。
- [ ] **Step 5: 跑测试确认通过**
- [ ] **Step 6: commit**（本地）

---

### Task 3: 移除管理页全局面板

**Files:**
- Delete: `crates/desktop/frontend/src/components/management/ShellProcessPanel.tsx`
- Delete: `crates/desktop/frontend/src/components/management/__tests__/ShellProcessPanel.test.tsx`
- Modify: `crates/desktop/frontend/src/components/management/ToolManagerPage.tsx`（删 import 与「后台进程区块」，`ToolManagerPage.tsx:285-291`）

- [ ] **Step 1: 删除组件与旧测试，清理 ToolManagerPage**
- [ ] **Step 2: 跑前端测试与类型检查**：`cargo make ui-test && cargo make ui-typecheck`
- [ ] **Step 3: commit**（本地）

---

### Task 4: 验证与收尾

- [ ] **Step 1: 全量验证**

Run: `cargo make rust-clippy && cargo make ui-typecheck && cargo make rust-test-one shell_output && cargo make ui-test-one src/components/session/__tests__/SessionShellProcessBar.test.tsx && cargo make docs-check`
Expected: 全部通过。

- [ ] **Step 2: 勾选 `openspec/changes/session-shell-process-panel/tasks.md`，`cargo make board-check`，本地 commit**
