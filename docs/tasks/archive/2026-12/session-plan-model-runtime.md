---
type: task
status: 已归档
verified: dd32b3a
completed: 2026-12-06
req: "[[design/2026-12-06-session-send-immediate-persist]]"
change: session-send-immediate-persist
id: session-plan-model-inherit#2
---
# 执行期模型解析优先会话模型，覆盖 LlmCall 与旧计划

上一版只在组装计划时给 `AgentTask` 补模型，`LlmCall` 步骤仍为 `None`，执行器回退到全局默认模型（OpenAI），本地模型会话报 `api.openai.com` 连接失败。

- 执行器新增统一解析：步骤模型 → 会话模型 → 全局默认模型，`AgentTask` 与 `LlmCall` 共用；旧计划里 `model_id` 为空也能落到会话模型。
- `ExecutionRuntime` 增加 `with_session_model`，两条执行入口（聊天回合、计划回合）都传入 `turn.model_id`。
- 计划组装同时补齐 `LlmCall` 的 `model_id`。
- 新增解析优先级单测（会话优先于全局、步骤优先于会话、空值回落）。
