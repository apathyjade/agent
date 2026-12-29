---
type: task
status: 已归档
req: "[[prd/architecture-optimization]]"
change: residual-drift-cleanup-round2
verified: 9c47b76
completed: 2026-12-29
---
# 清理二次排查残留与文档配置漂移

收口二次排查确认的低风险残留与文档/配置漂移：CI pnpm 版本、根 gen/schemas、死文件 scopeLabels、脚本说明、默认目录一致性守卫与现状文档校正。

## 验收标准

- 删除跟踪的根 `gen/schemas` 并忽略 `/gen/`，删除 `scopeLabels.ts` 与空目录 `api/__tests__`。
- 守卫测试覆盖 CSP 精确指令、manifest 依赖写法、已删文件、配置漂移与默认目录一致性。
- `AGENTS.md`、`README.md`、`docs/agents/*`、`docs/code-notes/*` 与当前实现一致。
- `cargo make ci`、`docs-check`、`board-check`、`flow-check` 全部通过。
