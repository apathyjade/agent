---
type: task
status: 已完成
req: "[[prd/architecture-doc-refine]]"
id: architecture-doc-refine#1
change: architecture-doc-refine
progress: 1/1
verified: 55e86f8
completed: 2026-12-29
---
# 优化架构文档：主架构 + 分环节详解

关联 PRD：[[prd/architecture-doc-refine]]；change：`openspec/changes/architecture-doc-refine/`。

## 范围

- 重写 `docs/architecture.md`：主架构、端到端对话旅程、术语小抄、分环节详解与速查附录。
- 更新 `docs/agents/architecture.md` 的章节锚点链接与 `docs/agents/references.md` 描述。

## 验证

- `cargo make docs-check` 通过（无代码注释、提示词字面量、看板与 change 阶段门）。
- 文档中的路径、类型名与流程与当前代码核对一致。
