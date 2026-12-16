---
status: approved
date: 2026-12-17
---
# 强制 Git 版本管理与会话分支工作流 — PRD

## 1. 概述

项目强制使用 Git 版本管理；每个绑定项目的会话在应用数据目录的独立 `git worktree` + `ai/<session-id>` 分支上工作，归档时提交并合并回基线分支，删除 / 放弃会话有未提交改动或未合并提交须强确认；项目页与会话页提供 Git 状态与按钮。

设计见 `docs/design/2026-12-17-forced-git-workflow-design.md`，实施计划见 `docs/plans/2026-12-17-forced-git-workflow.md`。

## 2. 需求摘要

- 未初始化 Git 时项目页提示 + 会话入口拦截，用户确认后 `git init -b main` + 首次提交；所有会话必须绑定项目。
- 会话创建记录 `base_branch` / `base_commit`，建 worktree 与 `ai/<session-id>` 分支；子代理会话共享父会话 worktree；旧会话不追溯迁移。
- 归档并合并：提交会话 worktree 改动 → 预检主工作区（位于 `base_branch` 且干净）→ 合并 → 成功发 `branch_merged` 事件并清理 worktree/分支；冲突则 abort 回滚主工作区、保留分支与 worktree；归档即终态（不支持 unarchive）。
- 删除 / 放弃会话：有未提交改动或未合并提交时必须强确认，确认前不删任何东西。
- 页面：项目页 Git 状态条 + 初始化/变更 Diff/提交/分支管理/历史/拉取/推送（推送前二次确认）；会话页分支徽标 +「归档并合并」/「放弃会话」按钮。
- AI 禁止主动 `git push`；推送只由用户手动触发。
