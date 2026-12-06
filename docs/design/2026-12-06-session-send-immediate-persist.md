# 发送即落库并显示用户消息（2026-12-06）

## 意图

落实 PRD「意图每轮识别与多轮澄清」的「发送即落库」：用户按下发送后，消息立即成为正式
会话消息（入库 + 展示），路由/拆解只决定这一回合的产物（聊天回复、澄清追问或计划预览）。
取消计划只是取消这次执行，不抹掉用户已经发出的消息，取消本身记入回合日志。

## 目标

- 发送消息时立即显示，且同一时刻已写入数据库。
- 有意图弹确认卡时，页面与库里都能看到这条用户消息。
- 取消计划后消息保留；确认执行或走普通聊天时不重复落库、不重复显示。
- 重新规划复用原消息。

## 非目标

- 不重构路由主流程，不删除 `intent_plan.decompose_message`。
- 不做消息撤回 / 删除。
- 不改动澄清追问的落库顺序。

## 方案

采用「拆解入口负责首次落库」：

1. 后端 `decompose_message` 在拆解前写入用户消息；`TurnLogBook` 的回合缓冲记录
   `user_message_id`，同一 `turn_id` 重复调用只落一次。消息随结果返回给前端。
2. `prepare_turn` 落库前先查该回合是否已有 `user_message_id`：有则复用，不再插入。
3. 前端 `requestPlan` 先本地追加用户消息（乐观显示），拿到后端结果后把本地临时消息
   替换为落库消息（真实 id）；拆解失败保留本地消息并提示。
4. `sendMessageStream` 在消息已由拆解落库时跳过本地追加（零意图聊天路径）。
5. `confirmPlan` / `cancelPlanConfirmation` 都不移除消息；`cancel_plan` 现有的
   「确认计划时取消」turn log 即为取消操作留痕。
6. `replanPlan` 把已存在的用户消息 id 传给拆解入口，避免重复落库；前端也不再追加消息。

## 兼容性

- 旧客户端不传 `existing_user_message_id`：按首次发送处理，行为不变。
- 直接调用非流式 `send_message`（无拆解）仍由 `load_turn_inputs` 落库，不受影响。
- 取消后消息保留是产品确认过的语义变化。

## 失败收尾（补充）

回合缓冲一旦创建就必须在所有错误路径上结束，否则会话会永久卡在 busy：

- `decompose_message`：领域校验放在建回合之前；建回合后的任何错误都 `finish(failed)`。
- `execute_plan`：准备阶段失败由外层兜底结束回合。
- `send_message`：`prepare_turn` 失败时结束已创建的回合。
- 兜底：若某回合超过 15 分钟没有任何日志活动，视为异常残留，在下一次发送/确认时
  自动结束（`settle_stale_turn`），不需要重启也能恢复。
- Busy 错误改为直白的用户提示，不再输出 `Busy: session ... busy with turn ...`。

## 开发期生效前提

桌面端连接常驻 `agent-server`，协议版本不变时会**复用已有进程**。所以只重编 desktop
不会改变服务端行为——旧的 daemon 会继续用旧逻辑报告 Busy，Windows 上还会锁住
`agent-server.exe` 让链接失败。`cargo make tauri-dev` 现在先结束旧 daemon
（`scripts/reset-daemon.mjs`）再构建 server，保证 dev 启动的是最新代码。

## 涉及文件

- `crates/api/src/state.rs`（回合缓冲记录 `user_message_id`）
- `crates/api/src/intent_plan.rs`（拆解即落库、返回消息、复用已有消息）
- `crates/api/src/session.rs`（发送时复用已落库消息）
- `crates/server/src/methods/intent_plan.rs`（RPC 参数）
- `crates/desktop/frontend/src/store/{sessionSlice,index}.ts`、`api/{plan,session}.ts`、`types`
