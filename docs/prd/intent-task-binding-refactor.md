---
status: approved
date: 2026-12-16
---
# 意图任务绑定重构 — PRD

## 1. 概述

会话只绑定意图**领域**（发出首条消息后锁定）；每轮由模型**单段产出**有序任务清单，每个任务 1:1 绑定领域内的一个意图；执行任务时按该意图从 `resource_scopes` 解析并下发 skills / MCP 服务器 / 工具白名单 / 模型 / 提示 / 预算。skills 收窄轴从占位落地为可用。

## 2. 背景与问题

- 现状是「拆解意图 → assemble 装配」两段，其中 deep 意图还会二次调 LLM 展开（`crates/llm/src/intent/classifier.rs`、`crates/api/src/intent_plan.rs`）。
- `IntentScopeV1.skills` 是占位 `Value`，skills 收窄「尚未实现」（`crates/llm/src/intent/scope.rs`）；意图能力此前只有 `allowed_tools` 与 `role_config`，没有 skill / MCP 绑定。
- 目标形态与取舍详见设计：`docs/design/2026-12-16-intent-task-binding-refactor-design.md`。

## 3. 范围

### 做
- 会话仅持 `intent_domain_id` / `intent_domain_mode`（现状即如此，加断言固化）。
- 单段产出：一次 LLM 产出有序任务清单，每任务恰一个意图；移除 deep 二次 LLM 展开，`assemble` 退化为确定性物化。
- `IntentScopeV1.skills` 类型化为 `SkillScope`；执行期按任务意图下发 skills / MCP / 工具 / 模型。
- 意图编辑器可配置 skills / MCP / 工具绑定，持久化到 `resource_scopes(owner=intent)`。
- 旧 `intent_json`、旧 `skills=null`、评测夹具适配任务清单。

### 不做
- 多意图合并（一任务多标签 + 归并规则）。
- 跨领域意图。
- skill 自动推断/匹配（仅手动绑定）。

## 4. 验收

1. 会话仅存领域字段，无会话级意图字段。
2. 一轮只调一次规划 LLM，直接得到有序任务清单；默认路径无 deep 二次 LLM。
3. 每任务恰一个 `intent_id`（1:1），服务端校验 ∈ 会话领域候选；零任务走普通聊天兜底。
4. 物化后 `step.scope` 含 tools/mcp/skills；执行时工具白名单、MCP、skills 注入、模型均来自该意图绑定（trace 可断言）。
5. scope 只收窄不放宽；安全策略最后执行、不可绕过。
6. skills 只绑已安装项；卸载后执行跳过告警、不阻断。
7. `intent_decomposition_eval` 适配后 set/ordered 指标不回归。

## 5. 参考

- 设计：`docs/design/2026-12-16-intent-task-binding-refactor-design.md`
- 计划：`docs/plans/2026-12-16-intent-task-binding-refactor.md`
