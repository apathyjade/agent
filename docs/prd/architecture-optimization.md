---
status: approved
date: 2026-12-19
---
# 架构审查与整体优化 PRD

## 1. 概述

基于 2026-12-19 全局架构审查（见 `docs/plans/2026-12-19-architecture-review-optimization-plan.md`），按优先级修复并发/生命周期缺陷、收口架构边界、拆分上帝模块、治理前端 store 与设置页、修复流程与文档漂移。全部工作按计划一次性推进，每个工作包独立建 change、先测后改、逐包验收。

## 2. 目标

- 消除高风险的锁跨 await、取消失效、会话状态竞态、DB/Git 阻塞 async、事件订阅缺口。
- 修复前端流式串会话、selectSession 竞态、审批/澄清监听丢失。
- 收口工作流/工具策略边界，拆分 session.rs、ToolRegistry、skills、git、watcher 等大模块。
- 修复 CI 触发分支与质量门，最终同步 README 与看板积压。

## 3. 非目标

- 不改动产品对外 RPC 名称与事件语义（除补齐已声明的 `session.cancel`）。
- 不做顺手的样式/文案重构；结构性拆分不夹带行为变更。
- 不新增运行时依赖；不执行 `git push`。

## 4. 验收标准

1. 计划中 WP-00 ~ WP-13 各自有任务卡与 change，改动带定向测试，验收提交可达。
2. 每批结束后 `cargo make ci` 通过，server 集成测试通过。
3. 并发、取消、流式路由、连接可靠性等高风险项有可复现的测试证明。

## 5. 任务拆分

| id | 任务 | 优先级 | 依赖 |
|----|------|--------|------|
| architecture-optimization#0 | 质量闸门修复（ci-quality-gate） | P0 | — |
| architecture-optimization#1 | 工作流引擎锁与阻塞治理（workflow-lock-scope） | P0 | — |
| architecture-optimization#2 | 回合取消与会话生命周期状态机（turn-cancel-lifecycle） | P0 | #0 |
| architecture-optimization#3 | DB 与阻塞 IO 治理（db-git-blocking-io） | P0 | #0 |
| architecture-optimization#4 | 连接层可靠性（daemon-connection-reliability） | P0 | #0 |
| architecture-optimization#5 | 前端流式路由与会话切换竞态（frontend-stream-session-routing） | P0 | #0 |
| architecture-optimization#6 | 审批/澄清监听全局化（global-approval-listeners） | P1 | #5 |
| architecture-optimization#7 | store 类型/订阅/事件总线治理（store-type-subscriptions） | P1 | #5 |
| architecture-optimization#8 | 工作流与工具策略分层收口（workflow-tool-policy-layering） | P1 | #2 |
| architecture-optimization#9 | api/session 拆分与 server 业务回流（session-service-decomposition） | P1 | #2,#3 |
| architecture-optimization#10 | 后端上帝模块拆分（backend-module-decomposition） | P2 | #8 |
| architecture-optimization#11 | 设置/管理页面收敛与类型单一源（settings-pages-consolidation） | P2 | #7 |
| architecture-optimization#12 | 前端渲染性能（frontend-render-perf） | P2 | #7 |
| architecture-optimization#13 | 文档与积压清理（docs-backlog-cleanup） | P3 | — |
