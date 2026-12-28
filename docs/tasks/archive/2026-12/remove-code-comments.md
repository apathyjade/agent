---
type: task
status: 已归档
req: "[[prd/remove-code-comments]]"
id: remove-code-comments#1
change: remove-code-comments
verified: d336780
progress: 1/1
completed: 2026-12-29
---
# 移除全项目代码注释并禁止新增注释

关联 PRD：[[prd/remove-code-comments]]；change：`openspec/changes/remove-code-comments/`。

## 范围

- 迁移说明到 `docs/code-notes/`，移除所有项目源码与配置注释。
- 新增 `scripts/check-no-comments.mjs` 与测试，替换旧的注释语言 / IPC 文档检查。
- 更新 `AGENTS.md`、`docs/agents/code-style.md` 与 `Makefile.toml`。

## 验证

- `cargo make docs-check` 通过：478 个文件无代码注释、提示词检查通过、看板与 change 阶段门 0 错误。
- `cargo make ci` exit 0：无代码注释 + fmt + clippy `-D warnings` + tsc + eslint + vitest 204 项 + workspace Rust 测试 + ui build。
- `cargo make no-comments-test` 10 项通过；`cargo make board-test` 49 项通过。
