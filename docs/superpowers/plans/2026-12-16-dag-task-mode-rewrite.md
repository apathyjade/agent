---
title: DAG 任务模式重写（基于 TurnHarness）实施计划
date: 2026-12-16
status: completed
spec: docs/superpowers/specs/2026-12-16-dag-task-mode-rewrite-design.md
prd: docs/prd/dag-task-mode-rewrite.md
change: dag-task-mode-rewrite
---

# DAG 任务模式重写（基于 TurnHarness）实施计划

## Goal

按旧产品语义恢复 `auto / todo / dag` 三档任务模式、`plan_dag` 工具、DAG 调度与前端 DAG 视图；**不恢复**已删除的旧链路（`ExecutionRuntime` / `orchestrator` / `workers` / `TaskGraph` / `TurnDagRunner`），全部基于当前 `TurnHarness` / `ToolLoop` 重写。

**Architecture**：`core` 恢复枚举与提示词 → `agent` 定义 `plan_dag` 工具契约与 `DagRunner` trait → `api` 注入工具并实现 `HarnessDagRunner`（节点为隔离的静默内存回合，复用 `ToolLoop::run`）→ 前端恢复三档与 DAG 面板。

**Tech Stack**：Rust（Tokio / async-trait / serde / schemars / Rig v0.46）+ React 19 / TypeScript / Zustand / vitest / testing-library。

**Spec**：`docs/superpowers/specs/2026-12-16-dag-task-mode-rewrite-design.md`（唯一行为依据）。

## Global Constraints

- **禁止恢复旧链路代码**：不创建 `orchestrator/`、`workers/`、`TaskGraph`、`ExecutionRuntime`、`TurnDagRunner`；不 `git revert` 旧删除提交，全部新写。
- **构建入口**：只用 `cargo make <task>`，不裸跑 `cargo` / `pnpm` / `npx`。
- **注释/文档**：新增或改写的注释与文档用简体中文；标识符、日志、错误里的英文保持英文。
- **TDD**：每个任务先写失败测试并运行确认失败，再写最小实现，再跑测试通过。
- **提交**：每个任务通过后本地 `git commit`；**禁止 `git push`**。
- **节点执行边界**：不创建子会话、不写父会话消息、不推 `stream_chunk` / `execution_log`；节点进度只经 `TaskStateStore` 写 `session_task_state` 并推 `task_state_updated`。
- **截断安全**：结果摘要统一用 `agent_core::util::truncate_chars`（或据此实现的行级截断），禁止按字节切片。
- **不新增取消按钮/RPC**：中止仅在父 future 被 drop 时由 Drop guard 尽力完成（abort 节点任务 + 标 `skipped` 落库）。
- **裁剪旧契约**：`PlanDagArgs` / `DagNode` / `DagEdge` 字段与 `deny_unknown_fields`、校验错误文案（含 `DAG 中存在依赖循环`、锁定文案 `任务模式已锁定为 '<mode>'，请继续使用该表示方式`）与旧版一致。
- **clippy**：禁 `unwrap`/`expect`（测试可用 `expect` 的既有惯例除外，生产代码不新增）。

## Review Focus

