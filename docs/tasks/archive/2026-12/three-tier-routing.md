---
type: task
status: 已归档
req: "[[prd/thinking-chain-and-multi-agent]]"
change: three-tier-routing
verified: 5f5e313
completed: 2026-12-08
---
# 三级路由：fast / deep-single / orchestrate

需求见 PRD 的 FR-6.1–FR-6.5；change 见 `openspec/changes/three-tier-routing/`。

## 完成内容

- `PathSelection` 增加 `Orchestrate`（`fast` / `deep` / `orchestrate` 三级）。
- `TaskShape { subgoals, files, roles }` + `needs_orchestration()`：子目标 ≥2、或文件 ≥3、或角色 ≥2 时进入编排（AC-4 机械判据）。
- `count_file_like_tokens`：按路径分隔符 / 代码扩展名识别用户文本里的文件引用。
- `select_path`：`has_plan → Fast`；`orchestrate` 关闭时回落 `policy.path`（行为不变）；开启且形状达标 → `Orchestrate`。
- `IntentAppConfig.orchestrate` 开关（默认 false），经 `RoutingConfigInfo` / `set_routing_config` 暴露，server 解析该参数。
- `turn_path` 接入形状与开关；`run_turn` / `run_turn_streaming` / `path_label` / `intent_plan` 补齐 `Orchestrate` 分支——执行复用 `execute_deep_*`，即 `plan_deep_turn` 按回合生成单张 DAG（FR-6.3）。
- 前端：`RoutingConfig` 加 `orchestrate`，「路由模式」卡片新增「编排模式」勾选；测试 mock 同步。

## 验证

- `cargo make ci` exit 0。
- `cargo test -p agent-llm -p agent-api`：llm 165 passed；api 142 + session_send 6 + turn_intent_flow 8 passed，0 failed。
- `cargo make ui-typecheck` exit 0；`cargo make ui-test` 26 files passed。
- `cargo make docs-check`、`flow-check`、`board-check` 均 exit 0。

## 兼容

`orchestrate` 默认 false，关闭时 `select_path` 严格等于旧 `turn_path`，前端徽标与路由行为不变。
