---
type: task
status: 已归档
req: "[[prd/architecture-doc]]"
id: architecture-doc#1
change: architecture-doc
progress: 1/1
verified: d90b96e
completed: 2026-12-29
---
# 整理当前项目的全面架构文档

关联 PRD：[[prd/architecture-doc]]；change：`openspec/changes/architecture-doc/`。

## 范围

- 新增 `docs/architecture.md`，覆盖当前 daemon 拓扑、10 个 crate、回合 harness、任务模式、澄清、子代理、Prompt/Persona/Agents、工具审批、LLM、记忆、Git、MCP、技能、前端与可观测性。
- 修正 `docs/agents/architecture.md` 过期内容并链接新入口。
- 更新 `docs/agents/references.md` 文档索引。

## 验证

- `cargo make docs-check` 通过（无代码注释、提示词字面量、看板与 change 阶段门）。
- 文档中引用的文件/符号与当前代码核对一致。