1. **锁定共享**：`auto` 下 `todo_write` 与 `plan_dag` 必须共享同一个 `Arc<TaskTurn>`，否则双向互斥失效。
2. **校验失败不副作用**：validate 必须在 `claim` / `store.save` 之前；失败不得改变锁定或覆盖已有载荷。
3. **调度分区**：只读角色（`ConcurrencyClass::ReadParallel` 且有效工具全只读）批内 `join_all`；写角色、`Exclusive`、未知角色、命中 `AgentMode::Primary` 的目录角色一律串行独占。
4. **上游范围**：节点输入只注入 `needs ∪ edges` 的直接上游结果，不注入整图/祖父结果；截断后再拼。
5. **失败与重规划**：失败节点标 `failed`，未开始下游标 `skipped`；同回合再次 `plan_dag` 因 `claim(Dag)` 幂等可重规划并覆盖载荷。
6. **取消**：父 future drop 时 Drop guard 用 `JoinHandle::abort`（或 `JoinSet` drop）中止运行中节点，并 spawn 尽力把未完成节点标 `skipped` 落库；不得阻塞 drop。
7. **不泄漏到父会话**：节点回合不调用 `send_message_stream` / `subagent_runner`，不插入 messages/sessions 表，不推流式事件。
8. **角色解析**：运行时 `AgentCatalog` 定义优先；未命中回退 `AgentProfile::by_name`；目录命中 `AgentMode::Primary` 或未知角色记 `log::warn!`，用默认角色（`AgentProfile::EDITOR`）并强制串行。

---

## Task 1：core 恢复 `TaskMode::Dag`

**Files**
- Modify：`crates/core/src/task_mode.rs`

**Step 1：先改测试（失败）**
- `parse_accepts_known_modes_only` 改为断言 `TaskMode::parse("dag") == Some(TaskMode::Dag)`、`parse("DAG") == None`。
- `as_str_round_trips` 循环加入 `TaskMode::Dag`，断言 `dag.as_str() == "dag"`。

**Step 2：运行确认失败**
- `cargo make rust-test-one parse_accepts_known_modes_only`（预期无 `Dag` 变体/断言失败）。

**Step 3：最小实现**
- `TaskMode` 增加 `Dag` 变体（注释：基于依赖图执行）。
- `as_str`：`Dag => "dag"`。
- `parse`：`"dag" => Some(TaskMode::Dag)`，删除 `"todo" | "dag" => Todo` 的降级分支，更新模块与函数文档注释。

**Step 4：验证**
- `cargo make rust-test-one task_mode`；`cargo make rust-check`（检查枚举 match 遗漏处，预期 `api/task_protocol.rs` 报错，下一任务修）。

**Step 5：提交**
- `git add crates/core/src/task_mode.rs && git commit -m "feat(core): restore dag task mode variant"`

---

## Task 2：core 提示词片段与 id

**Files**
- Modify：`crates/core/src/prompts/ids.rs`
- Create：`crates/core/src/prompts/builtin/task_protocol/dag.md`
- Modify：`crates/core/src/prompts/builtin/task_protocol/auto.md`

**Step 1：失败测试**
- 在 `crates/core/src/prompts`（或 `task_mode.rs` 所在一侧已有提示词目录测试旁）新增测试：`builtin_catalog_contains_dag_protocol` 断言 `ids::ALL` 含 `TASK_PROTOCOL_DAG` 且 `catalog.get(ids::TASK_PROTOCOL_DAG)` 包含 `plan_dag`；`auto_protocol_mentions_both_tools` 断言 auto 片段含 `todo_write` 与 `plan_dag`、锁定说明与 `拿不准`。

**Step 2：运行确认失败**
- `cargo make rust-test-one dag_protocol`。

**Step 3：实现**
- `ids.rs`：新增 `pub const TASK_PROTOCOL_DAG: &str = "task_protocol.dag";` 并加入 `ALL`。
- 新建 `dag.md`（frontmatter 参照 `todo.md`：`id: task_protocol.dag`、title「任务协议（DAG 模式）」、category `task_protocol`、description）正文用中文写明：
  - 先用 `plan_dag` 拆依赖图再执行；
  - `edges`/`needs` 只表达真实依赖，图必须无环；
  - 只读节点可并行，写入节点串行；
  - 每节点写清 `role`、`instruction` 与所需上游结论；
  - 只在节点失败后重规划，不要每轮重建图。
- `auto.md` 补回选型阈值：可独立推进子任务 ≥2、涉及文件 ≥3、可并发角色 ≥2 时用 `plan_dag`，否则用 `todo_write`；二者只用一种、首次调用锁定；拿不准用 `todo_write`。

