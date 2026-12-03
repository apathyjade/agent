# 任务看板设计（docs/tasks）

- 日期：2026-12-04
- 状态：已实施（2026-12-04）
- 关联：`docs/agents/business.md`（OpenSpec / branch-per-session）

## 目标

在 `docs/` 下建立**唯一任务库**：看板只看未归档的可交付单元，能看到某个任务当前做到哪，并知道它为什么存在。

## 非目标

- 不做静态站、不做 Dataview 仪表盘、不引入新平台。
- 看板不展示任务内部执行细节（细步骤留在 `openspec/changes/<name>/tasks.md`）。
- 不把现有 `docs/plans/` 的 20 篇自动转成卡片；初始看板只手工填在途项。

## 结构

```
docs/prd/<slug>.md                需求（为什么做、验收标准、任务拆分）
docs/tasks/BOARD.md               唯一任务库（提交）
docs/tasks/archive/YYYY-MM.md     已完成/取消，按月追加（只追加，不改写）
openspec/changes/<name>/tasks.md  单个 change 的执行细节（不进看板）
```

## 流程

```
PRD（approved） → PRD 内「任务拆分」 → 搬入 BOARD 待办 → 开工时 opsx-propose
→ 进行中 → 待验收 → 已完成（本周） → 归档
```

四条规则：

1. **一卡一 change**。大 PRD 拆成多卡 = 多个 change，全部链回同一份 PRD。
2. **拆分清单先写在 PRD，不直接写看板**——评审时要能看到需求被拆成几块。
3. **进「待验收」靠人判断**，不靠 `7/7`；未勾完就验收 = 补勾或卡回进行中。
4. **归档时进度冻结**：`opsx-archive` 后 `changes/` 消失，归档行写成 `— change:split-b5 (7/7)`。

## PRD 的任务拆分小节

```md
## 任务拆分

| id | 任务 | 预估 | 依赖 |
|----|------|------|------|
| docs-index#1 | 写索引生成脚本（扫 front-matter） | S ≈30min | — |
| docs-index#2 | 生成 docs/README.md 并接入 docs-check | S ≈30min | docs-index#1 |
```

- **预估**用 AI 尺度：`S` ≤30min、`M` 1–3h、`L` 半天–1d、`XL` >1d（`XL` 必须继续拆）。只算 AI 起草 + 修正，人工评审与外部等待另算。
- **依赖**写拆分项 id，不写自然语言；`—` 表示无依赖。
- 拆分项 id 即卡片 id，`<slug>#<n>`，同 PRD 内唯一。

## 卡片格式

```md
## 进行中
- [ ] 写索引生成脚本（扫 front-matter） — [req](../prd/docs-index.md) — id:docs-index#1 — change:docs-index
## 待办
- [ ] 生成 docs/README.md 并接入 docs-check — [req](../prd/docs-index.md) — id:docs-index#2 — dep:docs-index#1 — 0/3
```

列固定四个：`待办` / `进行中` / `待验收` / `已完成（本周）`。卡一行，禁止子项缩进。

| 字段 | 含义 | 谁维护 |
|---|---|---|
| 标题 | 交付物，动词开头 + 具体对象，一眼看懂做完什么 | 人 |
| `[req](…)` | 为什么做、验收在哪 | 人 |
| `id:<slug>#<n>` | 拆分项 id，被依赖时必需 | 人 |
| `dep:<id>` | 前置卡，可多个，逗号分隔 | 人 |
| `change:<name>` | 走得通的 OpenSpec change，进度由脚本算 | 人（开工时加） |
| `n/m` | `tasks.md` 勾选进度，脚本生成 | 脚本 |

- 卡名不写内部代号；代号放 `change:` 字段。
- 列表示状态；`- [x]` 只允许出现在「已完成（本周）」。
- 验收标准留在 PRD / change，卡上不重复。

## 命令

| 命令 | 作用 |
|---|---|
| `cargo make board-check` | 校验：四个列名固定；每卡有 `req` 且链接可解析；`已完成` 列必须 `- [x]`、其余列禁止 `- [x]`；无子项缩进；`dep`/`id` 互相有解；`change` 存在或已归档（归档后允许进度冻结格式） |
| `cargo make board-check` 附加 | 警告：`进行中` 的卡依赖的卡还没进「已完成」 |
| `cargo make board-archive` | 把「已完成（本周）」整段移入 `docs/tasks/archive/YYYY-MM.md`，看板保持短 |

两者并入 `cargo make docs-check`。

## 兼容

- 纯 md「标题 + 任务列表」，Obsidian Kanban 插件可直接渲染；`.obsidian/` 不提交、不写 wikilink。
- AI 侧用 `grep`/`edit` 读写，无需解析插件语法。

## 迁移

1. 新建 `docs/tasks/BOARD.md`（空四列）与 `docs/tasks/archive/`。
2. 补 `docs-check` 的看板校验；`cargo make board-check` 先对样例文件跑通。
3. 现有在途 change 手工填卡（数量小），不批量迁移 `docs/plans/`。
