---
status: approved
date: 2026-12-17
---
# 项目概况（Project Overview）— PRD

## 1. 概述

为 Agent 提供内置工具 `project_overview`：由**实时 L1 事实层**（代码索引 + 目录树 + 关键文档清单）与 **AI 生成的 L2 语义层**（overview / structure / entrypoints / conventions / docs）组成，用 sha256 指纹判脏并在下次使用时懒刷新，生成物只存应用数据、不写用户仓库。

设计见 `docs/design/2026-12-17-project-overview-design.md`，实施计划见 `docs/plans/2026-12-17-project-overview.md`。

## 2. 需求摘要

- 工具参数 `section?`、`refresh?: bool`；返回 `stale`、L1 事实与 L2 内容；无 workspace 绑定时返回明确错误。
- 指纹覆盖递归 paths、递归 manifests、递归 docs 内容哈希；整份 profile 一组指纹；`section` 只过滤返回。
- 首次同步生成 L2；指纹变化时 L1 立即返回、L2 标 `stale: true` 并后台懒刷新（按 workspace root 单飞、用默认模型、独立于触发会话）；`refresh: true` 同步强制刷新；失败按 `last_failed_fingerprint` + 冷却期退避。
- 每次 L2 生成 / 刷新走审批确认；拒绝或未确认只返回 L1 + `stale: true` + 提示。
- 快照按 `(workspace root, 分支)` 存应用数据；合并事件 `branch_merged` 让基线快照 stale 或按指纹提升会话快照。
- 分层：工具在 `crates/agent`，trait 注入，纯逻辑在 `crates/features`，服务实现在 `crates/api`。