**Step 4：验证**
- `cargo make rust-test-one task_protocol`（提示词目录覆盖测试）。

**Step 5：提交**
- `git add crates/core/src/prompts && git commit -m "feat(core): add dag task protocol prompt"`

---

## Task 3：agent `plan_dag` 工具契约与校验

**Files**
- Create：`crates/agent/src/tools/plan_dag.rs`
- Modify：`crates/agent/src/tools/mod.rs`（`pub mod plan_dag;`）

**Step 1：失败测试（写在 `plan_dag.rs` `#[cfg(test)]`）**
- `validate_rejects`：空 nodes、空 id、重复 id、`needs` 未知、`needs` 自依赖、edge 未知端点、edge 自环、两节点/三节点环（`a->b->a`、`a->b->c->a`）分别返回 `Err`，环文案含 `DAG 中存在依赖循环`。
- `validate_accepts_diamond_and_mixed_edges`：同一依赖只在 `needs` 或 `edges` 任一出现均可通过。
- `apply_persists_initial_payload_then_calls_runner`：MockStore 记录 save payload；MockRunner 记录调用次数；首次成功调用后 payload 为 `kind:"dag"` 且含 `rationale/nodes/edges`，返回 runner 结果。
- `apply_validation_failure_has_no_side_effects`：非法图返回 `Err`，store 调用次数 0，`turn.chosen` 仍为 `None`。
- `plan_dag_and_todo_write_share_lock_both_directions`：同一 `Arc<TaskTurn>` 下 `plan_dag` 后再 `todo_write` 报锁定错误（`'dag'`），反向报 `'todo'`；手动 pinned 模式预置生效。

**Step 2：运行确认失败**
- `cargo make rust-test-one plan_dag`。

**Step 3：实现**
- 结构体与旧契约一致：
  - `PlanDagArgs { rationale: String, nodes: Vec<DagNode>, edges: Vec<DagEdge> }`（`deny_unknown_fields`）
  - `DagNode { id, role, instruction, #[serde(default)] needs: Vec<String> }`（`deny_unknown_fields` + `Serialize`/`Deserialize`/`JsonSchema`）
  - `DagEdge { from, to }`（同上）
  - `DagRequest { rationale, nodes, edges }`
  - `#[async_trait] pub trait DagRunner: Send + Sync { async fn run(&self, session_id: &str, request: DagRequest) -> Result<String, String>; }`
  - `PlanDag { turn: Arc<TaskTurn>, runner: Arc<dyn DagRunner> }`，`new(turn, runner)`，`apply(args)`。
- `validate`：节点非空；id 非空且唯一；`needs` 引用存在且非自身；edges 两端存在且非自环；Kahn 拓扑判环（`HashMap` 入度 + 邻接表）返回 `DAG 中存在依赖循环`。
- `apply`：`validate` → `self.turn.claim(TaskMode::Dag).await?` → 序列化 `{kind:"dag", rationale, nodes, edges}` → `TaskStateStore::save(..., TaskMode::Dag, &payload)` → `runner.run(&self.turn.session_id, DagRequest{...}).await`。
- `impl Tool for PlanDag`：`NAME = "plan_dag"`，中文 description（先拆图、真实依赖、无环、只读并行写串行、失败才重规划），`parameters` 用 `args_schema::<PlanDagArgs>()`，annotations 与旧版一致（`计划有向无环图`，非只读/非破坏/非开放世界），`call` 调 `apply` 并 `map_err(ToolExecutionError::other)`。

**Step 4：验证**
- `cargo make rust-test-one plan_dag`；`cargo make rust-check`（api 处 match 仍待 Task 4 修）。

**Step 5：提交**
- `git add crates/agent/src/tools/mod.rs crates/agent/src/tools/plan_dag.rs && git commit -m "feat(agent): add plan_dag tool contract and validation"`

---

