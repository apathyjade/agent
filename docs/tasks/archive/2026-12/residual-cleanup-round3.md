---
type: task
status: 已归档
req: "[[prd/architecture-optimization]]"
change: residual-cleanup-round3
verified: 6d7bce3
completed: 2026-12-29
---
# 清理第三轮确认的无用前端组件、脚本与依赖卫生

收口深度复查确认的无引用前端组件、仅测试引用组件、失效测试辅助脚本、前端依赖归类错误与 Cargo 依赖/feature 冗余。

## 验收标准

- 删除无引用前端组件与仅被自身测试引用的组件及测试，并移除 `scripts/test-lib.mjs` 与 `crates/desktop/tests.manifest`。
- `@tauri-apps/api` 归入前端 `dependencies` 并同步 `pnpm-lock.yaml`。
- 移除 `agent-core` 未使用的 `config` 依赖与 `AppError::Config`，收敛 `reqwest` 未使用 feature，移除 `agent-llm` 运行时 `uuid` 依赖并将 `agent-engine` 的 `agent-core` dev 重复声明删除，统一 `thiserror` 到 v2，清理 `uuid` 未使用 `serde` feature。
- 守卫测试覆盖新增已删文件与前端依赖归类；`docs/architecture.md`、`docs/code-notes` 同步。
- `cargo make ci`、`docs-check`、`board-check`、`flow-check` 全部通过。
