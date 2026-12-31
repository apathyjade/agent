---
type: task
status: 待验收
req: "[[prd/session-anchor-branch]]"
id: session-anchor-branch#3
dep: [session-anchor-branch#2]
change: session-anchor-branch
verified: 2283bbb
---
# 归档合并改为按会话锚点分支

归档目标固定为会话锚点分支：锚点是主工作区当前分支时沿用主工作区合并；非当前分支且未被其他 worktree 检出时使用数据目录下临时 worktree 合并并保证各路径清理。补锚点缺失/被占用错误，修订无会话改动判定并更新既有归档测试。