## Task 4：api 任务协议与工具名单

**Files**
- Modify：`crates/api/src/task_protocol.rs`

**Step 1：改测试（失败）**
- `each_mode_fragment_names_its_tool`：`TASK_PROTOCOL_DAG` 含 `plan_dag`；auto 同时含 `todo_write` 与 `plan_dag`。
- `allowed_task_tools_by_mode`：`Auto == ["todo_write","plan_dag"]`（顺序固定）、`Todo == ["todo_write"]`、`Dag == ["plan_dag"]`。
- `fragment_matches_mode`：`task_protocol_text(_, TaskMode::Dag)` 含 `common` 与 `dag` 片段，不含 auto/todo。

**Step 2：运行确认失败**
- `cargo make rust-test-one task_protocol`。

**Step 3：实现**
- `task_protocol_text` match 增 `TaskMode::Dag => ids::TASK_PROTOCOL_DAG`。
- `allowed_task_tools(mode)` 恢复按模式返回：`Auto => ["todo_write","plan_dag"]`、`Todo => ["todo_write"]`、`Dag => ["plan_dag"]`；更新文档注释。

**Step 4：验证**
- `cargo make rust-test-one task_protocol`。

**Step 5：提交**
- `git add crates/api/src/task_protocol.rs && git commit -m "feat(api): restore dag task protocol and tool list"`

---

## Task 5：api `HarnessDagRunner` 调度器

**Files**
- Create：`crates/api/src/dag_runner.rs`
- Modify：`crates/api/src/lib.rs`（`mod dag_runner;`，按现有模块可见性）
- Possibly modify：`crates/api/src/task_runtime.rs`（仅当需要暴露保存辅助；不恢复旧 `TurnDagRunner`）

**内部结构（可测性边界）**
- 纯函数/结构：`NodeStatus`（`pending/running/completed/failed/skipped`）、`DagPayload`/`DagNodeState`、`upstream_of(node, request)`（`needs ∪ edges.to==id`）、`ready_nodes`、`partition_ready`（read parallel batch vs serial）。
- `ResolvedRole { name, system_prompt, tools: Option<Vec<String>>, concurrency, force_serial }` 与 `resolve_role(session_ctx, role)`：
  1. `catalog.get(role)` 命中：若 `def.mode == AgentMode::Primary` → `log::warn!`，回退默认角色 `EDITOR` + `force_serial = true`；否则 system prompt 用 `def.system`，角色工具边界用 `def.tools`，并发类别按 `AgentProfile::by_name(&def.id)` 或回退 `WriteSerial`（未知类别强制串行）。
  2. 目录未命中：`AgentProfile::by_name(role)` 命中 → system prompt 取提示词目录 `profile.prompt_id`，工具边界 `profile.tools`，并发类别 `profile.concurrency`。
  3. 都未命中：`log::warn!("unknown agent role '{role}'; falling back to default serial role")`，默认 `EDITOR` 并 `force_serial = true`。
- `RunContext`（由 `session.rs` 在构造 runner 时快照，含）：`session_id`、`model_id`、`workspace`、`tools_enabled`、会话/意图工具上限 `tool_ceiling`、`RunPolicy`、`Arc<PromptCatalog>`、`Arc<RwLock<Arc<AgentCatalog>>>`、`Arc<Mutex<ProviderRegistry>>`、`Arc<Mutex<ToolRegistry>>`。
- `#[async_trait] pub(crate) trait NodeExecutor: Send + Sync { async fn execute(&self, node: &DagNode, input: &str, role: &ResolvedRole, allowed_tools: Option<Vec<String>>) -> Result<String, String>; }`
  - 生产实现 `HarnessNodeExecutor`：构造 `ToolLoop::new(providers, tools).with_workspace(workspace).with_session_id(Some(session_id)).with_policy(policy).with_max_iterations(turn_budget)`，无 `with_task_extras`、无 `subagent_agents`；调用 **`ToolLoop::run(&model_id, vec![Message::System{role prompt}, Message::User{input}], tools_enabled, allowed_tools)`**（非流式入口，`TurnOutcome.output` 即节点结果）；不调用 `send_message_stream` / `subagent_runner`。
