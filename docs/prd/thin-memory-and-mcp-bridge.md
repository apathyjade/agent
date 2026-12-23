---
status: approved
date: 2026-12-24
---
# 薄文件记忆与可插拔外部记忆（MCP 桥）PRD

## 1. 概述

把内置记忆从「SQLite + FTS5 + embedding 向量检索 + 种子 + 650 行管理页」改为**薄文件记忆**
（工作区 Markdown，每轮整篇注入，`remember` 工具追加），并新增**通用 MCP 桥 provider**：
配置已连接的 MCP 记忆服务器及召回/写入工具与参数映射，自动召回注入与 `remember` 都经桥转发。
设计见 `docs/design/2026-12-24-thin-memory-and-mcp-bridge-design.md`，实现计划见
`docs/plans/2026-12-24-thin-memory-and-mcp-bridge.md`。

## 2. 目标

- 内置 `file` provider：`<workspace>/memory/MEMORY.md` + 全局 `<config_dir>/memory/MEMORY.md`，
  无数据库、无 embedding、无向量索引；召回保留最新 4000 字符；`remember` 追加列表项。
- 通用 `mcp` provider：按 `MemoryConfig.mcp`（server、工具名、query/content 参数名、
  `content_shape` text/messages、`extra_args`）调用已注册 MCP 工具，响应文本透传。
- 注入：`load_memory_prompt` 每轮调用一次，10s 超时，失败/超时降级无记忆。
- 配置与文件 RPC：`memory.get_memory_config`、`memory.update_memory_config`、
  `memory.read_memory_file`、`memory.write_memory_file`。
- 删除旧 SQLite 记忆读写、FTS5、`InMemoryVectorIndex`、`EmbeddingService`、17 条种子、
  persona↔memory 关联、旧 6 个 `memory.*` RPC；旧库 `memories` 表数据首次启动导出到全局
  `MEMORY.md`（幂等）。
- 前端记忆管理页重写为「provider 配置 + 记忆文件编辑」。

## 3. 非目标

- 不实现外部记忆服务器，不做内置 embedding / 向量库 / 关键词检索 / 自动抽取 / 图谱。
- 不写任何厂商原生适配器；不改造 `features/mcp` 客户端。
- 不删除旧库中的 `memories` 表（仅停止读写）。
- 不做按项目多文件、标签、分页、搜索 UI。

## 4. 验收

- `cargo make ui-test`、`cargo make rust-test`、`cargo make rust-clippy`、`cargo make ci`、
  `cargo make docs-check`、`cargo make flow-check`、`cargo make board-check` 通过。
- 旧记忆符号无残留（见计划 Task 8 残留检查命令）。
