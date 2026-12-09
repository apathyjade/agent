---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: fast-escalation-valve
verified: b0ad370
completed: 2026-12-09
---
# fast 路径推理脚手架与工具失败升级阀

需求见 PRD 的 FR-5.3；change 见 `openspec/changes/fast-escalation-valve/`。

## 完成内容

- `fast_reasoning_scaffold(policy, content)`：存在低置信意图（`uncertain`）或用户输入 ≥ 800 字时，注入一句「内部梳理、不输出」的推理提示；零意图普通聊天不注入。
- `assemble_fast_messages` 增加 `scaffold` 参数，在意图上下文之后、记忆之前插入脚手架 system 消息。
- `agent_engine::fast_loop::ToolFailureStreak`：连续失败计数，成功后清零，阈值 0 关闭升级。
- `execute_fast_streaming` 统计连续工具失败；连续 3 次失败时发 `execution_log`（warn）并停止 fast；调用方随后改用 `execute_deep_streaming` 重跑本回合，最终回答取 deep 结果。
- deep 规划失败回落 fast 的路径不会二次升级（`map(|(content, _)| content)`），避免循环。

## 验证

- `cargo make ci` exit 0。
- `cargo test -p agent-engine -p agent-api`：engine 174 passed；api 143 + session_send 6 + turn_intent_flow 8 passed，0 failed（新增 4 例：连续失败计数 2 + 脚手架 1，其中计数含清零与阈值 0）。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。

## 说明

升级阀只在流式主路径生效；非流式 fast 入口拿不到逐工具事件，未做中途升级。
