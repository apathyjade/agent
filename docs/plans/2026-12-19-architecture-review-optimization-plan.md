# 架构审查与整体优化计划

> 日期：2026-12-19
> 状态：待评审（尚未开工，未创建 OpenSpec change 与任务卡）
> 范围：全局架构（Rust workspace 10 个 crate + React 前端 + 根级流程/CI/文档）
> 方法：三条只读审查线（agent/features/llm/runtime/core · 前端 `src` · api/server/desktop/protocol/client）+ 根级配置人工核查；关键发现已回源码复核并标注 `file:line`。
> 约束：执行时每个工作包走 OpenSpec change + `docs/tasks/items/*.md` 任务卡，先测后改，`cargo make` 为唯一命令入口，不执行 `git push`。

## 1. 问题总结

### 1.1 并发与生命周期

| ID | 级别 | 问题 | 证据 |
|----|------|------|------|
| A1 | 高 | 工作流引擎持有 `ProviderRegistry` 全局锁等待整次 LLM 网络调用，阻塞所有会话与模型切换 | `crates/features/src/workflow/engine.rs:191-203` |
| A2 | 高 | 工作流引擎持有 `ToolRegistry` 全局锁等待工具执行（含 shell、审批最长 120s） | `crates/features/src/workflow/engine.rs:138-141` |
| A3 | 高 | `fast_loop` 用 `tokio::spawn` 分离流式任务，无 JoinHandle/取消令牌/超时，且发送错误全部吞掉，取消后仍可能执行写盘工具 | `crates/agent/src/fast_loop.rs:434,449,535,580` |
| A4 | 高 | 回合准入非原子：`send_message` 在 await 之后才 `begin`；`send_message_stream` 对同 `turn_id` 直接复用缓冲 | `crates/api/src/session.rs:898,998,1284`、`crates/api/src/state.rs:521` |
| A5 | 高 | 取消只 abort 后台子代理任务，被 abort 的 future 跳过 `turn_logs.finish`，会话残留 busy；协议声明 `session.cancel` 但 dispatch 无分支（`METHOD_NOT_FOUND`）；`session.unarchive_session` 恒返回错误 | `crates/api/src/subagent_runner.rs:65-114`、`crates/api/src/session.rs:1012,711`、`crates/protocol/src/methods.rs:16,24`、`crates/server/src/dispatch.rs:79,575` |
| A6 | 高 | 会话归档/删除不检查活动回合，Git 与 DB 操作非事务，中途失败造成数据/分支不一致 | `crates/api/src/session.rs:607,762,898` |
| A7 | 高 | SQLite 单连接全局锁、同步 rusqlite 直接在 async 中调用、无 WAL/busy_timeout、daemon 与 CLI 共用同一 DB；配置保存非原子覆盖且无跨进程锁 | `crates/core/src/db/repository.rs:21-23,43-48,74-76`、`crates/api/src/config.rs:653` |
| A8 | 高 | 桌面端握手 `since_seq=None` 后才订阅事件，连接窗口事件丢失且不补发（只在 `Lagged` 时补发）；客户端关闭四步竞态可能让请求永不返回 | `crates/desktop/src/app/remote.rs:75-76,128`、`crates/client/src/client.rs:117,149,188` |
| A9 | 中 | 每连接 outbox 无界 channel；死连接在已派发请求结束前不摘订阅；daemon 无优雅停机路径；传输层 async 直接跑同步 git2；`clarification.get_pending` 在 server 层直接锁 DB 解析业务 JSON | `crates/server/src/sink.rs:188,204`、`crates/server/src/connection.rs:57`、`crates/server/src/main.rs:150-151`、`crates/server/src/methods/session.rs:92`、`crates/server/src/methods/clarification.rs:24,34` |
| A10 | 中 | 技能环境探测持有 tokio Mutex 跨外部 CLI await，探测期间所有请求排队 | `crates/features/src/skills/mod.rs:95-102` |

### 1.2 分层与边界

