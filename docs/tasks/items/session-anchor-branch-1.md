---
type: task
status: 待验收
req: "[[prd/session-anchor-branch]]"
id: session-anchor-branch#1
change: session-anchor-branch
verified: 2283bbb
---
# 实现锚点分支 Git 原语与远程同步 RPC

完成锚点分支解析、远程 fetch、本地跟踪分支创建与快进同步的 Git 层原语，并贯通 `project.git_anchor_branches`、`project.git_fetch`、`project.git_branch_create_from_remote`、`project.git_branch_fast_forward` 四个 RPC 的 protocol/server/api/client 与单测。