- `HarnessDagRunner { store: Arc<dyn TaskStateStore>, context: RunContext, executor: Arc<dyn NodeExecutor> }` 实现 `DagRunner`；`run` 委托 `run_dag(store, executor, context, request)`。
- `DagRunner` 生命周期：`PlanDag` 已先落 `pending` 初始 payload；runner 每步保存状态。

**Step 1：先写失败测试（`dag_runner.rs` `#[cfg(test)]`，用 `FakeExecutor` + `RecordingStore`）**
- `dependency_order_and_direct_upstream_only`：图 `a -> b -> c`（needs/edges 混用）；门控让执行按序释放；断言每次 `FakeExecutor` 收到的 `input`：`b` 含 `a` 结果、`c` 含 `b` 结果且不含 `a` 独有标记；最终返回串含 `dag completed: 3 of 3 steps`。
- `read_parallel_batch_and_serial_write`：三个只读角色（explorer/reviewer/researcher）+ 一个 editor 无依赖；FakeExecutor 用 barrier/Notified 卡住只读节点，断言三者同时进入（并发批）且 editor 在批完成后才启动。
- `unknown_role_and_primary_role_fall_back_serial`：未知 role 与目录 `AgentMode::Primary` 角色各存在时，断言 `force_serial`、使用默认角色提示、且即使同批有只读角色也不与其它节点并发。
- `failure_blocks_downstream`：`a -> b`，`a` 返回 Err；断言 `a=failed`、`b=skipped`、返回 Err 含失败摘要；store 最后一次 payload 匹配。
- `replan_overwrites_payload`：连续两次 `run`（模拟同回合重规划），第二次 payload 覆盖第一次并重新调度。
- `node_result_truncated_by_chars`：节点输出超长中文，断言持久化结果长度按字符截止且为合法 UTF-8/JSON（用 `truncate_chars`）。
- `cancel_on_parent_drop`：`tokio::time::timeout` 内 spawn runner future 并 `abort()`；等待短时间后断言节点执行 future 被取消（FakeExecutor 的 drop/取消计数）且 store 收到含 `skipped` 的最终载荷（或至少未把节点写成 completed）。
- `no_streaming_or_child_session`：由 `HarnessDagRunner` 构造路径/测试断言其 executor 不接触 `events` 推流（`RecordingEventSink` 只收到 `task_state_updated`，无 `stream_chunk`/`execution_log`；`FakeExecutor` 无 session 插入）。

**Step 2：运行确认失败**
- `cargo make rust-test-one dag_runner`。

**Step 3：实现调度主循环**
1. 根据请求构建节点状态表（全部 `pending`），合并上游关系（`needs` ∪ edges）；如调用方未预存，先保存一次初始 payload。
2. 循环直到无 `pending`/`running`：
   - 计算 ready（所有上游 `completed`）；若存在 `failed` 且无 running → 停止；未开始节点标 `skipped` 并保存。
   - 将 ready 分为 `parallel`（`concurrency == ReadParallel && !force_serial && allowed_tools 全为只读`，只读名单取工具体系既有只读分类/`is_read_only_tool` 口径；无法判定则视为串行）与 `serial`。
   - `parallel` 非空：全部标 `running` 并保存一次 → `tokio::spawn` 每节点任务，`join_all` 等待；每个完成立即更新终态与结果（截断后）并保存；任一失败则其余已启动仍等待结束，之后不再调度新节点。
   - 否则取 `serial` 首个（按图节点顺序），标 `running` 保存 → 执行（`tokio::select!`/spawn 以便 Drop guard abort）→ 更新状态与结果保存。
