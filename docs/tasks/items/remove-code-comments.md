---
type: task
status: 进行中
req: "[[prd/remove-code-comments]]"
id: remove-code-comments#1
change: remove-code-comments
---
# 移除全项目代码注释并禁止新增注释

关联 PRD：[[prd/remove-code-comments]]；change：`openspec/changes/remove-code-comments/`。

## 范围

- 迁移说明到 `docs/code-notes/`，移除所有项目源码与配置注释。
- 新增 `scripts/check-no-comments.mjs` 与测试，替换旧的注释语言 / IPC 文档检查。
- 更新 `AGENTS.md`、`docs/agents/code-style.md` 与 `Makefile.toml`。

## 验证

- `cargo make docs-check`、`cargo make ci` 通过。
- 无注释守卫覆盖源码与配置，且正反例测试通过。
