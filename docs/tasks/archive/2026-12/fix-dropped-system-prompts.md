---
type: task
status: 已归档
req: "[[prd/fix-dropped-system-prompts]]"
id: fix-dropped-system-prompts#1
change: fix-dropped-system-prompts
verified: ca513d4
completed: 2026-12-17
---
# 修复多 system 消息被丢弃导致任务协议/人设/记忆不生效

`extract_chat_params` 只取第一条 system 消息，`assemble_fast_messages` 追加的任务协议（plan_dag / todo_write）、人设、意图上下文、记忆全部被丢弃，模型收不到 DAG 协议所以不调用 `plan_dag`，只能反复调工具撞步数上限。

- 修复：合并所有 system 消息为 preamble。
- 测试：`fast_loop::tests::test_extract_chat_params_merges_extra_system_messages`。
