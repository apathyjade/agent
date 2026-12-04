# 工作流阶段门 Implementation Plan

> **状态：已实施**（2026-12-04，分支 `feat/workflow-gates`；Task 1–5 全部完成）。

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给六阶段工作流装上可机读的判定：change 分级 + 分级产物校验 + 卡面状态校验 + 一次归档动作。

**Architecture:** 两个零依赖 Node 脚本分工：`board-check.mjs` 管卡面（已有 `req/id/dep/change` 解析，加 4 条状态规则），新增 `flow-check.mjs` 管 change 侧（grade、分级产物、归档重名、豁免清单）。`change-archive.mjs` 复用两者导出的函数，把 change 目录移进 `archive/`。既有 24 个 change 走一次性豁免清单。

**Tech Stack:** Node 24 内置模块（`node:fs` / `node:path` / `node:test`），cargo-make 任务入口。

**Spec:** `docs/design/2026-12-04-workflow-gates-design.md`

## Global Constraints

- 所有命令经 `cargo make`；禁止裸 `node scripts/...`（计划里的 `node --test` 只用于单走一个测试文件，最终必须由 `cargo make board-test` 覆盖）。
- AI 只做本地 `commit`，禁止 `git push`。
- 脚本零第三方依赖，只用 `node:` 内置模块。
- 注释与输出用简体中文；标识符、字段名保持英文。
- 不修改、不迁移既有 24 个 change 的文件；只写豁免清单。
- 脚本只读既有文件，除 `change-archive`（移动目录）与 `board-check --fix-progress`（已有）外不得落盘。

## Review Focus

- **空 `docs/tasks/items/`**（当前就是 0 张卡）：`board-check` 必须仍打印 `任务：0 个，0 个错误` 并 exit 0，不能因无卡报错。
- **`openspec/changes/archive/` 下的嵌套目录**：`flow-check` 列举在途 change 时必须跳过 `archive`，否则把归档目录当作 change 校验。
- **无 `flow-legacy.txt` 的仓库**：文件缺失应视为空清单而不是崩溃（旧分支/新 clone）。
- **`tasks.md` 无复选框**：`待验收` 判定不能沉默放行（`total === 0` 视为无法判定完成，报错）。
- **frontmatter 里的 `#`**：`verified`、`grade` 值不加引号也不能被当注释（现有解析器不支持行内注释，值里含 `#` 属于值）。
- **Windows 路径**：错误信息里的文件前缀统一走 `relative()`，不得硬编码 `/` 或 `\`。

---

### Task 1: 卡面状态规则（board-check B1–B4）+ PRD frontmatter

**Files:**
- Modify: `scripts/board-check.mjs:113-174`（`validateTasks`）、`:209-278`（`main` 接线）
- Test: `scripts/board-check.test.mjs:31-40`（`io` 夹具）、文末新增 5 个 `test()`
- Modify: `docs/prd/mcp-management-v3.md`、`docs/prd/mcp-workflow-v2.md`、`docs/prd/persona.md`（第 1 行前插 frontmatter）

**Interfaces:**
- Consumes: 现有 `countTasks(tasksText) -> {total, done}`、`parseFrontmatter`、`readTaskFile`。
- Produces: `validateTasks(items, io)` 的 `io` 新增两个键——`reqStatus(item, req) -> string | null`（PRD 的 `status` 字段值）、`tasksOf(change) -> string | null`（该 change 的 `tasks.md` 全文）。`change-archive`（Task 3）不直接调用它们。

- [ ] **Step 1: 写失败测试**

在 `scripts/board-check.test.mjs` 的 `io()` 夹具里补默认值：

```js
    reqStatus: () => 'approved',
    tasksOf: () => '- [x] 甲\n- [x] 乙\n',
```

文末追加：

```js
test('进行中缺 change 报错', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 进行中', 'req: "[[prd/x]]"'])]), /必须填 change/);
});

test('待验收缺 verified 报错', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 待验收', 'req: "[[prd/x]]"', 'change: c'])]), /必须填 verified/);
});

test('verified 必须是 7–40 位十六进制', () => {
  assert.match(errorsOf([mk(['type: task', 'status: 已完成', 'req: "[[prd/x]]"', 'verified: abc'])]), /7–40 位十六进制/);
});

