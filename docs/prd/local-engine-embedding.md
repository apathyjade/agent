---
status: approved
date: 2026-12-29
---
# 本机引擎嵌入模式 PRD

## 1. 背景与问题

项目已经拆成常驻 `agent-server` daemon + 瘦客户端：桌面端只是通过本地 IPC（Windows 命名管道 / Unix 域套接字）说 JSON-RPC 2.0 的一个客户端。下一步希望把同一服务层作为**本机引擎**提供给第三方应用/插件调用（无 UI、有本地 IPC 即可），单机单用户，不做多用户隔离与远程访问。

对照当前实现，存在这些缺口：

- **审批/澄清会永久挂起且语义不一致**：非 shell 工具审批 120 秒超时按拒绝处理，`shell` 审批无超时，`ask_user` 澄清无超时；`session.cancel` 不能唤醒正在等待的审批/澄清。按新决策，**所有工具审批与用户确认一律无限等待、不设超时**，等待只占用当前会话，不阻塞其他会话。
- **daemon 生命周期逻辑长在桌面端**：连接失败自动拉起、握手、协议不兼容时按 `busy` 重启、daemon 二进制定位都在 `crates/desktop/src/app/remote.rs`，第三方无法复用；`--stdio` 没有单例约束，外部误用会与常驻 daemon 双写同一个 SQLite。
- **缺少对外协议契约**：方法名在 `crates/protocol/src/methods.rs`，参数在 `crates/server/src/methods/*` 以 `serde_json::Value` 手工解析，没有方法/事件/错误码的对外文档与核心类型。
- **引擎调用不顺手**：`session.create_session` 强制先建 project，且要求工作区是已有提交的 git 仓库；模型未配置等错误只落到通用 internal 错误；`agent-client` 只有裸 `request/initialize/subscribe`。

## 2. 目标

1. 所有工具审批与用户确认统一为**无限等待**：移除现有超时；退出路径只有「收到回应 / `session.cancel` / 发起连接断开 / daemon 退出」。`session.cancel` 必须立即唤醒并清理 pending；任务中止或连接断开时不残留 pending 记录。
2. 把「连接常驻 daemon，连不上则拉起、重连、握手、按 `busy` 处理协议不兼容、终止旧 daemon」整套生命周期从桌面端下沉到 `agent-client`；明确 `agent-server` 二进制定位顺序；外部引擎只允许走本地 IPC，`--stdio` 保留给测试且不得作为外部入口。
3. 产出对外协议规范（帧、握手、错误码、方法、事件、补发、并发与审批语义），并为核心引擎 RPC 提供 protocol 侧参数类型与稳定错误码。
4. 新增本机引擎 SDK（Rust 先行）：封装 ensure-daemon、类型化调用、按 `session_id` 的事件订阅与补发、工作区/会话便捷创建（含项目复用、缺失时可选 git 初始化）、审批/澄清回应与取消。
5. 保持既有约束：单写者（只有 daemon 写 SQLite/配置）、同会话单回合 `busy`、事件 `seq`/`since_seq`/`turn_id` 语义、桌面端行为等价。

## 3. 非目标

- 不引入 HTTP / WebSocket / SSE / OpenAPI 传输，不做鉴权、TLS、多用户隔离或跨机访问。
- 不改事件广播模型为按连接路由（`client_name`、审批归属路由留作后续可选增强）。
- 不把 React 前端抽成独立 Web UI 包，不改桌面 UI 行为。
- 不迁移桌面端遗留 CLI 子命令直连数据库的问题（后续单独收口）。
- 不提供 JSON-RPC 之外的新协议分支；第三方其他语言以协议文档为准。

## 4. 设计、计划与实现

- 设计方案：`docs/design/2026-12-29-local-engine-embedding-design.md`
- 执行计划：`docs/plans/2026-12-29-local-engine-embedding.md`

## 5. 验收

- 全部工具审批与澄清无超时常量/无 `timeout` 包裹；等待期间其他会话正常执行；`session.cancel` 后 pending 归零且回合结束；连接断开时 pending 被清理。
- 桌面端启动流程改为调用共享的 client 生命周期实现，行为与现在等价（连接、拉起、握手、busy 保护）；外部引擎通过本地 IPC 连接同一 daemon，不产生第二个 SQLite 写者。
- `docs/specs/daemon-protocol.md` 完整描述对外协议；核心引擎 RPC 使用 protocol 类型与错误码，并有映射单测。
- 新增 `agent-sdk` 提供 `open_workspace` / `create_session` / 流式发送 / 订阅 / 回应审批与澄清 / 取消等 API，并有针对真实 daemon 的集成测试（不依赖真实模型）。
- 阶段门与质量门：`cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、`cargo make board-check` 通过。

## 6. 任务拆分

| id | 任务 | 预估 | 依赖 |
|---|---|---|---|
| local-engine-embedding#1 | 审批与用户确认改为无限等待且可取消、可清理 | 0.5d | — |
| local-engine-embedding#2 | daemon 连接/拉起生命周期下沉到 agent-client，限定 stdio 为测试传输 | 1d | — |
| local-engine-embedding#3 | 对外协议契约文档、核心参数类型与稳定错误码 | 1d | — |
| local-engine-embedding#4 | 本机引擎 SDK：工作区/会话便捷调用、事件订阅与审批/澄清处理 | 1d | #2, #3 |
