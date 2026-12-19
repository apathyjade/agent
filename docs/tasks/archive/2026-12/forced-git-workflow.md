---
type: task
status: 已归档
req: "[[prd/forced-git-workflow]]"
id: forced-git-workflow#1
change: forced-git-workflow
progress: 12/12
verified: 0b903d5
completed: 2026-12-19
---
# 强制 Git 版本管理与会话分支工作流

项目强制 Git 版本管理：每会话独立 worktree + `ai/<session-id>` 分支，归档提交并合并回基线分支（冲突回滚保留），删除 / 放弃强确认，页面提供项目 Git 与分支操作；AI 不主动 `git push`。

实施计划见 `docs/plans/2026-12-17-forced-git-workflow.md`。
