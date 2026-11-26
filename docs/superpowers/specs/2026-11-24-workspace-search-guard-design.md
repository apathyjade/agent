# Design: 工作区目录读取疑似全局路径审计（P1 续跑）

本轮延续 `docs/design/2026-11-24-builtin-tools-workbench-design.md` 的 **P1.5**，
已完成全局搜索守卫前置数据（`detect_global_marker`、`GlobalMarker`、`Temp\agent_global_guard.txt`）。本次落地剩余步骤。

## 意图

目录读取（`tree`）遍历工作区时，在遇到疑似全局命名（如 `StarSpace`、`Music`）的目录名称时，**记录并停止**，而不是继续递归；把标记暴露给上游调用方（暂用临时文件，可扩展为 IPC）。

## 范围

- ~~按原计划实现~~ 已在 `4dc2d55` 落地：`audit_agent_workspace_relative_reads()`（`search.rs` 顶层公开函数）、`tree()` 在疑似全局目录时记录并停止递归、`WorkspaceReadAudit { dir, reason }` 结构、启发式名单 `SUSPICIOUS_DIR_NAMES`。
- 尚未做：UI 提示（P1 步骤 6）、`audit_workspace_scope_requests` 的 scope 结构（P1 步骤 3/5，目前通过 `Temp\agent_global_guard.txt` 临时数据承接）。

## 非范围

- UI 提示、文档更新（P1 步骤 6/7 可单独提）。
- `workspace/scope.rs` 完整结构实现（如果本批方便实现则顺手完成）。

## 验证

- `cargo test --lib` 全绿；新增遍历停止行为的单测（`star_space`/`music` 命中即停止）。
- 手工：在临时目录放一个命名为 `StarSpace` 的文件夹，调 `tree` 确认遍历停止（不再列下一层）。
