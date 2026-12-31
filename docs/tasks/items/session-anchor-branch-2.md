---
type: task
status: 待验收
req: "[[prd/session-anchor-branch]]"
id: session-anchor-branch#2
dep: [session-anchor-branch#1]
change: session-anchor-branch
verified: 2283bbb
---
# 会话创建接入可选锚点分支

为 `session.create_session` 增加可选 `anchor_branch` 参数并贯通 protocol/server/api/client 与前端 API；校验锚点本地分支存在，按锚点分支当前提交创建 `ai/<id>` worktree，缺省行为保持兼容。