test('PRD 未 approved 时挂卡报错', () => {
  const stub = io({ reqStatus: () => 'draft' });
  assert.match(errorsOf([mk(['type: task', 'status: 待办', 'req: "[[prd/x]]"'])], stub), /PRD 状态必须是 approved/);
});

test('待验收要求关联 change 的 tasks.md 全勾', () => {
  const card = mk(['type: task', 'status: 待验收', 'req: "[[prd/x]]"', 'change: c', 'verified: 0123abc']);
  assert.match(errorsOf([card], io({ tasksOf: () => '- [x] 甲\n- [ ] 乙\n' })), /还有 1 项未勾/);
  assert.equal(errorsOf([card], io({ tasksOf: () => '- [x] 甲\n- [x] 乙\n' })), '');
  assert.match(errorsOf([card], io({ tasksOf: () => '没有复选框\n' })), /没有可勾项/);
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make board-test`
Expected: FAIL，5 个新用例里前 4 个断言不匹配，第 5 个同样不匹配（实现尚不存在）。

- [ ] **Step 3: 在 `validateTasks` 加四条规则**

在 `scripts/board-check.mjs` 顶部常量区加：

```js
const NEEDS_CHANGE = ['进行中', '待验收'];
const NEEDS_VERIFIED = ['待验收', '已完成'];
const VERIFIED_RE = /^[0-9a-f]{7,40}$/i;
```

在 `validateTasks` 里 `if (data.change && ...)` 之后插入：

```js
    if (NEEDS_CHANGE.includes(data.status) && !data.change) {
      at(`status 为「${data.status}」必须填 change（指向 openspec/changes/<name>）`);
    }
    if (NEEDS_VERIFIED.includes(data.status)) {
      if (!data.verified) {
        at(`status 为「${data.status}」必须填 verified（验收提交 sha）`);
      } else if (!VERIFIED_RE.test(String(data.verified))) {
        at(`verified 必须是 7–40 位十六进制 sha，当前为「${data.verified}」`);
      }
    }
    if (data.req && io.reqExists(item, data.req)) {
      const reqStatus = io.reqStatus(item, data.req);
      if (reqStatus !== 'approved') {
        at(`PRD 状态必须是 approved，当前为「${reqStatus ?? '缺失'}」`);
      }
    }
    if (data.status === '待验收' && data.change) {
      const tasksText = io.tasksOf(data.change);
      if (tasksText === null) {
        at(`无法读取 change 的 tasks.md：${data.change}`);
      } else {
        const { total, done } = countTasks(tasksText);
        if (total === 0) at(`change ${data.change} 的 tasks.md 没有可勾项，无法判定完成`);
        else if (done < total) at(`change ${data.change} 的 tasks.md 还有 ${total - done} 项未勾，不能进待验收`);
      }
    }
```

- [ ] **Step 4: 在 `main` 里接线**

把 `main()` 中的 `reqExists` 闭包改为先算路径、再派生两个 IO：

```js
  const reqPath = (item, req) => {
    const wiki = /^\[\[([^\]|]+)(\|[^\]]*)?\]\]$/.exec(req);
    if (wiki) {
      const target = wiki[1].endsWith('.md') ? wiki[1] : `${wiki[1]}.md`;
      return resolve(docsRoot, target);
    }
    return resolve(dirname(item.file), req);
  };

  const reqExists = (item, req) => existsSync(reqPath(item, req));
  const reqStatus = (item, req) => {
    const file = reqPath(item, req);
    if (!existsSync(file)) return null;
    return readTaskFile(file, readFileSync(file, 'utf8')).data.status ?? null;
  };
```

并把 `validateTasks(items, {...})` 的对象补上 `reqStatus, tasksOf: readTasks,`。

- [ ] **Step 5: 跑测试确认通过**

Run: `cargo make board-test`
Expected: PASS（含既有 29 例，若有旧用例因新规则失败，说明旧夹具用了 `进行中/待验收` 但缺字段——按新规则改夹具，不改规则）。

- [ ] **Step 6: 给 3 篇 PRD 补 frontmatter**

三篇各自在第 1 行 `#` 标题之前插入：

```md
---
status: approved
date: 2026-12-04
---
```

