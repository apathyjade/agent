# 代码说明：脚本（scripts）

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `scripts/board-archive.mjs`

### 原 L1 · 行注释
关联代码：`import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, unlinkSync, writeFileSync } from 'node:fs';`

> 任务归档：把 status=已完成 的任务文件移入 docs/tasks/archive/YYYY-MM/。
> 用法：node scripts/board-archive.mjs [--month YYYY-MM] [--date YYYY-MM-DD]
> 归档 = 移动文件 + 把 status 改为「已归档」，Bases 看板按 groupOrder 自动隐藏该列。

### 原 L11 · 块注释
关联代码：`export function selectArchivable(items) {`

>  挑出 status=已完成 的任务。

### 原 L16 · 块注释
关联代码：`export function archiveMonthOf(item, fallback) {`

>  归档月份：优先 completed 的月份，否则用 fallback（当前月）。

### 原 L22 · 块注释
关联代码：`export function markArchived(text, date) {`

> 归档文本：status 改为「已归档」；缺 completed 时补上归档日期。
> 返回 { text, changed }。

### 原 L44 · 行注释
关联代码：`function walk(dir, out = []) {`

> ── 文件系统接线 ────────────────────────────────────────────

## `scripts/board-archive.test.mjs`

### 原 L1 · 行注释
关联代码：`import test from 'node:test';`

> board-archive 的单元测试：挑选已完成任务、月份归属、归档改写。
> 运行：node --test scripts/board-archive.test.mjs

## `scripts/board-check.mjs`

### 原 L1 · 行注释
关联代码：`import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';`