| ID | 级别 | 问题 | 证据 |
|----|------|------|------|
| B1 | 中 | features 反向侵入引擎层：工作流引擎直接持 `ProviderRegistry`/`ToolRegistry` 自建 LLM+工具循环，绕过会话/记忆/trace；工作流模型与扫描器反而放在 `agent` 再由 `features` re-export | `crates/features/src/workflow/engine.rs:16,191`、`crates/features/src/workflow/models.rs:6`、`crates/features/src/workflow/scanner.rs:5` |
| B2 | 中 | 工具策略在 llm 层与 agent 层各一套（`ApprovalGate/ToolPolicy` vs `ScopedGate/RunPolicy`），规则易漂移 | `crates/llm/src/tool_policy.rs:1-21`、`crates/agent/src/tools/policy.rs` |
| B3 | 中 | `api/src/session.rs` 3424 行混合回合编排、提示词、持久化与两条近似 harness 循环，路径硬编码 `"fast"` | `crates/api/src/session.rs:1327,2516,2615` |
| B4 | 中 | 错误语义依赖字符串前缀匹配（`classify_loop_error` / `is_max_turns_error`） | `crates/agent/src/fast_loop.rs:61-69,417,479,502` |
| B5 | 低 | 工具身份以硬编码字符串多处判定（`"shell"`、`"ask_user"` 等），改名静默失效 | `crates/agent/src/tools/registry.rs:197,417,869`、`crates/llm/src/tool_policy.rs:197,250` |

### 1.3 上帝模块与重复实现

| ID | 级别 | 问题 | 证据 |
|----|------|------|------|
| C1 | 中 | `ToolRegistry` 约 1310 行：别名/开关、6 个重叠 runtime 组合 API、审批 gate、会话 gate、subagent 装配、MCP 注销、执行分发混在一起 | `crates/agent/src/tools/registry.rs:84-861,285-448` |
| C2 | 中 | `skills/mod.rs` 约 1319 行：CLI 参数拼装、ANSI/表格输出解析、变异语义推断、文件服务耦合 | `crates/features/src/skills/mod.rs:305-613,737-803` |
| C3 | 中 | `workspace/git.rs` 约 1150 行：libgit2 与 `git` CLI 双机制，阻塞 `Command::output()`，`ensure_identity` 写全局 git config | `crates/features/src/workspace/git.rs:97-890,291-308,340-356` |
| C4 | 中 | 两套几乎逐行重复的文件 watcher，线程无关闭通道，JoinHandle 直接 drop | `crates/features/src/agents/watch.rs:18-68`、`crates/features/src/prompts/watch.rs:14-68`、`crates/api/src/state.rs:260,322` |
| C5 | 低 | MCP 健康检查 worker / stderr 采集任务无取消通道，健康 worker 每 tick 持 connections 全局锁 | `crates/features/src/mcp/manager.rs:374-404,489-527` |

### 1.4 前端架构