- [ ] **Step 7: 验证真实仓库**

Run: `cargo make board-check`
Expected: `任务：0 个，0 个错误，0 个警告`，exit 0。

- [ ] **Step 8: Commit**

```bash
git add scripts/board-check.mjs scripts/board-check.test.mjs docs/prd
git commit -m "feat(board): enforce card status rules and PRD approval"
```

---

### Task 2: flow-check（change 侧分级校验）

**Files:**
- Create: `scripts/flow-check.mjs`
- Create: `scripts/flow-check.test.mjs`
- Create: `openspec/flow-legacy.txt`（24 行，一 change 名一行）
- Modify: `Makefile.toml`（新增 `[tasks.flow-check]`；`[tasks.board-test]` 的 script 加 `scripts/flow-check.test.mjs`）

**Interfaces:**
- Consumes: `parseFrontmatter`（`./board-check.mjs`）。
- Produces:
  - `export const GRADES = ['small', 'standard', 'large']`
  - `export function gradeOf(proposalText) -> { grade: string | null, error: string | null }`（`proposalText` 为 `null` 表示文件不存在）
  - `export function checkChangeArtifacts(grade, files) -> string[]`，`files = { tasks: string | null, design: string | null, specs: string[] }`，`specs` 是 `specs/**/spec.md` 的文本数组
  - `export function selectActive(names, legacy) -> string[]`
  - `export function staleLegacy(legacy, inFlightNames) -> string[]`

- [ ] **Step 1: 写失败测试**

`scripts/flow-check.test.mjs`：

```js
import test from 'node:test';
import assert from 'node:assert/strict';

import { GRADES, checkChangeArtifacts, gradeOf, selectActive, staleLegacy } from './flow-check.mjs';

const ok = { tasks: '- [ ] 甲\n', design: null, specs: [] };
const design = ['# 设计', ...Array.from({ length: 12 }, (_, i) => `- 行 ${i}`)].join('\n');

test('gradeOf 识别合法分级', () => {
  assert.deepEqual(gradeOf('---\ngrade: small\n---\n'), { grade: 'small', error: null });
});

test('gradeOf 报缺 grade 与非法值', () => {
  assert.match(gradeOf('---\ntype: x\n---\n').error, /缺 grade/);
  assert.match(gradeOf('---\ngrade: tiny\n---\n').error, new RegExp(GRADES.join('|')));
});

test('gradeOf 报缺 frontmatter 与缺 proposal', () => {
  assert.match(gradeOf('# 无 frontmatter\n').error, /缺少 frontmatter/);
  assert.match(gradeOf(null).error, /缺少 proposal.md/);
});

test('small 只要 tasks.md', () => {
  assert.deepEqual(checkChangeArtifacts('small', ok), []);
  assert.match(checkChangeArtifacts('small', { ...ok, tasks: '' }).join('\n'), /tasks\.md/);
});

test('standard 要 specs', () => {
  assert.match(checkChangeArtifacts('standard', ok).join('\n'), /specs/);
  assert.deepEqual(checkChangeArtifacts('standard', { ...ok, specs: ['## 需求\n'] }), []);
});

test('large 要 design.md 且不短于 10 行', () => {
  assert.match(checkChangeArtifacts('large', { ...ok, specs: ['x'] }).join('\n'), /design\.md/);
  assert.match(checkChangeArtifacts('large', { ...ok, specs: ['x'], design: '# 空壳\n' }).join('\n'), /过短/);
  assert.deepEqual(checkChangeArtifacts('large', { ...ok, specs: ['x'], design }), []);
});

test('豁免名不进在途集合，失效豁免单独报告', () => {
  assert.deepEqual(selectActive(['a', 'b'], ['b']), ['a']);
  assert.deepEqual(staleLegacy(['b', 'gone'], ['a', 'b']), ['gone']);
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `node --test scripts/flow-check.test.mjs`
Expected: FAIL，`Cannot find module ... flow-check.mjs`。

- [ ] **Step 3: 实现 `scripts/flow-check.mjs` 纯函数**

文件头注释写清用法与退出码（沿用 `board-check.mjs` 风格）。实现要点：

- `gradeOf`：`null` → `{grade:null,error:'缺少 proposal.md'}`；`parseFrontmatter` 返回 `data === null` 时取首条 issue 的消息；`data.grade` 缺失/不在 `GRADES` → 对应错误；否则 `{grade, error:null}`。
- `checkChangeArtifacts`：
  - `!files.tasks || files.tasks.trim() === ''` → `'缺少 tasks.md 或为空'`
  - `grade !== 'small' && files.specs.length === 0` → `'${grade} 必须有 specs/**/spec.md'`
  - `grade === 'large'`：无 `design` → `'large 必须有 design.md'`；`design.trim().split(/\r?\n/).length < 10` → `'design.md 过短（< 10 行），疑似占位'`
- `selectActive(names, legacy)`：`names.filter(n => !legacy.includes(n))`
- `staleLegacy(legacy, inFlightNames)`：`legacy.filter(n => !inFlightNames.includes(n))`

- [ ] **Step 4: 跑测试确认通过**

Run: `node --test scripts/flow-check.test.mjs`
Expected: PASS 7 例。

- [ ] **Step 5: 写 CLI 接线**

`main()` 读 `openspec/changes/`（`readdirSync` + `isDirectory`，跳过 `archive`）；每项读 `proposal.md`（不存在则 `null`）、`tasks.md`、`design.md`，并在 `specs/` 下递归收集 `spec.md` 文本。缺 `openspec/flow-legacy.txt` 时清单为 `[]`。逐个 change 跑 `gradeOf` → 有 error 记 `错误 <changes/name>/proposal.md: <msg>`，否则跑 `checkChangeArtifacts`。再检查归档重名：在途名与 `openspec/changes/archive/` 下的目录名交集非空 → `错误 <name>: 同时存在于 changes/ 与 archive/`。最后 `staleLegacy` 每个 → `错误 openspec/flow-legacy.txt: 豁免项已不在途：<name>`。输出 `change：N 个在途（豁免 M 个），E 个错误`，`errors.length > 0` 时 `process.exitCode = 1`。

入口守卫：`if (process.argv[1] && process.argv[1].endsWith('flow-check.mjs')) main();`

- [ ] **Step 6: 写豁免清单**

`openspec/flow-legacy.txt` 每行一个在途 change 名（24 行，取自 `Get-ChildItem openspec/changes -Directory`，排除 `archive`），首行注释用 `#` 开头也会被当作名字，所以**不要写标题行**，只写名字。