> 任务看板校验：一任务一文件（docs/tasks/items/*.md）+ Obsidian Bases 视图。
> 用法：node scripts/board-check.mjs [--fix-progress]
> 约定：vault 根 = 仓库的 docs/，因此 req 写 [[prd/<slug>]] 能同时被 Obsidian 与脚本解析。
> 退出码：有 error 时为 1；warning 不影响退出码。

### 原 L14 · 行注释
关联代码：`const NEEDS_CHANGE = ['进行中', '待验收'];`

> 阶段门：进入执行/验收必须有 change，进入验收/完成必须有 verified（提交 sha）。

### 原 L19 · 行注释
关联代码：`function parseValue(raw) {`

> ── frontmatter ─────────────────────────────────────────────

### 原 L40 · 块注释
关联代码：`export function parseFrontmatter(text) {`

> 解析最小 YAML 子集：`key: value` / 内联数组 / 引号标量。
> 不支持的写法（嵌套、块数组、行内注释）记入 issues，交由校验报错。

### 原 L73 · 块注释
关联代码：`export function readTaskFile(file, text) {`

>  读取并解析一个任务文件。

### 原 L79 · 行注释
关联代码：`export function setFrontmatterField(text, key, value) {`

> ── 写入 frontmatter 字段 ───────────────────────────────────

### 原 L81 · 块注释
关联代码：`export function setFrontmatterField(text, key, value) {`

> 改写（或插入）第一个 frontmatter 字段，保留其余行与行尾风格。
> 值里出现 `#`（如 docs-index#1）不会被视为注释——本文件不支持行内注释。

### 原 L103 · 块注释
关联代码：`export function asList(value) {`

>  把一个 frontmatter 内联数组解析为字符串数组。

### 原 L110 · 行注释
关联代码：`export function validateTasks(items, io) {`

> ── 校验 ────────────────────────────────────────────────────

### 原 L112 · 块注释
关联代码：`export function validateTasks(items, io) {`

> io 由调用方注入，便于测试：
>   reqExists(item, req)   req 指向的文件是否存在
>   changeExists(name)     openspec/changes/<name> 是否存在
>   archivedChange(name)   该 change 是否已归档
>   archivedItem(id)       该 id 是否出现在归档任务里

### 原 L210 · 行注释
关联代码：`export function countTasks(tasksText) {`

> ── tasks.md 进度 ──────────────────────────────────────────

### 原 L224 · 块注释
关联代码：`export function syncProgress(text, tasksText) {`

>  按 tasks.md 勾选数回写 progress；没有可数的任务时不动。

### 原 L231 · 行注释
关联代码：`function walk(dir, out = []) {`

> ── 文件系统接线 ────────────────────────────────────────────

### 原 L308 · 行注释
关联代码：`const verifyCommit = (sha) => {`

> verified 只验形状会放过手打或拼错的 sha，这里再确认提交存在且可从某个分支到达。

### 原 L317 · 行注释
关联代码：`return error?.code === 'ENOENT';`

> git 不存在时跳过该校验，避免把环境问题判成卡面错误

## `scripts/board-check.test.mjs`

### 原 L1 · 行注释
关联代码：`import test from 'node:test';`

> board-check 的单元测试：frontmatter 解析、任务校验、进度回写。
> 运行：node --test scripts/board-check.test.mjs

### 原 L15 · 行注释
关联代码：`function mk(lines, file = 'docs/tasks/items/a.md') {`

> ── 夹具 ────────────────────────────────────────────────────

### 原 L45 · 行注释
关联代码：`test('解析标量、引号与内联数组', () => {`

> ── parseFrontmatter ───────────────────────────────────────

### 原 L71 · 行注释
关联代码：`test('合法任务无错误', () => {`

> ── validateTasks：必填与类型 ───────────────────────────────

### 原 L102 · 行注释
关联代码：`test('change 既不存在也未归档时报错', () => {`

> ── validateTasks：change 与 id ─────────────────────────────

### 原 L125 · 行注释
关联代码：`test('dep 指向不存在的 id 报错', () => {`

> ── validateTasks：依赖 ─────────────────────────────────────

### 原 L155 · 行注释
关联代码：`test('改写已有字段并保持其余行不变', () => {`

> ── setFrontmatterField ──��─────────────────────────────────

### 原 L177 · 行注释
关联代码：`test('按 tasks.md 勾选数回写 progress', () => {`

> ── syncProgress ───────────────────────────────────────────

### 原 L194 · 行注释
关联代码：`test('进行中缺 change 报错', () => {`

> ── 阶段门：卡面状态规则（B1–B4）────────────────────────────

## `scripts/change-archive.mjs`

### 原 L1 · 行注释
关联代码：`import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync } from 'node:fs';`

> 归档一个 change：校验分级产物与 tasks.md 勾选，再把目录移入 changes/archive/。
> 用法：node scripts/change-archive.mjs <name>
> 只做本地目录移动，不碰 git；卡面归档另用 cargo make board-archive。

### 原 L12 · 块注释
关联代码：`export function archiveTarget(name) {`

>  archive 下的目标路径（始终用 /，便于跨平台断言与输出）。

### 原 L17 · 块注释
关联代码：`export function checkArchivable(grade, files) {`

>  归档前校验：分级产物齐备 + tasks.md 可勾且全勾。

### 原 L29 · 行注释
关联代码：`function readText(file) {`

> ── 文件系统接线 ────────────────────────────────────────────

## `scripts/change-archive.test.mjs`

### 原 L1 · 行注释
关联代码：`import test from 'node:test';`

> change-archive 的单元测试：归档前校验（产物齐备 + tasks.md 全勾）。
> 运行：node --test scripts/change-archive.test.mjs

## `scripts/check-comment-language.mjs`

### 原 L1 · 行注释
关联代码：`import { readdirSync, readFileSync, statSync } from 'node:fs';`

> 检查 crates/desktop 下是否残留英文代码注释。
> 用法：node scripts/check-comment-language.mjs
> 规则（见 AGENTS.md「输出语言」）：
>   - `//`、`///`、`//!` 注释统一使用简体中文
>   - 标识符、字符串字面量、log 消息、错误 Display 文本、IPC 事件名保持英文
>   - rustdoc 内部链接（[`Foo`]）属于代码，不翻译
> 判定方式：注释正文里出现 CJK 字符即视为中文注释；
> 完全不含 CJK 的注释判为英文残留（需要人工确认是否属于豁免项）。

### 原 L18 · 行注释
关联代码：`const ALLOW = [`

> 注释里允许出现的英文片段（术语、代码标识、路径、链接等）

### 原 L24 · 行注释
关联代码：`/^\s*\/\/\s*[-=*_'~+#]*\s*$/,`

> 纯分隔线

### 原 L33 · 行注释
关联代码：`const isIdentifierOnly = (line) =>`

> 纯文件名 / 工具名 / 版本约束 / 表格行 / YAML 片段 —— 这些是标识符或数据，不是散文

### 原 L40 · 行注释
关联代码：`/^[\w\-]+\s*:\s*.*$/.test(line);`

> yaml 键值

### 原 L35 · 行注释
关联代码：`/^[\w.\-/]+\s*$/.test(line) ||`

> .nvmrc / fnm / volta / go.mod

### 原 L36 · 行注释
关联代码：`/^[\w.\-]+(\s*[<>=]+\s*[\w.]+)+$/.test(line) ||`

> Node >=18

### 原 L37 · 行注释
关联代码：`/^\|\s*[-:|\s]*\|$/.test(line) ||`

> markdown 表格分隔行

### 原 L38 · 行注释
关联代码：`/^\|.*\|$/.test(line) ||`

> markdown 表格行

### 原 L39 · 行注释
关联代码：`/^'''/.test(line) ||`

> 代码块围栏

### 原 L42 · 行注释
关联代码：`const isCodeOnly = (line) =>`

> 整行都是标识符/代码（无散文）：以反引号包裹的词、或 "x" -> "y" 形式

### 原 L46 · 行注释
关联代码：`/^\w+\s*\([^)]*\)$/.test(line);`

> @@read_file(path)

### 原 L44 · 行注释
关联代码：`/^'[^']+'(\s*->\s*'[^']+')?$/.test(line) ||`

> `text-embedding-3-small`

### 原 L45 · 行注释
关联代码：`/^"[^"]*"\s*->\s*"[^"]*"$/.test(line) ||`

> "go1.22.4" -> "1.22.4"

### 原 L48 · 行注释
关联代码：`const isMappingListItem = (line) => {`

> 列表项整行都是标识符/映射：`Node 22.x → npm 10.x` / `PhaseChanged → `orchestrator_phase``

### 原 L52 · 行注释
关联代码：`const ident = /^['\w.*\-]+(\s+['\w.*\-]+)*$/;`

> 两侧都只能是标识符 / 版本号 / 反引号代码，不得含散文词

### 原 L57 · 行注释
关联代码：`const isToolSyntaxListItem = (line) => /^[-*]\s+'@@\w+\([^)]*\)'$/.test(line);`

> 列表项整行是工具调用语法：`@@read_file(path)` / `@@search_code(pattern[, path])`

### 原 L60 · 行注释
关联代码：`const isVersionConstraint = (line) =>`

> 版本约束与示例配置：`pnpm 9.x → Node >=18` / `version = "1.85.0"`

### 原 L65 · 行注释
关联代码：`const endsWithChinesePunct = (line) => /[，。；：、）】」]$/.test(line);`

> 以中文标点收尾的行，主体已是中文（仅结尾枚举了英文阶段名）

### 原 L68 · 行注释
关联代码：`const isDoctestCode = (line) =>`

> doctest 代码行：`use agent_lib::...;` / `assert_eq!(...)`

### 原 L90 · 行注释
关联代码：`const inRawString = new Array(lines.length).fill(false);`

> 标记处于原始字符串（r#"..."#）内部的行 —— 那是提示词模板文本，不是注释

### 原 L108 · 行注释
关联代码：`const body = line`

> 注释里去掉首尾的分隔线装饰（仅空白与制表符 ──），保留代码字符

## `scripts/check-ipc-docs.mjs`

### 原 L1 · 行注释
关联代码：`import { readdirSync, readFileSync, statSync } from 'node:fs';`

> 统计 #[tauri::command] 函数的文档覆盖率。
> 用法：node scripts/check-ipc-docs.mjs
> 判定：命令函数 = 带 `#[tauri::command]` 属性的 `pub fn`。
> 文档 = 该函数签名正上方（跳过空行与其它属性）连续的 `///` 行。
> 注意：文档通常写在 `#[tauri::command]` 属性**之前**，而非之后。

### 原 L34 · 行注释
关联代码：`let j = i + 1;`

> 找该属性所属的函数签名：向下跳过属性与空行，遇到 fn 即止

### 原 L45 · 行注释
关联代码：`let k = fnLine - 1;`

> 从函数签名向上找连续 `///` 行（允许中间夹其它属性）

## `scripts/check-prompt-literals.mjs`

### 原 L1 · 行注释
关联代码：`import { readFileSync, readdirSync, statSync } from 'node:fs';`

> 提示词字面量守卫：禁止在代码里硬编码发往模型的提示词正文。
> 用法：node scripts/check-prompt-literals.mjs
> 规则：crates/**/*.rs 中出现提示词开头标记即报错，除非命中白名单：
>  - crates/core/src/prompts/builtin/**：提示词正文的唯一去处；
>  - 集成测试目录（crates/*/tests/**）与 `#[cfg(test)]` 之后的代码；
>  - crates/features/src/persona/seeds.rs：写进数据库的人格种子数据，不是发往模型的系统提示模板。
> 退出码：有违规时为 1。

### 原 L19 · 行注释
关联代码：`const MARKERS = [`

> 提示词开头标记：命中即视为「把系统提示写进了代码」。

### 原 L29 · 行注释
关联代码：`const IGNORE_SUFFIXES = ['// prompt-literal-ok'];`

> 覆盖写入的目标标识：这类字符串是元数据，不是提示词正文。

### 原 L49 · 块注释
关联代码：`function isTestPath(rel) {`

>  测试文件里允许出现提示词样例。

### 原 L55 · 块注释
关联代码：`function codeLines(source) {`

>  `#[cfg(test)]` 之后的代码是测试夹具，不再扫描。

## `scripts/checkpoint.mjs`

### 原 L2 · 块注释
关联代码：`import { execSync } from 'child_process';`

> checkpoint.mjs — AI 开发流程：暂存所有变更为 checkpoint 提交
>
> 自动 git add -A 并以指定前缀提交到当前分支。
>
> Usage:
>   node scripts/checkpoint.mjs [options] <description>
>
> Options:
>   --type <type>    提交类型前缀（默认 checkpoint）
>                   可选: checkpoint, wip, feat, fix, refactor, chore, docs
>   --allow-empty    工作区干净时也允许提交（默认不允许）
>
> Examples:
>   node scripts/checkpoint.mjs "实现模型列表排序"
>   node scripts/checkpoint.mjs --type feat "添加排序后端的冒泡算法"
>   node scripts/checkpoint.mjs --type docs "更新 API 文档" --allow-empty

### 原 L32 · 行注释
关联代码：`const args = process.argv.slice(2);`

> ── Parse args ──────────────────────────────────────────────

### 原 L59 · 行注释
关联代码：`const status = run('git status --porcelain');`

> ── Check for changes ──────────────────────────────────────

### 原 L69 · 行注释
关联代码：`try {`

> ── Commit ──────────────────────────────────────────────────

## `scripts/finish-session.mjs`

### 原 L2 · 块注释
关联代码：`import { execSync } from 'child_process';`

> finish-session.mjs — AI 开发流程：结束 Session 并归档合并
>
> 显示当前分支与 master 的差异和提交历史，并执行 squash-merge 归档。
>
> Usage:
>   node scripts/finish-session.mjs            # 查看汇总，手动合并
>   node scripts/finish-session.mjs --squash   # 直接 squash-merge 归档
>
> --squash 流程:
>   1. git checkout master
>   2. git merge --squash ai/<branch>
>   3. git commit（打开编辑器填写正式提交信息）
>   4. 询问是否删除 session 分支

### 原 L45 · 行注释
关联代码：`const squash = process.argv.includes('--squash');`

> ── Parse args ──────────────────────────────────────────────

### 原 L48 · 行注释
关联代码：`const branch = run('git rev-parse --abbrev-ref HEAD').trim();`

> ── Get branch info ─────────────────────────────────────────

### 原 L59 · 行注释
关联代码：`log('\n[Change stats (diff from master)]', 'cyan');`

> ── Diff stats ──────────────────────────────────────────────

### 原 L68 · 行注释
关联代码：`log('\n[Commit history]', 'cyan');`

> ── Commit history ──────────────────────────────────────────

### 原 L81 · 行注释
关联代码：`let count = 0;`

> ── Commit count ────────────────────────────────────────────

### 原 L85 · 块注释
关联代码：`} catch {`

>  0

### 原 L88 · 行注释
关联代码：`if (squash) {`

> ── Squash-merge ────────────────────────────────────────────

### 原 L100 · 行注释
关联代码：`log('Please write a proper commit message in the editor...', 'cyan');`

> Let user write the commit message in editor

### 原 L123 · 行注释
关联代码：`log('\n[Recommended actions]', 'cyan');`

> ── Recommendations ──────────────────────────────────────────

## `scripts/flow-check.mjs`

### 原 L1 · 行注释
关联代码：`import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';`

> 在途 change 的阶段门校验：分级声明 + 分级必需产物 + 归档重名 + 豁免清单。
> 用法：node scripts/flow-check.mjs
> 分级写在 proposal.md 的 frontmatter：grade: small | standard | large。
> 既有 change 不在其中（proposal.md 无 frontmatter），由 openspec/flow-legacy.txt 一次性豁免。
> 退出码：有 error 时为 1。

### 原 L15 · 块注释
关联代码：`export function gradeOf(proposalText) {`

>  从 proposal.md 文本取分级；proposalText 为 null 表示文件不存在。

### 原 L32 · 块注释
关联代码：`export function checkChangeArtifacts(grade, files) {`

>  按分级检查产物；返回错误消息数组。

### 原 L53 · 块注释
关联代码：`export function selectActive(names, legacy) {`

>  去掉豁免项后的在途 change 名。

### 原 L58 · 块注释
关联代码：`export function staleLegacy(legacy, inFlightNames) {`

>  豁免清单里已经不在途的名字（需要删行）。

### 原 L63 · 块注释
关联代码：`export function referencedChanges(cardTexts) {`

>  从卡面文本里取出被引用的 change 名（只看 items/ 下的在途卡）。

### 原 L74 · 块注释
关联代码：`export function splitByReference(names, referenced) {`

>  把在途 change 分成「已挂卡（严格校验）」与「未挂卡（只警告）」。

### 原 L82 · 行注释
关联代码：`function listDirs(dir) {`

> ── 文件系统接线 ────────────────────────────────────────────

## `scripts/flow-check.test.mjs`

### 原 L1 · 行注释
关联代码：`import test from 'node:test';`

> flow-check 的单元测试：change 分级、产物齐备、豁免清单。
> 运行：node --test scripts/flow-check.test.mjs

## `scripts/reset-daemon.mjs`

### 原 L2 · 行注释
关联代码：`import { spawnSync } from 'node:child_process';`

> 结束正在运行的 agent-server，让桌面端下次启动时拉起刚构建的新二进制。
> 背景：desktop 只在握手协议不兼容时才替换 daemon；开发期协议版本不变，改了
> 服务端代码却继续复用旧进程，会出现「代码改了但报错照旧」。同时 Windows 上
> 旧进程会锁住 target 里的 exe，导致链接失败。所以 `cargo make tauri-dev` 在
> 构建前先跑这个脚本。

### 原 L30 · 行注释
关联代码：`process.exit(0);`

> 清理失败不阻断开发：最坏情况是仍复用旧 daemon，与改动前行为一致。

## `scripts/rewrite-crate-paths.mjs`

### 原 L1 · 行注释
关联代码：`import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';`

> 批量改写 Rust 源码中的 crate 路径前缀。
> 用法：
>   node scripts/rewrite-crate-paths.mjs "crate::error=crate::core::error" "crate::db=crate::core::db"
>   node scripts/rewrite-crate-paths.mjs --map "a=b,c=d" --roots crates/desktop/src,crates/desktop/tests
> 规则：把 `From` 按字面量转义后匹配，并要求其后面不是单词字符
> （等价于 PowerShell 版的 `(?![\w])`），避免 `crate::db` 命中 `crate::dbx`。
> 文件按 UTF-8 读写，BOM 与行尾（CRLF/LF）原样保留。

## `scripts/start-session.mjs`

### 原 L2 · 块注释
关联代码：`import { execSync } from 'child_process';`

> start-session.mjs — AI 开发流程：开始新 Session
>
> 从 master 创建 ai/<description> 分支并切换过去。
> 若分支已存在则直接切换（可恢复中断的 session）。
>
> Usage:
>   node scripts/start-session.mjs <description>
>
> Examples:
>   node scripts/start-session.mjs add-model-sort
>   node scripts/start-session.mjs fix-provider-crash

### 原 L40 · 行注释
关联代码：`const desc = process.argv[2];`

> ── Parse args ──────────────────────────────────────────────

### 原 L53 · 行注释
关联代码：`const status = run('git status --porcelain');`

> ── Check worktree clean ───────────────────────────────────

### 原 L61 · 行注释
关联代码：`if (quiet('git rev-parse --verify "${branch}" 2>${NULL}')) {`

> ── Branch exists? Switch to it ────────────────────────────

### 原 L69 · 行注释
关联代码：`log('Creating branch '${branch}' from master...', 'cyan');`

> ── Create from master ─────────────────────────────────────

## `scripts/test-lib.mjs`

### 原 L1 · 行注释
关联代码：`import { spawnSync } from 'node:child_process';`

> 在 Windows 上运行 Rust 单元测试。
> 用法：node scripts/test-lib.mjs [测试过滤器...]
> `cargo test --lib` 构建出的 `agent_lib-<hash>.exe` 不在 Cargo 的
> `rustc-link-arg-tests` 覆盖范围内，但仍通过 Tauri/rfd 引入 comctl32 v6
> （TaskDialogIndirect）。未嵌入 manifest 时加载器会选 v5，进程以
> STATUS_ENTRYPOINT_NOT_FOUND 退出。
> 流程：构建（--no-run）→ 用 mt.exe 把 tests.manifest 嵌入测试程序 → 运行它。

### 原 L24 · 行注释
关联代码：`function findDepsDir() {`

> 工作区根在仓库根，target 目录可能被 CARGO_TARGET_DIR 或 workspace 配置重定向，
> 不能写死成 crates/desktop/target。用 cargo metadata 拿真实目录。
