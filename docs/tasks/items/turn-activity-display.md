---
type: task
status: 进行中
req: "[[prd/thinking-chain-and-multi-agent]]"
id: turn-activity-display#1
change: turn-activity-display
---
# 聚合会话轮次展示并隔离子代理事件

主消息流按「轮」折叠展示（活动摘要 + 最终回复），连续工具合并集合卡，`stream_chunk` 带 `session_id` 隔离子代理流，默认 harness 预算调大为 40/5/200。
