---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
id: subagent-prompt-and-tools#1
change: subagent-prompt-and-tools
verified: 75c3d49
completed: 2026-12-11
---
# 子任务提示词与工具白名单对齐

change 见 `openspec/changes/subagent-prompt-and-tools/`。问题证据：会话级 system（人格 + 意图 + 任务协议）被注入 `agent_task`，而任务工具与 `todo_write`/`plan_dag` 不在编排工具集内；`shell` 角色白名单又读不了配置文件。