- [ ] **Step 7: 跑真实仓库**

Run: `cargo make flow-check`（先按 Step 8 加任务）
Expected: `change：24 个在途（豁免 24 个），0 个错误`，exit 0。

- [ ] **Step 8: 加 Makefile 任务与测试清单**

```toml
[tasks.flow-check]
description = "校验在途 change 的分级与必需产物"
script = ["node scripts/flow-check.mjs"]
```

把 `[tasks.board-test]` 的 script 改为：

```toml
script = ["node --test scripts/board-check.test.mjs scripts/board-archive.test.mjs scripts/flow-check.test.mjs"]
```

- [ ] **Step 9: 跑全量脚本测试**

Run: `cargo make board-test`
Expected: PASS，三个测试文件全绿。

- [ ] **Step 10: Commit**

```bash
git add scripts/flow-check.mjs scripts/flow-check.test.mjs Makefile.toml
git add openspec/flow-legacy.txt --force
git commit -m "feat(flow): add change grade and artifact check"
```

> `openspec/` 在 `.gitignore` 里；豁免清单需要 `git add --force`，否则不随仓库走。

---

### Task 3: change-archive（一次归档 change 目录）

**Files:**
- Create: `scripts/change-archive.mjs`
- Create: `scripts/change-archive.test.mjs`
- Modify: `Makefile.toml`（新增 `[tasks.change-archive]`；`[tasks.board-test]` 再加一个测试文件）

**Interfaces:**
- Consumes: `countTasks`（`./board-check.mjs`）、`gradeOf` / `checkChangeArtifacts`（`./flow-check.mjs`）。
- Produces:
  - `export function archiveTarget(name) -> string` → `openspec/changes/archive/<name>`
  - `export function checkArchivable(grade, files) -> string[]`（`files` 同 `checkChangeArtifacts`，另加 `tasks` 文本已用于勾选判定）

