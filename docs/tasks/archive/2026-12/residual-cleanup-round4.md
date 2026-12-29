---
type: task
status: 已归档
req: "[[prd/architecture-optimization]]"
change: residual-cleanup-round4
verified: c6e6a2a
completed: 2026-12-29
---
# 清理第四轮复查确认的无用保留项

复查前几轮明确保留的项后，清理已无工具链依据的 `.playwright-cli/` 忽略与守卫跳过配置，并同步说明文档。

## 验收标准

- `.gitignore` 不再忽略 `.playwright-cli/`，`scripts/check-no-comments.mjs` 不再跳过该目录。
- 守卫测试断言上述配置不存在，并保留 `docs/code-notes` 说明文档。
- `docs/code-notes/config.md` 与 `docs/code-notes/scripts.md` 不再记录 `.playwright-cli`。
- `cargo make ci`、`docs-check`、`board-check`、`flow-check` 全部通过。
