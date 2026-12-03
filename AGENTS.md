# AGENTS.md — Agent（Tauri AI 客户端）

> 深入文档：`docs/agents/`（[overview](docs/agents/overview.md) 技术栈与 Rig 框架 · [workflow](docs/agents/workflow.md) · [openspec-workflow](docs/agents/openspec-workflow.md) · [traps](docs/agents/traps.md) · [safety](docs/agents/safety.md)）

## 仓库形态

- Cargo workspace 根在仓库根，但**根目录没有包**：`Cargo.toml` 只有 `members = ["crates/*"]` 和 `[profile.dev.package."*"]` / `[profile.test.package."*"]` 的 `debug = false`（规避本机 MSVC 14.44 的 D8050 C 依赖编译失败，**勿删**）。
- 桌面应用是 `crates/desktop/`：包名 `agent`，lib 名 `agent_lib`。**Rust 命令在 `crates/desktop` 下执行**，与 CI 一致。
- 目录名 ≠ 包名：`crates/agent` = `agent-engine`，`crates/desktop` = `agent`，`crates/server` = `agent-server`。`cargo -p` 用包名，`cargo test --test` 用文件名。
- 只有根目录一个 `Cargo.lock`；在子目录跑 cargo 不要让它另生成锁文件。

## crate 分层（只允许上层依赖下层）

```
core、protocol            叶层，无内部依赖
llm、runtime              → core（两者并列，互不依赖）
agent (agent-engine)      → core, llm, runtime, protocol
features                  → core, llm, runtime, agent-engine
api                       → protocol, core, llm, runtime, agent-engine, features
desktop (agent)           → 以上全部 + client
server (agent-server)     → api, core, features, protocol
client (agent-client)     → protocol
```

- 跨层加依赖前先确认方向；反向引用会破坏编译与分层。`client` 只依赖 `protocol`，`server` 不依赖 `desktop`。
- `crates/protocol` / `api` / `client` / `server` 来自 2026-12 的 daemon 拆分，设计见 `docs/design/2026-12-03-agent-daemon-split-design.md`。

## 命令（cargo-make 是统一入口）

| 目的 | 命令 |
|------|------|
| 查看全部任务 | `cargo make --list-all-steps` |
| 本地复现 CI | `cargo make ci`（fmt + clippy + tsc + rust test + ui build） |
| Rust 检查 | `cd crates/desktop && cargo check` |
| Rust 测试 | `cd crates/desktop && cargo test` |
| 单个 Rust 测试 | `cd crates/desktop && cargo test -p agent-engine <test_name>` |
| server 集成测试 | `cargo test -p agent-server`（workspace 根） |
| 前端类型检查 | `cd crates/desktop/frontend && npx tsc --noEmit` |
| 前端测试 / 单个 | `pnpm test` / `pnpm exec vitest run src/x.test.ts` |
| 注释 + IPC 文档门 | `cargo make docs-check` |
| 开发（Vite 1420 + Tauri） | `cargo make tauri-dev` |

- 前端包管理器是 **pnpm**（`pnpm-lock.yaml`，CI 用 `--frozen-lockfile`）。`npm run dev/build` 仍可用，因为 `tauri.conf.json` 直接调用它；但安装依赖用 pnpm，别产生 `package-lock.json`。
- `crates/desktop/clippy.toml` 禁止 `unwrap`/`expect`；CI 以 `-D warnings` 跑 clippy。CI 不跑 `docs-check` 和 `ui-lint`，提交前手动跑。
- CI 只在 `main` 上触发（`.github/workflows/ci.yml`）。

## 代码约定

- 注释/文档用简体中文（`//`、`///`、`//!` 同文件不混排）；标识符、字符串字面量、`log::` 消息、错误 Display、IPC 事件名保持英文。
- `cargo make docs-check` 扫 `crates/desktop/src`：无中文的注释判失败；每个 `#[tauri::command]` 函数**属性上方**必须有 `///` 文档（`crates/desktop/src/app/commands/` 下）。
- 新增 IPC 命令：`crates/desktop/src/app/commands/`，在 **`crates/desktop/src/main.rs` 的 `generate_handler!`** 注册（不在 `lib.rs`）。
- 新增工具：`crates/agent/src/tools/`，在 `ToolRegistry::new()` 注册；内置工具优先复用 `rig-tools`，不要手写 `impl Tool`。
- 新增 provider：`crates/llm/src/model.rs` 枚举 + `provider.rs` 注册，并把 base URL 加进 `crates/desktop/tauri.conf.json` 的 `connect-src`，否则被 CSP 拦。
- 前端在 `crates/desktop/frontend/src/{api,components,store,types}`，React 19 + Zustand + antd。

## 已知坑

- **Rig 0.46**：provider 没有 feature flag（`features = ["openai"]` 会构建失败）；`schemars` 必须 1.2.x；`ToolResult.is_error` 必须透传。细节见 `docs/agents/traps.md`。
- **禁止按字节截断字符串**（中文会 panic 在 `is not a char boundary`）；预览/截断统一用 `core::util::truncate_chars`。
- `tauri.conf.json` 的 `beforeDevCommand` 用对象形式依赖 `cwd: "./frontend"`；改回字符串会从 `crates/desktop` 下执行，vite 起不来。
- 文档一律写 `docs/{prd,specs,design,plans,roadmap}/`。`.omo/`、`openspec/`、`.opencode/`、`.superpowers/` 已 gitignore，不作为文档源（有参考价值的内容摘到 `docs/`）。
- 安全红线：API key 不硬编码、SQL 全部参数化（`rusqlite::params!`）、日志不打印敏感值、禁 `as any` / `@ts-ignore`。详见 `docs/agents/safety.md`。
