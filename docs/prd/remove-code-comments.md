---
status: approved
date: 2026-12-29
---
# 移除全项目代码注释并禁止新增注释

## 问题

仓库源码与配置中存在大量行注释、块注释、文档注释与 JSX 注释。注释与实现分离维护后容易失真，且现有 `docs-check` 仍要求中文注释与 `#[tauri::command]` 的 `///` 文档，与新研发约束冲突。

## 期望

- 清除仓库内所有项目代码与配置中的注释，包括 Rust 的 `//`、`///`、`//!`、`/* */`，前端的 `//`、`/* */`、JSDoc、JSX 注释，以及脚本、CSS、TOML、YAML、JSONC 和 `.gitignore` 注释。
- 保留 shebang、代码中的字符串字面量、原始字符串与提示词正文；不修改第三方依赖、构建产物与 `gen/` 生成物。
- 原有注释中需要保留的说明迁移到 `docs/code-notes/`，按模块归档，并在 `docs/code-notes/README.md` 写明维护约定。
- 新增研发约束：禁止在任何代码中添加注释，需要说明的内容写到说明文档；新增 `scripts/check-no-comments.mjs` 守卫，接入 `cargo make docs-check` 与 `cargo make ci`。
- 更新 `AGENTS.md` 与 `docs/agents/code-style.md`，移除旧的注释语言与 IPC 文档要求，删除已失效的 `check-comment-language.mjs`、`check-ipc-docs.mjs`。

## 非目标

- 不改业务行为、IPC 协议、数据库结构与依赖。
- 不改写历史 PRD / 计划 / 设计文档中的历史记录。
- 不处理 `node_modules`、`target`、`dist`、`gen/`、`.obsidian/` 等第三方或生成内容。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| remove-code-comments#1 | 迁移说明文档、移除全部注释、新增无注释约束与守卫脚本 | 1d | 无 |
