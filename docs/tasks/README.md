# 任务看板（一任务一文件 + Obsidian Bases）

`board.base` 是视图定义：看板按 `status` 分列，表格列出全部未归档任务。数据不在这个文件里，在 `items/*.md` 的 frontmatter 中——**一卡一文件**，所以在 Obsidian 里拖动卡片就是把 `status` 写回那个文件。

```
docs/tasks/
├── board.base              # 看板 + 表格两个视图
├── items/<slug>.md         # 未归档任务（一卡一文件）
└── archive/YYYY-MM/        # 归档任务（status: 已归档）
```

## 卡面字段

```md
---
type: task                 # 必需，Bases 视图按它筛选
status: 待办               # 待办 / 进行中 / 待验收 / 已完成 / 已归档
req: "[[prd/docs-index]]"  # 必需，指向 PRD（vault 根 = docs/）
id: docs-index#1           # 被依赖时必需，全局唯一
dep: [docs-index#0]        # 可选，前置任务的 id
change: docs-index         # 可选，开工后加；进度由脚本按 tasks.md 计算
verified: 0123abc          # 待验收/已完成必填，验收提交的 sha（7–40 位十六进制，脚本校验其在 git 中可达）
progress: 3/7              # 可选，脚本生成，勿手写
completed: 2026-12-05      # 已完成/归档时写，归档按它分月
---
# 写索引生成脚本
```

- 卡名写交付物（动词 + 对象），代号放 `change:`；验收标准留在 PRD，不重复。
- frontmatter 只支持 `key: value`、内联数组与引号标量，**不支持行内注释**（`id: x#1` 里的 `#` 是 id 的一部分）。
- 状态由 Obsidian 拖动写入；不要手改列顺序外的值，`groupOrder` 只显示四个在用状态。

## 命令

| 命令 | 作用 |
|---|---|
| `cargo make board-check` | 校验字段、`req` 可解析、`id` 唯一、`dep` 有解、`change` 存在；`进行中/待验收` 必须有 `change`，`待验收/已完成` 必须有 `verified`（sha 须在 git 中可达），引用的 PRD 必须 `approved`，`待验收` 要求关联 `tasks.md` 全勾 |
| `cargo make board-archive` | 把 `status: 已完成` 的文件移入 `archive/YYYY-MM/` 并改为 `已归档` |
| `cargo make flow-check` | 校验**已挂卡**的在途 change 的 `grade` 与分级产物（未挂卡只警告；`openspec/flow-legacy.txt` 内的旧 change 豁免） |
| `cargo make change-archive <name>` | change 产物齐、`tasks.md` 全勾时把目录移入 `openspec/changes/archive/`，之后仍需 `board-archive` |
| `cargo make board-test` | 跑脚本单测 |

`board-check --fix-progress` 会按 `openspec/changes/<name>/tasks.md` 的勾选数写回 `progress`。

## 打开看板

Obsidian 里 vault 选 `docs/`，打开 `tasks/board.base`，选「看板」视图。Bases 的 Kanban 布局需要 Obsidian ≥ 1.14。

与之前的单文件 `BOARD.md` 相比：`BOARD.md` 已删除，Bases 只能按「文件 × 属性」出卡，读不了单个文件里的列。社区 Kanban 插件（`kanban-plugin: board`）已不再需要。
