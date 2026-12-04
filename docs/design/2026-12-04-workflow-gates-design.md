# 工作流阶段门（flow gates）设计

- 日期：2026-12-04
- 状态：已实施（board-check B1–B4、flow-check、change-archive）
- 关联：`AGENTS.md`（流程裁决）、`docs/agents/business.md`（OpenSpec / branch-per-session）、`docs/tasks/README.md`（卡面字段）、`docs/design/2026-12-04-task-board-design.md`（看板 v2）

## 问题

六步工作流（需求 → 架构 → 拆任务 → 执行 → 测试 → 归档）每一步「用什么工具、产出什么、怎么算做完」都由 AI 现场判断，用户无法验证。现状取证：

- `openspec/changes/` 24 个在途 change：15 个没有 `design.md`，1 个连 `specs/` 都没有；`proposal.md` 全是裸 Markdown，无 frontmatter。
- `docs/prd/` 3 篇全部无 frontmatter，无法判断是否 approved。
- `openspec` CLI 不在 PATH，`.opencode/command/` 与 `.planning/` 都不存在——没有 `opsx-archive`、没有 GSD 状态机。流程实际靠 AI 手写文件。
- 任务清单有三个落点（PRD 拆分表 / `docs/tasks/items/*.md` / change 的 `tasks.md`），权威未定。

结论：缺的不是流程描述，是**判定条件 + 可执行校验**。本设计加「分级 + 阶段表 + 两个只读校验脚本 + 两个归档动作」。

## 目标

1. 每个阶段有明确的进入条件、执行工具、产物路径、校验命令，写进一张表。
2. 校验可机读、可退出码判定，不依赖 AI 自觉。
3. 分级：让 80% 的小改不必背全套文档，否则规则第一天就被绕过。
4. 归档一次动作闭环（change 目录 + 看板卡）。

## 非目标

- 不做状态机，不引入 `.planning/STATE.md`，不支持「命令拒绝跳步」。
- 不引入 `openspec` CLI，不假设 `.opencode/` 命令存在。
- 不追溯改造 24 个既有 change（生成一次性豁免清单）。
- 不自动判定分级是否诚实（见「残余风险」）。
- 不做静态站、不接 CI。

## 核心模型：三级 + 必需产物

分级在 `openspec/changes/<name>/proposal.md` 的 frontmatter 里**显式声明**（`grade:`），由人/AI 在开工时写，用户可在 diff 里看见并纠正。

```yaml
---
grade: small | standard | large
---
```

| 级别 | 客观判据 | 必需产物 |
|---|---|---|
| `small` | 单 crate、不改 IPC 契约、不改 DB schema、不新增依赖 | `proposal.md` + `tasks.md` |
| `standard` | 跨 ≥2 crate，或新增/改 IPC 命令，或改 DB 迁移，或新增依赖 | 以上 + `specs/**/spec.md` |
| `large` | 改 crate 分层、协议格式、数据模型，或跨多个 change | 以上 + change 内 `design.md` |

- `docs/design/` 是长期架构决策库，人工维护，**不进阶段门**。`large` 的决策记录随 change 走（`design.md`），归档时一并进 `archive/`。
- 既有 24 个 change 无 `grade`，全部进豁免清单，门不校验它们的分级与产物。

## 阶段表

| # | 阶段 | 进入条件（可机读） | 工具 | 产物 | 门 |
|---|---|---|---|---|---|
| 1 | 需求 | — | `brainstorming` 技能：提问 → 方案对比 → 定稿 | `docs/prd/<slug>.md`，frontmatter `status: draft` | 人工评审后改 `approved` |
| 2 | 设计 | PRD `status: approved` | 按分级：`small` 跳过；`standard` 写 proposal；`large` 加 `design.md` | `proposal.md`（含 `grade`）；`large` 加 `design.md` | `cargo make flow-check` |
| 3 | 拆任务 | 设计定稿 | 建卡 + 写 `tasks.md` | `docs/tasks/items/<slug>.md`（`req` 必填，跨 change 依赖写 `dep`）；change 的 `tasks.md` | `cargo make board-check` |
| 4 | 执行 | 卡 `进行中` 且 `change` 指向通过 F2 的 change | TDD：先写失败测试 | 代码 + `tasks.md` 勾选 | `cargo make rust-test-one` / `ui-test-one`（定向） |
| 5 | 验收 | `tasks.md` 无未勾项 | `verification-before-completion` | ci 输出 + 卡 `verified: <sha>` | `cargo make ci`；`cargo make board-check` |
| 6 | 归档 | 卡 `已完成` | `cargo make change-archive <name>` → `cargo make board-archive` | change 移 `changes/archive/`；卡移 `archive/YYYY-MM/` | `cargo make flow-check` + `board-check` |

「测试」不是独立阶段：定向测试属阶段 4，全量 `ci` 是阶段 5 的产物。

## 校验分工

两个脚本都只读，不改文件（`board-check` 已有的 `--fix-progress` 保留）。

### `board-check`（扩展，管卡面）

现有规则（`req` / `id` / `dep` / `change` 解析）之上加三条：

- **B1**：`status: 进行中` 或 `待验收` → `change:` 必填且目录存在。
- **B2**：`status: 待验收` 或 `已完成` → `verified:` 必填，7–40 位 hex（commit sha），且该 sha 必须真实存在、可从某个分支到达（`git branch --all --contains`）；git 不可用时跳过该校验。
- **B3**：卡引用的 PRD frontmatter `status` 必为 `approved`；`draft` 的 PRD 不允许挂非归档卡。
- **B4**：`status: 待验收` 的卡所关联 change 的 `tasks.md` 必须存在且无未勾项（`total === 0` 视为无法判定完成，同样报错）。

