---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: plan-compiler-and-worker-kernel
verified: 2f9a532
completed: 2026-12-07
---
# 统一 worker 工具内核与最小 PlanCompiler

需求见 PRD 的 FR-1、FR-3.1-3.3、FR-4.2 与 AC-1；change 见 `openspec/changes/plan-compiler-and-worker-kernel/`。

## 完成内容

- `WorkerKernel`：`WorkerKind → AgentProfile`，工具交集（空交集 warn + 无工具），副作用经审批。
- editor/explorer/shell 三个 worker 迁移到内核，`@@command` 预执行路径删除。
- `ExecStep::AgentTask.role`：角色提示、`min(max_rounds, step 上限)`、工具交集、未知角色降级 warn。
- `LlmPlanner` 规划提示携带六角色目录并解析 `params.role`；意图步骤默认取 `preferred_roles` 首选。
- `process_goal` 改为 LlmPlanner + ExecutionRuntime，单 Thinker 路径删除。
- 顺序执行注入 `[Upstream results]` 摘要。

## 验证

- `cargo make ci` exit 0（含 rust tests 140 passed、tsc、ui build）。
- `cargo test -p agent-engine`：140 passed, 0 failed。
- `cargo make docs-check` exit 0。
