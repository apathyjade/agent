---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: plan-template-and-rationale
verified: 45e098d
completed: 2026-12-07
---
# 计划模板优先消费与 rationale 留痕

需求见 PRD 的 FR-3.4、FR-3.5；change 见 `openspec/changes/plan-template-and-rationale/`。

## 完成内容

- `ExecutionPlan` 新增 `rationale: Option<String>`（`serde(default)`），旧 `plan_json` 反序列化为 `None`。
- 规划提示要求顶层 `rationale`；`parse_rationale` 解析后写入计划，并在带 trace 时记一条 `stage=plan` 留痕。
- `LlmPlanner::plan_from_template`：按名用 `PipelineAdapter` 把工作流 YAML 转为 `ExecutionPlan`（`source = Static`，rationale 注明模板名）；模板不存在返回 `PlanNotFound`。
- `plan_deep_turn`：本轮意图的非空 `workflow` 全部一致时优先用模板，否则/模板不可用时 warn 回落 LLM。
- 意图分解装配的计划补 rationale 摘要（意图数与名称）。

## 验证

- `cargo make ci` exit 0；`cargo test -p agent-engine` 157 passed / 0 failed。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。
