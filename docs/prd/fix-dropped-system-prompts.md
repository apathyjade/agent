---
status: approved
date: 2026-12-17
---
# 修复多 system 消息被丢弃

## 问题

`assemble_fast_messages` 会组装多条 system 消息（基础提示词、人设、意图上下文、任务协议、推理脚手架、记忆），但 `extract_chat_params` 只取第一条 system 作为 preamble，并过滤掉其余 system 消息。模型实际收不到任务协议（`plan_dag` / `todo_write`）、人设与记忆。

## 期望

所有 system 消息按顺序合并进 preamble 送达模型；DAG 模式下模型能依据任务协议调用 `plan_dag`，不再无目标地反复调用工具直至撞上回合预算。
