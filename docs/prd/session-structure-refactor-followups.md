---
status: approved
date: 2026-12-31
---
# 会话结构重构后续修复与优化 PRD

## 背景

`docs/prd/session-structure-refactor.md` 已交付并归档，独立代码审查发现：会话生命周期按“有效绑定”读取 Git 绑定，导致子会话归档/删除/风险检查误操作父会话的 worktree 与分支；旧库迁移按 `kind` 优先归类，导致带父会话的旧记录未被归一化为子会话。其余优化项不阻塞合并，登记为后续任务。

## 目标

- 修复生命周期 Git 写路径与风险检查：只使用会话自有 Git 绑定，子会话不合并、不删除父会话 worktree/分支。
- 修复旧库迁移归类：存在有效父会话的记录一律归一化为 `subagent`，Git/MCP 绑定迁移复用同一归类结果。
- 将列表 N+1、迁移事务与外键恢复、重复索引、运行中后台任务检查登记为后续可执行任务，不在本轮实现。

## 非目标

- 不改任务执行、prompt 组装、MCP 审计与配置存储、分支命名与绑定可视化 UI。
- 不在本轮实现四个 Minor 优化项。
- 不新增会话级能力或修改前端接口契约。

## 验收标准

1. 主会话持有真实 Git 绑定与 worktree/分支时，对子会话执行归档、删除、删除风险检查均不修改父会话 worktree、分支与绑定记录；子会话删除风险为空且无 worktree。
2. 子会话归档只更新归档状态，不执行 Git 合并、worktree 移除或分支删除；子会话删除不执行 worktree 移除或分支删除。
3. 旧库中带有效 `parent_session_id` 且 `kind='primary'` 的记录迁移后 `kind='subagent'`；旧表缺少 `kind` 列时同样按父会话归类为子会话。
4. 迁移归类与 Git/MCP 绑定迁移使用同一规则：归一化后的子会话不生成自有 Git/MCP 绑定，读取时继承父会话有效绑定。
5. 补充 core/api 回归测试；`cargo make ci`、`cargo make docs-check`、`cargo make flow-check`、`cargo make board-check` 通过。
6. 四个 Minor 优化项有独立后续卡描述范围与验收标准，状态保持 `待办`，本轮不实现。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| session-structure-refactor-followups#1 | 修复会话生命周期 Git 所有权与旧库迁移归类缺陷 | 0.5d | 无 |
| session-structure-refactor-followups#2 | 优化会话列表查询、迁移事务健壮性与后台任务检查 | 0.5d | 无 |
