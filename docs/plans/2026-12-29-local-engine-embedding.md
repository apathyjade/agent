# 本机引擎嵌入模式执行计划

> 日期：2026-12-29
> 关联 PRD：`docs/prd/local-engine-embedding.md`
> 设计：`docs/design/2026-12-29-local-engine-embedding-design.md`

## 总览

| 阶段 | 对应任务卡 | OpenSpec change | 产物 |
|---|---|---|---|
| 1 | local-engine-embedding#1 | `approval-forever-wait` | 审批/澄清无限等待、取消唤醒、pending 清理 |
| 2 | local-engine-embedding#2 | `daemon-client-lifecycle` | client 层 ensure-daemon、二进制定位、stdio 守卫、桌面端收薄 |
| 3 | local-engine-embedding#3 | `protocol-contract` | `docs/specs/daemon-protocol.md`、protocol 类型/常量/错误码、server 映射 |
| 4 | local-engine-embedding#4 | `engine-sdk` | `crates/sdk` 引擎 SDK、工作区/会话便捷 API、事件订阅 |

依赖：#1 独立；#2、#3 可并行；#4 依赖 #2 与 #3。每阶段先写失败测试再实现（TDD），完成后跑定向测试，最后统一跑 `cargo make ci` + `docs-check`。

## 阶段 1：审批与用户确认无限等待

任务卡：local-engine-embedding#1（change：`approval-forever-wait`）

1. 测试先行：
   - `crates/agent/src/tools/approval.rs` 单测：启动请求后推进 tokio 时间超过原 120 秒仍为 pending；`cancel_session` 立即返回 `false` 并清空；drop future 后 pending 为空。
   - `crates/agent/src/clarify.rs` 与 `crates/api`：`session.cancel` 调用后审批与澄清 pending 都清空，回合结束。
   - 跨会话不阻塞测试：一个会话等待审批时另一会话可正常完成（用可控假/单元路径，不调用真实模型）。
2. 实现：
   - `approval.rs` 删除 `APPROVAL_TIMEOUT_SECS`、`tokio::time::timeout` 分支；所有工具统一等待。
   - `pending` 记录增加 `session_id`，新增 `cancel_session`；加 `PendingGuard` Drop 清理。
   - `api/src/session/turn.rs::cancel_session` 调用 `state.approval.cancel_session` 与 `state.clarification.cancel_turn`。
3. 文档：`docs/agents/architecture.md` 审批优先级/超时描述更新为无限等待与四种退出路径。
4. 验证：`cargo make rust-test-one approval`、`cargo make rust-test-one clarify`、`cargo make rust-test-one cancel`（按实际测试名调整）、`cargo make rust-clippy`。

## 阶段 2：daemon 生命周期下沉

任务卡：local-engine-embedding#2（change：`daemon-client-lifecycle`）

1. 路径与配置：
   - 将默认数据/配置目录解析与 `Paths`（或其等价结构）下沉 `agent-core::paths`，`api` 与 `sdk` 复用，`desktop` 经现有导出继续可用。
2. 测试先行（`crates/client`）：
   - 二进制定位顺序：显式路径 > `AGENT_SERVER_BIN` > 当前 exe 同目录 > `PATH`，失败提示。
   - 使用真实 `agent-server --pipe <临时端点>`：连接已有 daemon；无 daemon 自动拉起；握手成功；协议不兼容且空闲重启、`busy` 报错不杀（可用参数/假 daemon 覆盖）。
   - `EventCursor` 去重与补发行为单测。
3. 实现：
   - `crates/client/src/daemon.rs`：`DaemonLaunch`、`ensure_daemon`、`spawn_daemon`、`kill_daemon`、`connect_with_retry`、`wait_endpoint_closed`、`EventCursor`；依赖新增 `libc`（Unix 终止）。
   - `crates/desktop/src/app/remote.rs` 删除上述实现，改用 `agent_client::ensure_daemon`；保留 Tauri `RemoteState` 与事件泵。
4. stdio 守卫：
   - `crates/server/src/main.rs` 的 `run_stdio` 启动前探测默认本地端点（复用 client 连接逻辑，server 可新增对 client 的依赖，方向合法）；已有 daemon 时以退出码 3 退出并打印提示。
   - 测试：已有 pipe daemon 时 stdio 被拒绝；无 daemon 时既有 stdio 集成测试通过。
