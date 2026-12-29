---
type: task
status: 已归档
req: "[[prd/architecture-optimization]]"
change: dependency-residual-cleanup
verified: 0988990
completed: 2026-12-29
---
# 清理全项目依赖与残留问题

对照全项目依赖排查清单，移除已删除能力留下的依赖、测试、提示词、CSP、前端包、脚本与文档漂移，收口桌面端为纯 daemon 客户端。

## 结论

桌面端已收窄为纯 daemon 客户端：删除 `agent toolchain` CLI 子命令与直连业务 crate，仅依赖 `agent-client`、`agent-protocol` 与 Tauri 外壳；错位的集成测试迁回各能力 crate，未使用依赖、提示词、脚本、夹具、日志与文档漂移一并清理。

## 验证

- `cargo make ci` exit 0（no-comments、fmt、clippy、typecheck、eslint、vitest、workspace rust test、ui build）。
- `cargo make docs-check`、`board-check`、`flow-check` 均 exit 0。
