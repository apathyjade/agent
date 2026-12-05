---
type: task
status: 已归档
verified: 2604549
completed: 2026-12-05
req: "[[prd/session-trace-panel]]"
change: session-llm-trace
id: session-trace-store#1
---
# 落地 LLM 原文留痕数据层与采集骨架

新增 `session_llm_traces` 表/模型/仓储，`LlmTraceSink`/`TraceCtx`，`TurnTraceBook`，以及 `llm_trace` 摘要事件；回合 `finish` 时批量落库（5MB/条安全上限）。对应 `docs/plans/2026-12-05-session-trace-panel.md` 任务 1–2。
