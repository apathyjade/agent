# 任务看板实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 `docs/tasks/BOARD.md` 建立唯一任务库，并提供 `board-check` / `board-archive` 两个校验与归档脚本。

**Architecture:** 两个零依赖 Node ESM 脚本，解析纯 Markdown 列表；解析与校验逻辑导出为纯函数（注入 `io` 便于测试），CLI 只做参数与真实 fs 接线；`board-check` 兼做 `tasks.md` 进度回写（`--fix-progress`）。

**Tech Stack:** Node 18+ ESM、`node:test` + `node:assert/strict`、cargo-make。

**Spec:** `docs/design/2026-12-04-task-board-design.md`

> 实施记录（2026-12-04）：全部步骤完成，验证通过；提交合并为 `eb6646b`。
> 后续变更：同日改为「一任务一文件 + Obsidian Bases」，本计划的单文件 `BOARD.md` 方案已被 v2 取代，见 `docs/design/2026-12-04-task-board-design.md`。

## Global Constraints

- 不引入任何 npm 依赖；脚本用 `node:test` 自测。
- 列名与顺序固定：`待办` / `进行中` / `待验收` / `已完成（本周）`。
- 卡片一行，禁止子项缩进；`- [x]` 只允许出现在「已完成（本周）」。
- 相对链接以 `docs/tasks/BOARD.md` 为基准解析。
- 注释与输出用简体中文；标识符用英文。

## Review Focus

- `BOARD.md` 为空或只有列标题时，`board-check` 不得报错（新建仓库要能通过）。
- 卡片标题里含 ` — ` 之外的分隔符（如半角连字符 `-`）时，字段解析不得误切。
- `req` 链接带锚点（`../prd/x.md#验收`）时应只校验文件部分。
- `dep` 指向已归档的卡时不报「不存在」。
- `tasks.md` 不存在或 change 未创建时，进度不得被清空为 `0/0`。

---

### Task 1: `board-check` 解析与校验

**Files:**
- Create: `scripts/board-check.mjs`
- Test: `scripts/board-check.test.mjs`

**Interfaces:**
- Produces:
  - `parseBoard(text) -> { columns: { name, cards: Card[] }[], issues: Issue[] }`
  - `Card = { checked: boolean, title: string, req: string|null, id: string|null, deps: string[], change: string|null, progress: string|null, indent: boolean, lineNo: number }`
  - `Issue = { lineNo: number, message: string }`
  - `validateBoard(board, io) -> { errors: Issue[], warnings: Issue[] }`
  - `io = { linkExists(target: string): boolean, hasChange(name: string): boolean, readTasks(name: string): string|null, archivedChange(name: string): boolean }`
  - `syncProgress(text, readTasks) -> { text: string, changed: boolean }`
  - CLI: `node scripts/board-check.mjs [--fix-progress]`，有 error 时 `process.exitCode = 1`

- [x] **Step 1: 写失败测试** `scripts/board-check.test.mjs`

覆盖：四列解析与字段提取；空看板通过；`- [x]` 错列；缺 `req`；`req` 带锚点；`req` 目标不存在；子项缩进；`id` 重复；`dep` 不存在；`dep` 指向未完成卡 → warning；`dep` 指向已归档 → 不报错；`change` 不存在且未归档 → error；`syncProgress` 把 `0/0` 更新为 `3/7` 且幂等。

- [x] **Step 2: 运行确认失败**

Run: `node --test scripts/board-check.test.mjs`
Expected: FAIL（`Cannot find module .../board-check.mjs`）

- [x] **Step 3: 实现** `scripts/board-check.mjs`

按 `Interfaces` 导出纯函数；`main()` 用真实 fs 构造 `io`（`docs/tasks/BOARD.md` 为基准解析相对链接，`linkExists` 去掉 `#anchor` 后 `existsSync`）。

- [x] **Step 4: 运行确认通过**

Run: `node --test scripts/board-check.test.mjs`
Expected: PASS，全部用例通过

