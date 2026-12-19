---
type: task
status: 已归档
verified: 9645418
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#8
change: workflow-tool-policy-layering
---
# 工作流与工具策略分层收口

工作流经引擎/会话服务接口执行而不自持注册表，工具策略在 llm/agent 之间收敛为一份，工具身份改常量/枚举，错误分类去字符串前缀。
