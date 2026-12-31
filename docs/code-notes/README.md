# 代码说明文档

> 本仓库禁止在代码中添加任何注释。需要说明的内容统一写到本文档目录，按模块归档。
>
> 本文档目录由 2026-12-29 移除代码注释时的说明迁移生成；行号为迁移前的大致位置，后续维护请直接更新对应说明。

## 文档索引

| 说明文档 | 文件 |
|---|---|
| [配置与工作流](config.md) | `config.md` |
| [agent](crates/agent.md) | `crates/agent.md` |
| [api](crates/api.md) | `crates/api.md` |
| [client](crates/client.md) | `crates/client.md` |
| [core](crates/core.md) | `crates/core.md` |
| [桌面壳（crates/desktop）](crates/desktop.md) | `crates/desktop.md` |
| [features](crates/features.md) | `crates/features.md` |
| [llm](crates/llm.md) | `crates/llm.md` |
| [protocol](crates/protocol.md) | `crates/protocol.md` |
| [runtime](crates/runtime.md) | `crates/runtime.md` |
| [sdk](crates/sdk.md) | `crates/sdk.md` |
| [server](crates/server.md) | `crates/server.md` |
| [前端（crates/desktop/frontend）](frontend.md) | `frontend.md` |
| [脚本（scripts）](scripts.md) | `scripts.md` |
| [会话锚点分支与远程同步](session-anchor-branch.md) | `session-anchor-branch.md` |

## 维护约定

- 新增业务规则、边界条件、设计取舍或示例说明时，写入对应的说明文档，不要写进代码注释。
- `cargo make docs-check` 与 `cargo make ci` 会运行 `scripts/check-no-comments.mjs`，发现任意代码注释即失败。
- 守卫覆盖 `crates/**`、`scripts/**`、根与 crate 配置、`.github/**`、`.vscode/*.json` 与 `.gitignore`。