| ID | 级别 | 问题 | 证据 |
|----|------|------|------|
| D1 | 高 | 流式分片写入全局 `messages/streamingContent`，`currentSession` 为发送时闭包值；切换会话后旧流内容追加到新会话并触发 `fetchSummaries` | `crates/desktop/frontend/src/store/streamChunk.ts:19,89-91`、`store/index.ts:108-139` |
| D2 | 高 | `selectSession` 串行 await 后直接 set 不校验当前 id，慢响应覆盖后选会话 | `crates/desktop/frontend/src/store/sessionSlice.ts:184-229` |
| D3 | 高 | 审批/澄清监听与队列挂在 `ChatArea` 局部 state，切到管理页即卸载，期间请求永久丢失 | `crates/desktop/frontend/src/components/session/ChatArea.tsx:383-387`、`ToolApprovalBar.tsx:34-62`、`ClarificationBar.tsx:36-55` |
| D4 | 中 | 约 26 个组件无 selector 整店订阅（含常驻 Sidebar、管理页），每个流式 token 触发大范围重渲染 | `Sidebar.tsx:20`、`McpManagerPage.tsx:171`、`PromptCatalogSection.tsx:74` |
| D5 | 中 | 多个 slice 用 `StateCreator<any>` 与 `set((state: any) => …)`，store 类型检查失效 | `store/sessionSlice.ts:108,167,240,325,393,473,490` |
| D6 | 中 | `gitSlice` 模块级单例绑定 `branch_merged` 监听且从不 unlisten，跨 slice 依赖靠 any | `store/gitSlice.ts:33-50,223-229` |
| D7 | 中 | `SettingsPage`（1263 行）与 `SettingsModal`（652 行）两套设置界面、各自维护 provider 表单与直调 api | `components/settings/SettingsPage.tsx:22,102`、`SettingsModal.tsx:26-42,63-70` |
| D8 | 中 | `SettingsModal` 仅在 isOpen 拉数据且 effect 省略依赖，数据可能过期/闭包漂移 | `components/settings/SettingsModal.tsx:63-70` |
| D9 | 中 | 上帝页面：`PersonaManagerPage` 创建/编辑对话框几乎完全重复；`SettingsPage` 混合四个 tab 与内联 PromptForm | `components/management/PersonaManagerPage.tsx:43-62,249-270,639-781`、`SettingsPage.tsx:49-1300` |
| D10 | 中 | 跨组件通信使用 `window` CustomEvent 绕过 store，监听方未挂载时事件静默丢失 | `components/management/HealthCenter.tsx:238-242`、`ProjectGitBar.tsx:236`、`ProjectDetailPanel.tsx:85-86` |
| D11 | 中 | 组件直调 `api/` 自管服务端状态，绕过 store，跨组件不同步 | `components/common/Sidebar.tsx:6-7,41,64,166` |
| D12 | 中 | 类型无单一事实源：`types/index.ts` 850 行混放领域类型与解析断言，IPC 类型散落 `api/*.ts` | `types/index.ts:167-200`、`api/session.ts:159-242`、`api/management.ts:510-562` |
| D13 | 中 | `InstallProgressBar` 定时 effect 依赖不完整且 `isDone` 依赖进度值，进度变化反复清定时器 | `components/management/RuntimeManagerPage.tsx:85-107` |
| D14 | 低 | `McpManagerPage` 每 5s 无条件轮询，无可见性判断与错误处理 | `components/management/McpManagerPage.tsx:176-180` |
| D15 | 低 | 消息列表无虚拟化，`ChatArea` 订阅 17 个 store 字段并全量 map 渲染 | `components/session/ChatArea.tsx:50-66,285-305` |

### 1.5 验证、文档与流程

| ID | 级别 | 问题 | 证据 |
|----|------|------|------|
| E1 | 高 | CI 实际不会触发：workflow 监听 `main`，远端默认分支是 `master` | `.github/workflows/ci.yml:3-7`；`git branch -a` 显示 `origin/HEAD -> origin/master` |
| E2 | 高 | CI 质量门不完整：前端 tsc 设 `continue-on-error: true`、无 eslint/vitest；`cargo clippy`/`cargo test` 在 `crates/desktop` 下只覆盖单包；不跑 `docs-check`、`server-test` | `.github/workflows/ci.yml:49-55,71-74,110-112` |
| E3 | 中 | README 已过时：React 18、单 crate 目录树、`npm install`、内置 calculator 工具 | `README.md:11-46,55-66` |
| E4 | 低 | 架构文档漂移：提及已不存在的 `calculator` 测试等 | `docs/agents/architecture.md:135` |
| E5 | 中 | 看板积压：8 张「待验收」、1 张「待办」（`intent-mcp-narrowing`）、约 15 个未归档 openspec change | `docs/tasks/items/`、`openspec/changes/` |

### 1.6 根因归纳

1. **共享资源所有权缺失**：注册表/DB 用粗粒度全局锁并跨 await 持有，后台任务无取消句柄与超时，靠丢弃 future 收尾。
2. **会话与回合生命周期没有单一状态机**：准入、取消、归档、删除各自为政，持久化与 Git 副作用无事务边界。
3. **领域概念没有单一事实源**：工具策略、设置界面、IPC 类型跨 crate/跨组件复制，靠字符串与 CustomEvent 等隐式契约串联。

## 2. 优先级与执行计划表

优先级定义：**P0** 正确性/稳定性（卡死、取消失效、数据错乱、质量门失效）；**P1** 架构边界与高发前端缺陷；**P2** 可维护性拆分与性能；**P3** 文档与积压。

