# 会话轮次展示聚合与子代理事件隔离 设计

## 意图
用户希望会话页只展示「这一轮在干什么」：用户消息 → 活动摘要 → 最终回复，细节点击展开；多个 shell 归为集合；子代理的 shell 不进入主会话；轮次预算不要动不动耗尽暂停。

## 目标 / 非目标
- 目标：按轮折叠、工具集合卡、`stream_chunk` 会话隔离、子代理详情轮询刷新、默认预算 40/5/200。
- 非目标：设置页预算 UI、改 Rig 回合语义、子代理逐字实时流。

## 约束
- 不破坏 `buildSessionTimeline` 既有解析（兼容旧数据 envelope / `tool_name` / `subagent_report`）。
- `StreamChunk.session_id` 可选，旧事件缺省按当前会话处理。
- 注释中文；前端不用 `as any` / `@ts-ignore`。

## 方案与取舍
- 采用「前端纯函数聚合 + payload 带 session_id」：改动小，可单测。
- 未采用桌面端事件帧透传 session_id：桌面转发只转发 payload，改动面更大。
- 子代理实时性用 2s 轮询换实现成本。

## 关键决定
1. 一轮的最终助手回复 = 该轮最后一条 assistant 正文消息，其余进活动区（默认折叠）。
2. 连续 `tool` 项合并为 `TimelineToolGroupItem`，计数按首次出现顺序。
3. `emit_*` 辅助函数统一接收 `session_id` 写入 payload。
4. `HarnessBudget::default` 与 `HarnessAppConfig::default` 同步改为 40/5/200。
