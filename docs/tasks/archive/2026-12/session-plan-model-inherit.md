---
type: task
status: 已归档
verified: 5037648
completed: 2026-12-06
req: "[[design/2026-12-06-session-send-immediate-persist]]"
change: session-send-immediate-persist
id: session-plan-model-inherit#1
---
# 计划步骤继承会话模型，避免误用 OpenAI 默认模型

意图与步骤都未指定 `model_id` 时，计划步骤落到 `None`，执行器回退到全局默认模型（OpenAI），导致选了本地模型的会话报 `api.openai.com` 连接失败。改为在 `PlanAssemblyContext` 携带会话模型，组装计划时补齐缺失的 `model_id`；意图显式指定的模型仍然优先。新增回归测试 `plan_steps_inherit_session_model_when_unspecified`。