3. **Drop 取消 guard**：调度函数持有 `AbortOnDrop { handles: Arc<Mutex<Vec<AbortHandle>>>, store, session_id, snapshot: Arc<Mutex<DagStateSnapshot>> }`；`Drop` 中 abort 全部 handles，并用 `tokio::spawn` 尽力把 `running/pending` 标 `skipped` 保存（不 await）。正常完成前 `defuse()` 清空 handles。
4. 成功返回摘要：第一行 `dag completed: X of Y steps`，后续每节点 `- <id> (<role>): <结果摘要>`（摘要先 `truncate_chars` 到固定上限，例如 200 字符/节点），总长再截断（例如 4000 字符）。失败返回 `Err`：含失败节点 id、错误摘要与 `skipped` 数量。
5. 工具集：`allowed_tools = intersect(role tools, context.tool_ceiling)`；角色声明为空数组时表示无额外工具（沿用 `effective_tools` 口径检查），`None` 表示不受角色层限制但受 ceiling 限制。只读判定基于最终工具集：所有工具均为只读工具（未知工具名不算只读）。
6. 日志仅在需要时 `log::info!`/`warn!`；不推任何流式事件。

**Step 4：验证**
- `cargo make rust-test-one dag_runner`；`cargo make rust-check`。

**Step 5：提交**
- `git add crates/api/src/dag_runner.rs crates/api/src/lib.rs && git commit -m "feat(api): rewrite dag scheduler on tool loop"`

---

## Task 6：api session 注入与 RPC 支持

**Files**
- Modify：`crates/api/src/session.rs`
- Tests：`crates/api/src/session.rs` 测试模块或 `crates/api/src/dag_runner.rs` 邻接测试

**Step 1：先写失败测试**
- `task_tool_entries_auto_injects_both_tools`：构造 `PreparedTurn`（复用现有测试辅助），断言 auto 返回条目含 `todo_write` 与 `plan_dag` 名称（可通过 `ToolEntry` 动态工具 `name()`/`definition().name` 断言）。
- `task_tool_entries_pinned_injects_single_tool`：`todo` 仅 `todo_write`；`dag` 仅 `plan_dag`。
- `task_tool_entries_disabled_for_subagent_or_tools_off`：子会话 / `tools_enabled=false` 返回 `None`。
- `update_session_task_mode_accepts_dag`：调用 RPC 风格的 `update_session_task_mode(state, id, "dag")` 后数据库会话 `task_mode == "dag"`；非法值仍报错。
- `dag_and_todo_share_turn_lock`：验证构造逻辑中同一个 `TaskTurn` 被传给两工具（通过先 `todo_write` 再 `plan_dag` 的集成测试，或把构造提取为可注入 runner 的辅助函数后直接断言）。

**Step 2：运行确认失败**
- `cargo make rust-test-one task_tool_entries`。

**Step 3：实现**
- 重构 `task_tool_entries`：
  - 保留「子会话 / `!tools_enabled` 返回 `None`」。
  - 建一个 `store = Arc::new(DbTaskStateStore::new(...))` 和一个 `turn_state = Arc<TaskTurn>`（`Auto => new`，其余 `pinned`）。
  - `TaskMode::Dag` 或 `Auto` 时构造 `Arc<HarnessDagRunner>`：快照 `RunContext`（model_id、workspace、tools_enabled、由 `session_enabled_tools` + `intent_router` 解析出的工具上限、由 `subagent_run_config` 得到的 `RunPolicy`、提示词目录、`state.agents`、providers、tools）并注入 `HarnessNodeExecutor`。
  - 按 `allowed_task_tools(mode)` 顺序 map：
    - `"todo_write"` → `TodoWrite::new(turn_state.clone())`
    - `"plan_dag"` → `PlanDag::new(turn_state.clone(), runner.clone())`
  - 返回非空 extras。
