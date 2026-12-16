---
type: task
status: 已归档
req: "[[prd/intent-task-binding-refactor]]"
id: intent-exec-skill-mcp-inject#1
dep: [intent-skill-scope-axis#1, intent-deterministic-materialize#1]
change: intent-task-binding-refactor
progress: 1/1
verified: e355992
completed: 2026-12-16
---
# 执行期按意图注入技能与 MCP

`fast_loop::run` / `planner` 按 `step.scope` 把命中的 SKILL.md 注入提示词、纳入 MCP 服务器与工具白名单；未安装 skill 跳过告警不阻断。见计划 Task 4。
