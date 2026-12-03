# 任务看板设计（docs/tasks）

- 日期：2026-12-04
- 状态：已实施（v2：一任务一文件 + Obsidian Bases）
- 关联：`docs/agents/business.md`（OpenSpec / branch-per-session）、`docs/tasks/README.md`（字段速查）

> v1（2026-12-04 上午）用单个 `docs/tasks/BOARD.md` + `## 列` + `- [ ]` 卡。同日改为 v2：Bases 只能按「文件 × 属性」出卡，读不了单文件里的列；现装的是 Bases，不是社区 Kanban 插件，故 `BOARD.md` 已删除。

## 目标

在 `docs/` 下建立**唯一任务库**：一卡一文件，看板能看到所有未归档任务，并能按需求、状态、依赖查看；归档后自动退出看板。

## 非目标

- 不做静态站、不做 Dataview、不引入外部平台。
- 看板不展示任务内部执行细节（细步骤留在 `openspec/changes/<name>/tasks.md`）。
- 不把现有 `docs/plans/` 自动转成卡片。

## 结构

```
docs/prd/<slug>.md                需求（为什么做、验收、任务拆分）
docs/tasks/board.base             Bases 视图（看板 + 表格）
docs/tasks/items/<slug>.md        未归档任务（一卡一文件）
docs/tasks/archive/YYYY-MM/*.md   归档任务（status: 已归档）
openspec/changes/<name>/tasks.md  单个 change 的执行细节（不进看板）
```

## 卡面字段

```md
---
type: task
status: 待办               # 待办 / 进行中 / 待验收 / 已完成 / 已归档
req: "[[prd/docs-index]]"  # 必需，vault 根 = docs/
id: docs-index#1           # 被依赖时必需，全局唯一（含归档）
dep: [docs-index#0]        # 可选
change: docs-index         # 可选，开工后加
progress: 3/7              # 可选，脚本生成
completed: 2026-12-05      # 已完成/归档时写
---
# 写索引生成脚本
```

- 卡名写交付物（动词 + 对象），代号只放 `change:`。
- frontmatter 解析只支持 `key: value`、内联数组、引号标量；**不支持行内注释**（`id` 里的 `#` 不是注释）。
- Bases 看板 `groupOrder` 只列四个在用状态，`已归档` 自动隐藏。

## 流程

```
PRD（approved） → PRD「任务拆分」表 → 每条拆项建一张卡（status: 待办）
→ 开工 opsx-propose，填 change → 进行中 → 待验收 → 已完成
→ opsx-archive + cargo make board-archive → archive/YYYY-MM/
```

1. **一卡一 change**；大 PRD 拆多卡 = 多个 change，全部 `req` 回同一份 PRD。
2. **拆分清单先写 PRD**，评审时能看到需求被拆成几块；看板只放已批准的卡。
3. **进「待验收」靠人判断**，不看 `progress` 是否满；未勾完就验收 = 补勾或退回进行中。
4. **状态由拖动写入**，人只负责建卡、验收、归档。

## 校验（`cargo make board-check`）

- `type: task`；`status` ∈ 五个值。
- `req` 必需且可解析：`[[prd/<slug>]]` 解析到 `docs/prd/<slug>.md`，其余路径相对卡文件解析。
- `id` 在未归档 + 归档任务中全局唯一。
- `dep` 指向未归档任务（未完成 → 警告）或已归档任务；否则报错。
- `change` 存在于 `openspec/changes/<name>` 或已归档；否则报错。
- `progress` 形如 `n/m`；`completed` 形如 `YYYY-MM-DD`；`已完成` 缺 `completed` → 警告。
- `--fix-progress` 按 `tasks.md` 勾选数回写 `progress`（没有可数任务则不动）。

## 归档（`cargo make board-archive`）

把 `status: 已完成` 的文件移入 `docs/tasks/archive/<completed 月份>/`，`status` 改为 `已归档`；缺 `completed` 时补归档日期。移动而非追加行，所以归档文件与看板同构。

## 兼容

- Obsidian：vault 根选 `docs/`，打开 `tasks/board.base`；Kanban 布局需 ≥ 1.14。`.obsidian/` 不入库。
- 脚本零依赖，`node --test` 自测（`cargo make board-test`）。
- 社区 Kanban 插件与 `kanban-plugin: board` 不再使用。