- [ ] **Step 1: 写失败测试**

```js
import test from 'node:test';
import assert from 'node:assert/strict';

import { archiveTarget, checkArchivable } from './change-archive.mjs';

const files = (extra = {}) => ({ tasks: '- [x] 甲\n', design: null, specs: [], ...extra });
const design = ['# 设计', ...Array.from({ length: 12 }, (_, i) => `- 行 ${i}`)].join('\n');

test('archiveTarget 指向 archive 子目录', () => {
  assert.equal(archiveTarget('foo'), 'openspec/changes/archive/foo');
});

test('未勾完的 tasks.md 拒绝归档', () => {
  assert.match(checkArchivable('small', files({ tasks: '- [x] 甲\n- [ ] 乙\n' })).join('\n'), /未勾/);
});

test('没有可勾项的 tasks.md 拒绝归档', () => {
  assert.match(checkArchivable('small', files({ tasks: '纯文字\n' })).join('\n'), /可勾项/);
});

test('产物不齐拒绝归档', () => {
  const errors = checkArchivable('large', files()).join('\n');
  assert.match(errors, /specs/);
  assert.match(errors, /design\.md/);
});

test('产物齐且全勾才通过', () => {
  assert.deepEqual(checkArchivable('large', files({ specs: ['x'], design })), []);
  assert.deepEqual(checkArchivable('small', files()), []);
});
```

- [ ] **Step 2: 跑测试确认失败**

Run: `node --test scripts/change-archive.test.mjs`
Expected: FAIL，`Cannot find module ... change-archive.mjs`。

- [ ] **Step 3: 实现纯函数**

`checkArchivable` = `checkChangeArtifacts(grade, files)` 的消息数组，再追加一条：`countTasks(files.tasks ?? '')` 得 `{total,done}`；`total === 0` → `'tasks.md 没有可勾项，拒绝归档'`；`done < total` → `tasks.md 还有 ${total-done} 项未勾，拒绝归档`。`archiveTarget` 用 `join('openspec/changes/archive', name)` 生成（测试在 Windows 上断言 `openspec/changes/archive/foo`，故用 `posix.join` 或直接字符串拼接 `\`→`/`；实现里用 `path.join` 再 `.split(sep).join('/')`）。

- [ ] **Step 4: 跑测试确认通过**

Run: `node --test scripts/change-archive.test.mjs`
Expected: PASS 5 例。

- [ ] **Step 5: 写 CLI**

`main()`：取第一个非 `--` 参数为 change 名，缺失 → `console.error('用法：cargo make change-archive <name>')` + exit 1。目录不存在 → 错误。`gradeOf` 有 error → 打印并 exit 1。`checkArchivable` 非空 → 打印 `错误 <name>: <msg>` 并 exit 1。归档目录已有同名 → 错误。否则 `mkdirSync('openspec/changes/archive', {recursive:true})` + `renameSync(dir, target)`，打印：

```
已归档 <name> → openspec/changes/archive/<name>/
下一步：cargo make board-archive
```

入口守卫 `endsWith('change-archive.mjs')`。

- [ ] **Step 6: 加 Makefile 任务**

```toml
[tasks.change-archive]
description = "归档一个 change（cargo make change-archive <name>）"
command = "node"
args = ["scripts/change-archive.mjs", "${@}"]
```

并把 `[tasks.board-test]` 的 script 扩到 4 个测试文件（加 `scripts/change-archive.test.mjs`）。

- [ ] **Step 7: 跑测试与用法提示**

Run: `cargo make board-test` → PASS 4 个文件。
Run: `cargo make change-archive` → 打印用法，exit 1。

- [ ] **Step 8: Commit**

```bash
git add scripts/change-archive.mjs scripts/change-archive.test.mjs Makefile.toml
git commit -m "feat(flow): add change-archive command"
```

---

### Task 4: 文档同步

**Files:**
- Modify: `docs/design/2026-12-04-workflow-gates-design.md`（状态改「已实施」；把「管卡面」的 F3 行改为 B4 并注明落在 `board-check`）
- Modify: `docs/agents/business.md:44-56`（`## OpenSpec 工作流` 之后插入 `## 六阶段与阶段门`）
- Modify: `AGENTS.md`（命令表加 `flow-check`、`change-archive` 两行）
- Modify: `docs/tasks/README.md:12-41`（卡面字段加 `verified`；`## 命令` 加两条校验命令）

