# 会话内容展示优化 — 短设计

> 日期：2026-12-17
> 状态：待批准

## 意图

主消息流现在把子代理调用内联展开，展开后目标、最终回报和子会话全部塞在主对话里，过程细节干扰阅读。目标是把主消息流收敛为精简的单行过程状态；子代理完整链路改到独立子页面查看，可返回主会话。

## 目标

- 子代理在主消息流只显示一行类似 loading 的执行状态（agent 名、状态、时间、运行中可停止），点击进入子页面。
- 子页面替换消息流区域，展示子代理完整回复链路（任务目标、子会话消息与折叠工具卡、最终回报），顶部提供返回。
- 主 agent 流程项（工具调用、子代理调用）默认收起为单行；工具卡折叠态不再显示参数预览。

## 非目标 / 反目标

- 不改后端 IPC、store 数据结构与落库格式。
- 不折叠主 agent 的 assistant 文本消息（仅流程项收起）。
- 不新增 OpenSpec 变更目录（当前仓库未启用 openspec/）。

## 约束

- 复用现有 `childMessagesBySession` / `fetchChildMessages` / `cancelChildSession` 与 `buildSessionTimeline`。
- 前端注释保留简体中文；测试用 vitest + testing-library。
- 保持主会话滚动位置。

## 方案

- **选定：子页面替换消息流区域**。实现简单、无浮层竞争，返回即恢复主会话。
- 弃用：右侧抽屉 / 弹窗。主会话可见，但占宽度且返回语义不清晰。

## 设计

1. **SubagentCard**：取消内联展开；折叠态只渲染单行状态条（图标/spinner + agent + 状态徽标 + 时间 + 停止 + `查看 ›`），整体点击触发 `onOpen(item)`，停止按钮 `stopPropagation`。
2. **ChatArea**：维护 `subagentStack: TimelineSubagentItem[]`（支持嵌套子代理返回上一级，空栈即主会话）。选中时消息流区域渲染新组件 `SubagentDetailView`；打开时记录主消息流滚动位置，返回后恢复；打开时若未缓存子会话消息则调用 `fetchChildMessages`。
3. **SubagentDetailView**：顶栏 `← 返回主会话` + agent/状态 + 运行中停止；内容区展示任务目标（若有）、子会话时间线（`buildSessionTimeline(childMessages)` 渲染 `MessageBubble` / `ToolCallCard` / 嵌套 `SubagentCard`）、最终回报（若有）；加载中 / 未创建 / 无消息给对应空态。
4. **ToolCallCard**：折叠态只保留标题行（图标 + 工具名 + 状态 + 时间 + 展开），删除折叠态参数预览行；展开内容不变。
5. **测试**：更新 `SubagentCard.test.tsx`（点击触发 onOpen、不再内联展示目标/回报/子会话）；新增 `SubagentDetailView.test.tsx`（目标/回报/消息链路/加载与空态/返回）；`ChatArea` 打开与返回流程覆盖；类型检查与 lint。

## 待实现者决定

- 子页面空态与加载态的视觉细节沿用现有 `Empty` / `Loader2` 风格。