| WP | 优先级 | 工作包（建议 change 名） | 解决的问题 | 主要改动面 | 依赖 | 规模 | 验收 |
|----|--------|--------------------------|------------|------------|------|------|------|
| WP-00 | P0 | 质量闸门修复（`ci-quality-gate`） | E1, E2, E4 | `.github/workflows/ci.yml`、`Makefile.toml`、`docs/agents/architecture.md` | 无 | S | 本地 `cargo make ci` 通过；workflow 分支/命令与 `Makefile.toml` 一致；clippy/test 覆盖全 workspace，tsc 不再吞错，eslint/vitest/docs-check 进 CI |
| WP-01 | P0 | 工作流引擎锁与阻塞治理（`workflow-lock-scope`） | A1, A2, A10 | `features/src/workflow/engine.rs`、`features/src/skills/mod.rs`（env_status） | 无 | M | 新测试：慢 provider/慢工具下并发请求不被全局锁阻塞；无锁跨 await；超时/取消生效 |
| WP-02 | P0 | 回合取消与会话生命周期状态机（`turn-cancel-lifecycle`） | A3, A4, A5, B4 | `agent/src/fast_loop.rs`、`api/src/session.rs`、`api/src/state.rs`、`api/src/subagent_runner.rs`、`protocol/src/methods.rs`、`server/src/dispatch.rs` | WP-00 | L | 并发 `send_message` 仅一个回合获准；`session.cancel` 可取消主会话回合并正确写 turn log / 释放 busy；接收端断开后后台流式任务停止；错误分类不再靠字符串前缀；补协议/派发一致性测试 |
| WP-03 | P0 | DB 与阻塞 IO 治理（`db-git-blocking-io`） | A7, A9（同步 git/传输层锁 DB）、`config` 原子写 | `core/src/db/repository.rs`、`api/src/config.rs`、`api/src/session.rs`、`server/src/methods/session.rs`、`server/src/methods/clarification.rs` | WP-00 | M | 启用 WAL/busy_timeout 与事务边界；async 路径不再直接同步 rusqlite/git2（`spawn_blocking`）；配置原子写；`clarification.get_pending` 业务回流 api；并发读写测试 |
| WP-04 | P0 | 连接层可靠性（`daemon-connection-reliability`） | A8, A9（outbox/停机） | `desktop/src/app/remote.rs`、`client/src/client.rs`、`server/src/sink.rs`、`server/src/connection.rs`、`server/src/main.rs` | WP-00 | M | 握手+首帧订阅无事件缺口（带 `since_seq` 或原子订阅）；客户端关闭竞态测试；outbox 有界背压/断开策略；死连接摘订阅；daemon 可优雅停机 |
| WP-05 | P0 | 前端流式路由与会话切换竞态（`frontend-stream-session-routing`） | D1, D2 | `frontend/src/store/streamChunk.ts`、`store/index.ts`、`store/sessionSlice.ts` | WP-00 | S | 流式中途切会话不再污染新会话；乱序 `selectSession` 响应被丢弃；补 vitest 用例 |
| WP-06 | P1 | 审批/澄清监听全局化（`global-approval-listeners`） | D3 | `frontend/src/store/*`、`ChatArea.tsx`、`ToolApprovalBar.tsx`、`ClarificationBar.tsx` | WP-05 | M | 离开聊天页审批/澄清事件不丢，回到页面可恢复；未挂载页面时由 store 持有队列；补测试 |
| WP-07 | P1 | store 类型/订阅/事件总线治理（`store-type-subscriptions`） | D4, D5, D6, D10, D11, D13 | `frontend/src/store/*`、`types/index.ts`、`Sidebar.tsx`、`HealthCenter.tsx`、`ProjectGitBar.tsx`、`ProjectDetailPanel.tsx`、`RuntimeManagerPage.tsx` | WP-05 | L | 去掉 `StateCreator<any>`（保持无语义变化）；高频组件改 selector；`gitSlice` 监听从 mount/unmount 生命周期管理；CustomEvent 改为 store 动作；修正 InstallProgressBar effect |
| WP-08 | P1 | 工作流与工具策略分层收口（`workflow-tool-policy-layering`） | B1, B2, B4, B5 | `features/src/workflow/*`、`agent/src/tools/*`（registry/policy）、`llm/src/tool_policy.rs`、`agent/src/orchestrator/*` | WP-02 | L | 工作流经引擎/会话服务接口执行（不再自持注册表与循环）；工具策略单一归属（llm 或 agent 只留一份）；工具身份用常量/枚举；分层测试 `cargo test -p agent-features -p agent-engine -p agent-llm` |
| WP-09 | P1 | api/session 拆分与 server 业务回流（`session-service-decomposition`） | B3, A5（unarchive 死路径） | `api/src/session.rs`、`api/src/turn_harness.rs`、`api/src/subagent_runner.rs`、`server/src/methods/*` | WP-02, WP-03 | L | `session.rs` 拆为回合编排/持久化/流式适配模块；两条近似 harness 循环合一或显式收敛；`"fast"` 路径参数化；`unarchive_session` 实现或移除协议常量；行为回归测试 |
| WP-10 | P2 | 后端上帝模块拆分（`backend-module-decomposition`） | C1, C2, C3, C5, A10 持久侧 | `agent/src/tools/registry.rs`、`features/src/skills/mod.rs`、`features/src/workspace/git.rs`、`features/src/agents/watch.rs`、`features/src/prompts/watch.rs`、`features/src/mcp/manager.rs` | WP-08 | L | ToolRegistry 拆为注册表/装配/审批门；watcher 共用一套带关闭通道；git 统一机制；MCP worker 可取消；技能 CLI 解析与领域服务分离 |
| WP-11 | P2 | 设置/管理页面收敛与类型单一源（`settings-pages-consolidation`） | D7, D8, D9, D12 | `SettingsPage.tsx`、`SettingsModal.tsx`、`PersonaManagerPage.tsx`、`types/index.ts`、`api/*.ts` | WP-07 | L | 设置只剩一套实现（或 Modal 复用 Page 的组件/store）；Persona 对话框去重；IPC 类型按领域集中定义并与后端对齐 |
| WP-12 | P2 | 前端渲染性能（`frontend-render-perf`） | D14, D15 | `components/session/ChatArea.tsx`、`McpManagerPage.tsx` | WP-07 | M | 长会话虚拟化或分片渲染；MCP 轮询按可见性启停；测试覆盖轮询条件与列表增量渲染 |
| WP-13 | P3 | 文档与积压清理（`docs-backlog-cleanup`） | E3, E5（E4 已在 WP-00） | `README.md`、`docs/tasks/*`、`openspec/changes/*` | 无 | S | README 与现状一致；pending/待验收卡逐张验收归档；`cargo make docs-check` 通过 |

