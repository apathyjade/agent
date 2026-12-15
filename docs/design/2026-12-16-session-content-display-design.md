# Design: 会话内容展示与内联子代理

日期：2026-12-16
状态：待批准

## 目标

- 优化主消息流的视觉层级与排版（现代卡片 / 气泡式，保留深色模式）。
- 修正展示顺序：用户消息 → 助手正文 → 工具调用 → 后续正文；消息按时间顺序稳定排列，不再出现空助手气泡与倒序文本。
- 子代理按调用顺序内联到主消息流：`subagent` 工具调用位置直接渲染子代理卡片，可展开子会话记录；子代理回报归属于对应卡片，不再作为脱节的独立助手消息追加在末尾。

## 已选方案（用户确认）

- 范围：整体视觉升级（方案 B），重做消息流排版、工具卡折叠与状态样式。
- 回报归属：归属于内联卡片（方案 A）。

## 后端改动

- `crates/api/src/subagent_runner.rs`：子代理回报行写入 `tool_name = "subagent_report"`、`tool_call_id = <child_session_id>`，用于前端可靠关联；`subagent_report` 事件 payload 增加 `child_session_id`。`deliver_now` / `deliver_report` 接收子会话 id，`run` 与 `cancel_task` 传入。无数据库迁移；`history_messages` 忽略 assistant 行的 `tool_call_id`，不影响模型上下文。

## 前端改动

- `types/index.ts`：`Message` 增加 `tool_name`。
- 新增 `components/session/sessionTimeline.ts` 纯函数视图模型：
  - 解析助手行 `tool_calls` 建立 callId → 名称/参数映射，跳过仅承载工具调用的空助手行。
  - 兼容实时工具行（JSON envelope）与历史工具行（`tool_name` + 原始结果），统一成工具调用项。
  - `subagent` 工具项提升为子代理项：解析结果中的 `session_id` 关联 `childSessions`，合并报告；报告行不进主消息流。
  - 旧数据回退：无 `tool_name` 的回报按 `[agent_id] ` 前缀匹配尚未关联的子代理调用。
  - 输出保持消息数组顺序（调用顺序），相同时间戳稳定不重排。
- `ChatArea.tsx` / `MessageBubble.tsx`：消息流改为卡片 / 气泡式视觉；新增 `SubagentCard.tsx` 内联卡片（agent、目标摘要、状态、停止运行、展开子会话消息与最终结果）。
- 移除右侧 `SubagentPanel` 抽屉与顶栏入口；store 去掉抽屉态，改为按子会话缓存的 `childMessagesBySession` + `fetchChildMessages`，保留 `fetchChildSessions` / `cancelChildSession`。
- `store/streamChunk.ts`：工具调用分片到达前把已流式文本落为本地助手消息，保证「正文 → 工具 → 正文」顺序；`done` 时追加剩余正文。
- `App.tsx`：当前父会话收到 `subagent_report` 时刷新消息与子会话列表，并刷新已缓存的对应子会话消息。

## 测试与验证

- 后端：`subagent_runner` 回报行字段与事件 payload 单测。
- 前端：`sessionTimeline`、`SubagentCard`、`streamChunk`、store 子代理缓存单测；更新受影响测试，删除 `SubagentPanel` 测试。
- 命令：`cargo make ui-typecheck`、`cargo make ui-lint`、`cargo make ui-test`、`cargo make ui-build`、`cargo make rust-test-one subagent`、`cargo make docs-check`、`cargo make flow-check`。