- 提示词注入点保持使用 `task_protocol_text(&prompt_catalog, task_mode)`（已有）。
- `update_session_task_mode` 已接受 `dag` 文案，确认无需改动或补测试。
- `lib.rs` 模块注册已含 `dag_runner`。

**Step 4：验证**
- `cargo make rust-test-one task_tool_entries`；`cargo make rust-test-one update_session_task_mode`。

**Step 5：提交**
- `git add crates/api/src/session.rs && git commit -m "feat(api): inject plan_dag tool with shared turn lock"`

---

## Task 7：前端类型与状态解析

**Files**
- Modify：`crates/desktop/frontend/src/types/index.ts`
- Modify：`crates/desktop/frontend/src/store/sessionSlice.ts`（状态解析与 `setTaskMode`）
- Test：`crates/desktop/frontend/src/store/__tests__/sessionSlice.test.ts`（或现有 store 测试文件）

**Step 1：失败测试**
- store/解析层：`parseTaskState`（若需新导出）或加载会话任务状态时：
  - `kind:'todo'` 正常解析 `todos`；
  - `kind:'dag'` 解析 `rationale/nodes/edges`，节点含 `id/role/instruction/needs/status/result?/error?`；
  - 非法 JSON / 未知 kind 返回 `null` 不抛错；
  - 兼容旧文本 payload（解析失败时按现有兜底，不崩溃）。
- `setTaskMode`：mock `updateSessionTaskMode`，调用 `setTaskMode(id, 'dag')` 传 `'dag'` 并刷新或清空 `taskState`（按现有 todo 行为一致）。

**Step 2：运行确认失败**
- `cargo make ui-test-one <测试文件相对路径>`。

**Step 3：实现**
- `TaskMode = 'auto' | 'todo' | 'dag'`。
- 新增：
  ```ts
  export type DagNodeStatus = 'pending' | 'running' | 'completed' | 'failed' | 'skipped';
  export interface DagNode { id: string; role: string; instruction: string; needs?: string[]; status?: DagNodeStatus; result?: string; error?: string; }
  export interface DagEdge { from: string; to: string; }
  export type TaskState =
    | { kind: 'todo'; todos?: TodoItem[] }
    | { kind: 'dag'; rationale?: string; nodes?: DagNode[]; edges?: DagEdge[] };
  ```
- `sessionSlice.ts`：读取 `getSessionTaskState` 的 payload 时用类型安全解析（可提取 `parseTaskState(payload: string): TaskState | null` 到 `types` 或 `utils`）；`setTaskMode` 支持返回的 `mode` 字符串并更新 session；切换后按现有逻辑刷新 `getSessionTaskState`（若最近会话）或清空 `taskState`。
- 检查 `session.task_mode` 为字符串/`TaskMode` 的赋值处类型兼容。

**Step 4：验证**
- `cargo make ui-test-one <测试文件相对路径>`；`cargo make ui-typecheck`。

**Step 5：提交**
- `git add crates/desktop/frontend/src/types/index.ts crates/desktop/frontend/src/store/sessionSlice.ts <测试> && git commit -m "feat(ui): add dag task mode and task state types"`

---

## Task 8：前端三档切换与 DAG 面板

**Files**
- Modify：`crates/desktop/frontend/src/components/session/TaskModeSwitch.tsx`
- Modify：`crates/desktop/frontend/src/components/session/TaskPanel.tsx`
- Test：`crates/desktop/frontend/src/components/session/__tests__/TaskPanel.test.tsx`（含 `TaskModeSwitch` 测试）

