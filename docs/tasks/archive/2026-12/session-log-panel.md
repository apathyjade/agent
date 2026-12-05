---
type: task
status: 已归档
verified: 2604549
completed: 2026-12-05
req: "[[prd/session-trace-panel]]"
change: session-llm-trace
id: session-log-panel#1
dep: [session-trace-instrument#1]
---
# 会话记录改为停靠面板与两级表格

前端把覆盖抽屉换成可拖拽调宽的右侧停靠面板，用 antd 两级表格呈现回合与 LLM 调用，展开懒加载原始请求/响应，支持筛选/搜索/复制，窄屏降级。对应 `docs/plans/2026-12-05-session-trace-panel.md` 任务 5–6。
