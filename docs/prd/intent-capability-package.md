---
status: approved
date: 2026-12-19
---
# 意图能力包整理 — PRD

## 1. 概述

把意图模型收敛为「稳定标签 + 可解析能力包」：标签负责被选中，能力包描述命中后的执行约束（工具三态权限、MCP、绑定 Skill、提示词附录、默认执行子 agent、模型覆盖、轮数上限）。任何携带 `intent_id` 的落点经统一 resolver 解析为同一份配置，用于收窄本次执行的可选项。

## 2. 范围

### 做
- 能力包字段与存储：`tool_permissions` 三态（允许 / 需确认 / 拒绝，未配置跟随系统默认）、`default_subagent`（单选）、skills/MCP 绑定、提示词附录、模型覆盖、轮数上限。
- 统一 resolver，DAG / todo / 子代理共用；解析快照写入任务状态与 `turn_logs.intent_json`。
- 修复识别面提示词：examples 进入候选清单；附录只在命中后注入；绑定 Skill 收窄并注入。
- 编辑器拆「识别」「能力包」两区；任务面板显示意图名称。
- 清理遗留字段（path、confidence_threshold、fallback_intent、auto_escalate、workflow、default_agent、scope）与旧 `llm/intent` 路由栈、无调用方的配置开关。
- 修复导入导出漏绑定、删除意图/领域不清理 `resource_scopes`。

### 不做
- 意图绑定工作流 / agent 配工作流（待定）。
- 工作流引擎替换或框架选型。

## 3. 验收

见 `docs/design/2026-12-19-intent-capability-package-design.md` §10 与 `docs/plans/2026-12-19-intent-management-optimization.md` Review Focus。

## 4. 任务拆分

| id | 任务 | 预估 | 依赖 |
|---|---|---|---|
| intent-capability-package#1 | 能力包存储模型与迁移 | S | — |
| intent-capability-package#2 | 意图 API DTO、CRUD、导入导出与级联清理 | M | #1 |
| intent-capability-package#3 | 统一 resolver 与工具权限叠加 | M | #1 |
| intent-capability-package#4 | 接入 DAG / todo / 子代理执行链 | L | #2, #3 |
| intent-capability-package#5 | 识别面提示词与 Skill 收窄 | M | #3 |
| intent-capability-package#6 | 前端意图编辑器、列表与任务面板 | M | #2 |
| intent-capability-package#7 | 遗留字段、路由栈与种子清理 | M | #2 |
| intent-capability-package#8 | 全量验证 | S | #4, #5, #6, #7 |

## 5. 参考

- 设计：`docs/design/2026-12-19-intent-capability-package-design.md`
- 计划：`docs/plans/2026-12-19-intent-management-optimization.md`