**Step 1：改/加失败测试**
- `TaskModeSwitch`：渲染三个按钮「自动 / 清单 / DAG」；点击 DAG 调用 `setPendingTaskMode('dag')`；无会话时 active 为 pending；有会话时调用 `setTaskMode(session.id, 'dag')`。
- `TaskPanel`：
  - `kind:'dag'` 显示标题「任务图」、节点数、`rationale`；两个节点各显示 `id`、role 徽标、`instruction`、依赖（同一依赖同时出现在 `needs` 与 `edges` 去重显示一次）与状态标记（pending/running/completed/failed/skipped）；完成节点显示结果摘要、失败节点显示错误摘要；
  - `kind:'todo'` 现有渲染不变；
  - 无 `taskState` 返回 null 不变。

**Step 2：运行确认失败**
- `cargo make ui-test-one crates/desktop/frontend/src/components/session/__tests__/TaskPanel.test.tsx`（或对应相对路径）。

**Step 3：实现**
- `TaskModeSwitch.tsx`：`MODES` 增加 `{ value: 'dag', label: 'DAG', hint: '按依赖图调度' }`；更新注释「三档任务模式」。
- `TaskPanel.tsx`：
  - 按 `task.kind` 分支；提取 `DagView` 组件。
  - 依赖合并：对每个节点 `new Set([...(node.needs ?? []), ...edges.filter(e => e.to === node.id).map(e => e.from)])`，保持插入顺序去重；无依赖显示「无」或不显示依赖段。
  - 状态样式映射：`pending [ ]`、`running [>]`、`completed [x]`、`failed [!]`、`skipped [-]`，颜色沿用现有 tailwind 风格。
  - 结果/错误文本使用现有单行截断样式（CSS line-clamp/break-words，不按字节截断）。
- 确认 `App.tsx` / 事件 `task_state_updated` 已通用更新 `taskState`，无需改名。

**Step 4：验证**
- `cargo make ui-test`（或单文件）；`cargo make ui-typecheck`。

**Step 5：提交**
- `git add crates/desktop/frontend/src/components/session/TaskModeSwitch.tsx crates/desktop/frontend/src/components/session/TaskPanel.tsx <测试> && git commit -m "feat(ui): restore dag mode switch and dag task panel"`

---

## Task 9：全量验证与看板收尾

**Step 1：文档与注释门**
- `cargo make docs-check`
- 修复缺中文注释/`///` 的命令文档；确认新增注释均为简体中文。

**Step 2：全量测试与类型检查**
- `cargo make rust-test`
- `cargo make ui-test`
- `cargo make ui-typecheck`
- 如 clippy 可用：`cargo make rust-clippy`

**Step 3：流程门**
- 勾选 `openspec/changes/dag-task-mode-rewrite/tasks.md` 所有项。
- 更新 `docs/tasks/items/dag-task-mode-rewrite.md`：`status: 待验收`，填 `verified: <实现提交 sha>`（7–40 位可达 sha）。
- `cargo make board-check`、`cargo make flow-check`。

**Step 4：归档**
- `cargo make change-archive dag-task-mode-rewrite`
- 任务卡 `status: 已完成`、`completed: 2026-12-16`、如需 `cargo make board-archive`。
- `cargo make board-check` 最终确认。
- **不执行 `git push`**；向用户报告当前分支、本地提交数及待推送状态。

---

## 参考要点

- 旧契约只作为行为参考：`git show 6c0d0f6^:crates/agent/src/tools/plan_dag.rs`；**不要复制旧 `task_runtime.rs` / `orchestrator` 代码**。
- 现有接入点（当前文件行号会随改动漂移，以符号搜索为准）：`crates/api/src/session.rs` 的 `task_tool_entries`、`build_tool_loop`、`prepare_turn_with_inputs` 提示词注入；`crates/agent/src/fast_loop.rs::ToolLoop::{new,with_*,run}`；`crates/api/src/task_runtime.rs::DbTaskStateStore`；`crates/agent/src/agents_catalog/profile.rs::{AgentProfile,ConcurrencyClass,effective_tools_for_role}`；`crates/agent/src/agents_catalog/agent_def.rs::{AgentCatalog,AgentMode}`。
- 截断用 `agent_core::util::truncate_chars`。
