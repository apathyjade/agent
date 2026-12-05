---
type: task
status: 已归档
verified: 2604549
completed: 2026-12-05
req: "[[prd/session-trace-panel]]"
change: session-llm-trace
id: session-trace-instrument#1
dep: [session-trace-store#1]
---
# 埋点与 IPC：路由/规划/执行原文采集

在 router、planner、fast_loop（含工具轮次重建）、深度执行 worker/critic 埋点记录原文，并新增 `session.get_session_llm_traces` / `session.get_session_llm_trace` 两个 IPC。对应 `docs/plans/2026-12-05-session-trace-panel.md` 任务 3–4。