- [x] **Step 5: 提交**

```bash
git add scripts/board-check.mjs scripts/board-check.test.mjs
git commit -m "feat(docs): add board-check script with tests"
```

---

### Task 2: `board-archive`

**Files:**
- Create: `scripts/board-archive.mjs`
- Test: `scripts/board-archive.test.mjs`

**Interfaces:**
- Produces:
  - `splitCompleted(text) -> { board: string, completed: Card[], archivedLines: string[] }`
  - `mergeArchive(existing: string, lines: string[], month: string) -> string`
  - CLI: `node scripts/board-archive.mjs [--month YYYY-MM]`，无卡片时打印「无已完成卡片」并退出 0

- [x] **Step 1: 写失败测试**

覆盖：无已完成卡 → 看板原样、`archivedLines` 为空；有卡 → 从看板移除且出现在归档行；`mergeArchive` 对已有月份的归档文件追加到末尾、不重复写标题；`- [x]` 与未勾卡混排时只搬 `- [x]`。

- [x] **Step 2: 运行确认失败**

Run: `node --test scripts/board-archive.test.mjs`
Expected: FAIL（模块不存在）

- [x] **Step 3: 实现** `scripts/board-archive.mjs`

归档行格式：`- [x] <标题> — <req> — change:<name> (7/7) — 归档 YYYY-MM-DD`；卡片行里已有的字段原样保留，仅把 `n/m` 改写成 `(n/m)`。

- [x] **Step 4: 运行确认通过**

Run: `node --test scripts/board-archive.test.mjs`
Expected: PASS

- [x] **Step 5: 提交**

```bash
git add scripts/board-archive.mjs scripts/board-archive.test.mjs
git commit -m "feat(docs): add board-archive script with tests"
```

---

### Task 3: 看板骨架与 cargo-make 任务

**Files:**
- Create: `docs/tasks/BOARD.md`、`docs/tasks/archive/.gitkeep`
- Modify: `Makefile.toml`（新增两个任务，`docs-check` 追加 `board-check`）
- Test: `docs/tasks/BOARD.md` 自身

**Interfaces:**
- Consumes: `scripts/board-check.mjs`、`scripts/board-archive.mjs` 的 CLI

- [x] **Step 1: 建骨架**

`BOARD.md`：标题 + 一行用法说明 + 四个列标题，列下留空。

- [x] **Step 2: 加任务**

```toml
[tasks.board-check]
description = "校验任务看板格式与链接（含 tasks.md 进度核对）"
category = "docs"
script = ["node scripts/board-check.mjs"]

[tasks.board-archive]
description = "把已完成卡片归档到 docs/tasks/archive/YYYY-MM.md"
category = "docs"
script = ["node scripts/board-archive.mjs"]
```

`docs-check` 的 `script` 数组追加 `"node scripts/board-check.mjs"`。

- [x] **Step 3: 验证**

Run: `cargo make board-check`
Expected: 退出码 0，输出「0 张卡片，无问题」
Run: `cargo make docs-check`
Expected: 三个检查全部通过

- [x] **Step 4: 提交**

```bash
git add docs/tasks Makefile.toml
git commit -m "feat(docs): add task board skeleton and make tasks"
```

---

### Task 4: 文档同步

**Files:**
- Modify: `docs/agents/business.md`（新增「任务看板」小节）、`AGENTS.md`（命令表两行）、`docs/design/2026-12-04-task-board-design.md`（状态改为已实施）

- [x] **Step 1: business.md 增小节**：PRD → 拆分 → 看板 → change → 归档 的六步流程，三行命令。
- [x] **Step 2: AGENTS.md 命令表** 加 `cargo make board-check` / `cargo make board-archive`。
- [x] **Step 3: 验证**

Run: `cargo make board-check`、`node --test scripts/`
Expected: 全通过

- [x] **Step 4: 提交**

```bash
git add AGENTS.md docs/agents/business.md docs/design/2026-12-04-task-board-design.md
git commit -m "docs: document task board workflow"
```