**Interfaces:** 无代码接口；只改文档，验收靠 Task 5 的端到端脚本。

- [ ] **Step 1: 插入阶段表到 business.md**

在 `## OpenSpec 工作流` 段末、`## 任务看板` 之前插入 `## 六阶段与阶段门`，内容为设计文档阶段表的 6 行（列：阶段 / 进入条件 / 工具 / 产物 / 门），并把细节判断（分级判据、残余风险）用一行 `详见 docs/design/2026-12-04-workflow-gates-design.md` 指过去，不复制。

- [ ] **Step 2: AGENTS.md 命令表补两行**

在 `| 看板校验 / 归档 | cargo make board-check / cargo make board-archive |` 之前插入：

```
| change 校验 / 归档 | `cargo make flow-check` / `cargo make change-archive <name>` |
```

- [ ] **Step 3: tasks/README.md 补字段与命令**

卡面字段表加 `verified: 0123abc`（`待验收`/`已完成` 必填，7–40 位 sha），并在 `## 命令` 说明 `flow-check` 校验在途 change 的分级产物、`change-archive` 移目录后仍需 `board-archive`。

- [ ] **Step 4: 设计文档状态与 F3 归属**

状态行改 `已实施`；把 `flow-check` 检查项里的 **F3（待验收 tasks 全勾）** 移到 `board-check` 小节改名 **B4**，`flow-check` 的 F4/F5 顺次改为 F3/F4；「校验分工」段补一句：卡面与 change 侧互不读取，`change-archive` 是唯一同时依赖两者的脚本。

- [ ] **Step 5: Commit**

```bash
git add docs/design/2026-12-04-workflow-gates-design.md docs/agents/business.md AGENTS.md docs/tasks/README.md
git commit -m "docs(flow): document stage gates and commands"
```

---

### Task 5: 端到端冒烟（探针，跑完即删）

**Files:**
- Create（临时）: `openspec/changes/probe-gate/proposal.md`、`tasks.md`
- Create（临时）: `docs/tasks/items/probe-gate.md`
- Delete: 上述文件

**Interfaces:** 只用 Task 1–4 的产物，不写新代码。

- [ ] **Step 1: 造一个 large 探针 change（缺 design）**

`proposal.md`：`---\ngrade: large\n---\n# Change: probe\n`；`tasks.md`：`- [x] 甲\n`。

- [ ] **Step 2: 验证 flow-check 报缺 design**

Run: `cargo make flow-check`
Expected: exit 1，`错误 .../probe-gate/proposal.md: large 必须有 design.md`（以及缺 specs）。

- [ ] **Step 3: 补齐产物后验证通过**

加 `design.md`（≥10 行）与 `specs/probe/spec.md`，重跑 `cargo make flow-check` → `0 个错误`。

- [ ] **Step 4: 造一张待验收卡，验证 board-check 拦截**

`docs/tasks/items/probe-gate.md`：`type: task`、`status: 待验收`、`req: "[[prd/persona]]"`、`change: probe-gate`（无 `verified`）。Run: `cargo make board-check` → exit 1，报 `必须填 verified`。补 `verified: 0123abc` 后重跑 → `0 个错误`。

- [ ] **Step 5: 验证归档闭环**

Run: `cargo make change-archive probe-gate` → 目录移入 `openspec/changes/archive/probe-gate/`，打印「下一步：cargo make board-archive」。Run: `cargo make board-archive` → 卡移入 `docs/tasks/archive/2026-12/`。

- [ ] **Step 6: 清理并复验**

删除 `openspec/changes/archive/probe-gate/` 与 `docs/tasks/archive/2026-12/probe-gate.md`。Run: `cargo make flow-check` + `cargo make board-check` → 各自 `0 个错误`，`任务：0 个`。

- [ ] **Step 7: 全量验证**

Run: `cargo make ci`
Expected: fmt / clippy / tsc / rust test / ui build 全绿（本计划未动 Rust 与前端，此步只证明没误伤）。
