---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: dag-concurrency-scheduling
verified: c19c0e4
completed: 2026-12-07
---
# 依赖感知调度：读角色并行、写角色串行

需求见 PRD 的 FR-4.1、FR-4.5；change 见 `openspec/changes/dag-concurrency-scheduling/`。

## 完成内容

- `ExecutionPlan` 新增 `edges: Vec<PlanEdge>`（`serde(default)`）；空边表示顺序执行，旧计划/旧 `plan_json` 行为不变。
- 规划提示要求为真实依赖给 `edges`；解析丢弃残缺、自环与未知步骤的边。
- `ExecutionRuntime::run`：`edges` 非空时按 ready 集合调度——`ReadParallel` 角色（explorer/reviewer/researcher）并发，editor/runner/无角色/非 agent 步骤串行。
- 依赖成环返回 `dependency cycle` 失败，不会死循环。
- 每个步骤的进度事件、`execution_plan_steps` 持久化、失败短路与顺序路径一致。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 165 passed / 0 failed。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