## 3. 批次与并行安排

| 批次 | 内容 | 可并行条件 |
|------|------|------------|
| Wave 0 | WP-00 | 单独先做，让后续每个包都有可信验证 |
| Wave 1 | WP-01 ∥ WP-02 ∥ WP-03 ∥ WP-04 ∥ WP-05 | 改动面互不重叠；WP-02 与 WP-04 共同涉及协议时串行合入 |
| Wave 2 | WP-06 ∥ WP-08 ∥ WP-09 | 均依赖 WP-02/WP-05 完成；WP-08→WP-09 有先后时先 WP-08 |
| Wave 3 | WP-07 ∥ WP-10 ∥ WP-12 | WP-07 依赖 WP-05/06；WP-10 依赖 WP-08/09；WP-12 依赖 WP-07 |
| Wave 4 | WP-11 ∥ WP-13 | WP-11 依赖 WP-07；WP-13 可随时做，放最后统一收口 |

## 4. 执行细则

1. **每个 WP 开工前**：建任务卡 `docs/tasks/items/<slug>.md`（`status: 进行中`，`change: <slug>`），写 OpenSpec change（`proposal.md` → `design.md` → `tasks.md`），按 TDD 先补失败测试。
2. **验收口径**：每个 WP 至少跑对应包的 `cargo make rust-test` / `cargo make ui-test`（或定向测试）；合入前跑一次 `cargo make ci` 与 `cargo make docs-check`。
3. **批次闸门**：每个 Wave 结束后跑全量 `cargo make ci` + `cargo make server-test`，确认无回归再进下一 Wave。
4. **改动约束**：遵守根 `AGENTS.md`（无 `unwrap/expect`、无 `as any`、注释简体中文、SQL 参数化、不 `git push`）。
5. **不混包**：结构性拆分（WP-08/09/10/11）不做行为变更；行为修复（WP-01..06）不做顺手重构，避免回滚困难。
6. **顺序理由**：先修验证闸门（WP-00）再动并发/生命周期（WP-01..05，当前最高风险）；前端正确性缺陷独立成包尽快修；结构性收口放其次，避免在错误的接口上做拆分。

## 5. 待确认

- 执行时是否按上述顺序全部推进，还是先只做 P0（WP-00 ~ WP-05）再评估。
- 看板积压（E5）是随 WP-05 一并验收归档，还是单独处理。