`board-check` 已在 `cargo make docs-check` 里，所以这四条自动进入提交前手工门。

### `flow-check`（新增，管 change 侧）

`scripts/flow-check.mjs`，输入：`openspec/changes/`（含 `archive/`）、`openspec/flow-legacy.txt`、`docs/tasks/items/`。

- **F0（严格范围）**：只校验「在途 + 未豁免 + 被某张在途卡的 `change:` 引用」的 change；未挂卡的 change 只输出警告。探索期的 change 不该被自己的提交挡住，卡上写 `change:` 才算进入执行。`openspec/changes` 不存在时（新 clone，该目录不进库）直接通过，exit 0。
- **F1**：严格范围内每个 change 的 `proposal.md` 必须有 frontmatter，`grade` ∈ {small, standard, large}。
- **F2**：按分级查产物——
  - `small`：`tasks.md` 存在且非空；
  - `standard`：`tasks.md` + `specs/` 下至少一个 `spec.md`；
  - `large`：以上 + `design.md` 存在且 ≥ 10 行（防占位空壳）。
- **F3**：change 名不得同时出现在 `changes/` 与 `changes/archive/`。
- **F4**：`flow-legacy.txt` 每行一个 change 名；清单中的名字若已不存在于在途目录 → 报错（防豁免永久膨胀）。

卡面规则不进 `flow-check`，change 侧规则不进 `board-check`，两者互不读取；`change-archive` 是唯一同时依赖两者的脚本。

两个脚本都在 `cargo make docs-check` 里（与注释语言、IPC 文档同一道门），所以「阶段 2 产物门」和「卡面门」落在同一个提交前检查上；F0 的宽松范围保证这道门不会挡住「change 还在写」的正常状态。

输出与退出码沿用 `board-check` 风格：`任务：N 个，M 个错误` + `错误 <文件>:<行> <说明>`，有错 exit 1。

## 配套改动

| 改动 | 内容 |
|---|---|
| `docs/prd/*.md` | 3 篇补 frontmatter（`status: approved`、`date`） |
| `openspec/flow-legacy.txt` | 24 个既有 change 名，一次写入，不随新增扩张；**不进库**（`openspec/` 已 gitignore），只服务本机 |
| `docs/tasks/README.md` | 加 `verified` 字段说明与 B1–B4 |
| `Makefile.toml` | `flow-check`、`change-archive`；`flow-check` 并入 `docs-check`；`board-test` 的测试文件列表扩到 4 个 |
| `scripts/change-archive.mjs` | 校验 change 通过 F2 且 `tasks.md` 全勾 → 移目录到 `openspec/changes/archive/` → 提示跑 `board-archive`。只做本地移动，不碰 git |
| `docs/agents/business.md` | 「工作流」段替换成阶段表，指向本设计 |
| `AGENTS.md` | 命令表加 `flow-check` / `change-archive` |

## 残余风险

- **不是强制，是可验证**。AI 不跑脚本就绕过；能挂上的必经点只有 `docs-check`（已含 `board-check` 与 `flow-check`）与 `ci`。语义是「交接点自检」，不是「拒绝提交」；没有 pre-commit hook，也不打算加（`--no-verify` 一样能绕，却多一套要安装的工具链）。
- **分级可被低估**。`grade: small` 无法机检；F2 只能保证声明级别对应的产物齐，不能保证声明诚实。缓解：分级出现在 diff 里可被 review；后续若需要，可加启发式告警（diff 触碰 `crates/protocol` 或 migration 却声明 `small`）。
- **`verified` 不证明 ci 绿过**。只校验 sha 真实存在且可达，挡掉手打与拼错；要证明「ci 真绿」得存验收日志，成本高于收益，暂不做。
- **24 个豁免 change 永不带门**。豁免清单只减不增；已归档的从清单删除（F4 会报错提醒）。清单本身不进库，新 clone 上没有豁免也不会误判。

## 落地顺序

1. 扩展 `board-check`（B1–B3）+ 单测。
2. `scripts/flow-check.mjs` + 单测 + `flow-legacy.txt`。
3. `scripts/change-archive.mjs` + 单测。
4. `Makefile.toml` 任务 + PRD frontmatter。
5. 文档同步（business.md / AGENTS.md / tasks/README.md）。
6. 验证：用一张假卡与一个假 change 走通六阶段，删探针。
7. 补强（同日）：`flow-check` 并入 `docs-check`；加 F0 严格范围（只校验已挂卡的 change）与缺目录容错；`flow-legacy.txt` 取消入库；B2 校验 sha 在 git 中可达。

规模：M（AI 起草 1–3h，其中单测与验证占大半）。

## 被否的备选

- **只砍到单一路径（OpenSpec + TDD）**：分支少了，但仍是提示词约束，没有退出码证据；且救不了「大改没设计」。
- **GSD 状态机**：可控性最强，但 `.planning/` 从未初始化，等于新养一套状态与命令；本设计的检查将来可无痛叠在状态机之下。
- **把阶段门塞进 `ci`**：`ci` 语义是「代码可交付」，混入流程状态会让本地复现变慢且报错难懂。