5. 文档：`docs/agents/architecture.md` 传输拓扑与 stdio 限制说明；`AGENTS.md` crate 表若新增路径模块/依赖方向变化则同步。
6. 验证：`cargo make rust-test-one pipe`、`cargo make rust-test-one daemon`、`cargo make rust-check`、`cargo make rust-clippy`。

## 阶段 3：协议契约与核心类型化

任务卡：local-engine-embedding#3（change：`protocol-contract`）

1. 测试先行（`crates/protocol`）：
   - 新增错误码与事件 topic 常量断言；
   - 核心参数结构体 serde 往返测试（字段名与当前 wire JSON 一致）。
   - `crates/server` 错误映射测试：`AppError::InvalidInput → INVALID_PARAMS`、`NotFound → 1003`、`Workspace → 1004`、模型未配置 → 1005、`Busy → 1001`。
2. 实现：
   - `crates/protocol`：新增错误码常量；补齐事件 topic 常量；新增引擎核心 RPC 参数结构体（`project.*`、`session.*`、`model.get_default_model`、`tool.respond_tool_approval`、`clarification.*`）。
   - `ToolApprovalRequest` 移入 `agent-core`（`agent` 侧 re-export 保持调用点不变），供 SDK 反序列化。
   - `crates/server/src/methods/*` 对应核心方法改用结构体解析参数；`params.rs` 增加 `AppError → RpcError` 映射。
   - 确认 `create_session` 在模型未配置/模型无效时返回稳定错误而非 INTERNAL。
3. 文档：新增 `docs/specs/daemon-protocol.md`（帧、握手、错误码、方法、事件、补发、并发、审批无限等待与退出路径、stdio 仅测试）；在 `docs/architecture.md` 与 `docs/agents/references.md` 加入链结。
4. 验证：`cargo make rust-test-one protocol`、`cargo make rust-test-one dispatch`、`cargo make docs-check`。

## 阶段 4：本机引擎 SDK

任务卡：local-engine-embedding#4（change：`engine-sdk`）

1. 测试先行（`crates/sdk`）：
   - 对真实临时 daemon 的集成测试：`Engine::connect_or_spawn`（临时目录、默认端点改名或隔离）→ `open_workspace`（复用已有 project、创建新 project、`init_git` 后 `create_session` 成功；非 git 且未开启 init 返回 `WorkspaceNotReady`）。
   - `model_id` 缺省且无默认模型返回 `ModelNotConfigured`。
   - 事件订阅：按 `session_id` 过滤；`since_seq` 重连补发去重（可用直接协议/服务端事件注入测试）。
   - 审批/澄清回应与取消的请求形状测试（mock transport）。
2. 实现（`crates/sdk`，包名 `agent-sdk`，依赖 `agent-client`、`agent-protocol`、`agent-core`）：
   - `Engine` / `EngineOptions` / `EngineError`；`connect` 与 `connect_or_spawn`。
   - `open_workspace`、`create_session`、`default_model`、`send_message_stream -> TurnHandle`、`cancel_session`、`respond_tool_approval`、`respond_clarification`、`list_pending_clarifications`、`request_value` 逃生口。
   - `subscribe_session` 按 `session_id` 过滤、内部 `EventCursor` 与 `reconnect()` 补发。
   - 默认不自动回应审批/澄清（保持无限等待语义），由调用方通过 `TurnHandle` 或引擎方法回应。
3. 文档：`docs/agents/architecture.md` crate 表加入 `crates/sdk` 与分层说明；SDK 用法示例写入 `docs/specs/daemon-protocol.md` 或 `docs/architecture.md` 链接。
4. 验证：`cargo make rust-test-one sdk`、`cargo make rust-clippy`、`cargo make ci`。

## 收尾与质量门

- 全量：`cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、`cargo make board-check`。
- 复核：无代码注释、`clippy -D warnings` 无 `unwrap/expect` 新增（按 clippy.toml）、未引入 HTTP/WS。
- 每个阶段完成并验证后更新对应 `openspec/changes/<name>/tasks.md` 勾选与任务卡 `verified` sha，最后按流程归档 change 与任务卡（不推送远端）。
