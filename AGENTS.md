# 项目 AI 协作规范 (AGENTS.md)

> 本文件是**始终加载**的硬约束层：只放「动代码前必须知道」的规则。细节按需加载，见第 4 段。
> 深入文档：`docs/agents/`（architecture · code-style · business · references · traps）。

## 1. 技术栈与架构约束

**技术栈**：Tauri 2.x 桌面壳 + Rust（Tokio / reqwest / rusqlite）+ **Rig v0.46**（AI 层）+ React 19 / TypeScript / Vite 5 + Zustand + antd 6 + TailwindCSS 3。架构细节见 [architecture.md](docs/agents/architecture.md)。

### 仓库形态

- Cargo workspace 根在仓库根，但**根目录没有包**：`Cargo.toml` 只有 `members = ["crates/*"]` 和 `[profile.dev.package."*"]` / `[profile.test.package."*"]` 的 `debug = false`（规避本机 MSVC 14.44 的 D8050 C 依赖编译失败，**勿删**）。
- 桌面应用是 `crates/desktop/`：包名 `agent`，lib 名 `agent_lib`。`cargo make` 仅 `tauri-*` 任务在 `crates/desktop` 执行，其余 Rust 任务在 workspace 根执行，与 CI 一致。
- 目录名 ≠ 包名：`crates/agent` = `agent-engine`，`crates/desktop` = `agent`，`crates/server` = `agent-server`。`cargo -p` 用包名，`cargo test --test` 用文件名。
- 只有根目录一个 `Cargo.lock`；在子目录跑 cargo 不要让它另生成锁文件。

### crate 分层（只允许上层依赖下层）

```
core、protocol            叶层，无内部依赖
llm、runtime              → core（两者并列，互不依赖）
agent (agent-engine)      → core, llm, runtime, protocol
features                  → core, llm, runtime, agent-engine
api                       → protocol, core, llm, runtime, agent-engine, features
desktop (agent)           → client（dev 依赖 protocol）+ Tauri，不依赖后端业务 crate
server (agent-server)     → api, core, features, protocol, client
client (agent-client)     → protocol
sdk (agent-sdk)           → client, protocol, core
```

- 跨层加依赖前先确认方向；反向引用会破坏编译与分层。`client` 只依赖 `protocol`，`server` 不依赖 `desktop`。
- `crates/protocol` / `api` / `client` / `server` 来自 2026-12 的 daemon 拆分，设计见 `docs/design/2026-12-03-agent-daemon-split-design.md`。

### 命令（cargo-make 是唯一入口）

**一律用 `cargo make <task>`，不要直接写 `cargo` / `pnpm` / `npx` 裸命令**——任务已封装好 cwd、参数与 CI 一致性。任务定义在根 `Makefile.toml`，缺命令就**先加任务**再用。

| 目的 | 命令 |
|------|------|
| 查看全部任务 | `cargo make`（= `--list-all-steps`） |
| 本地复现 CI | `cargo make ci`（无代码注释 + fmt + clippy + tsc + eslint + vitest + workspace rust test + ui build） |
| Rust 检查 / clippy | `cargo make rust-check` / `cargo make rust-clippy` |
| Rust 测试 / 单个 | `cargo make rust-test` / `cargo make rust-test-one <test_name>` |
| server 集成测试 | `cargo make server-test` |
| 前端类型检查 / lint | `cargo make ui-typecheck` / `cargo make ui-lint` |
| 前端测试 / 单个 | `cargo make ui-test` / `cargo make ui-test-one <file>` |
| 无代码注释 + 提示词 + 看板 + 阶段门 | `cargo make docs-check` |
| 无代码注释校验 / 守卫测试 | `cargo make no-comments-check` / `cargo make no-comments-test` |
| 看板校验 / 归档 | `cargo make board-check` / `cargo make board-archive` |
| change 校验 / 归档 | `cargo make flow-check` / `cargo make change-archive <name>` |
| 开发（Vite 1420 + Tauri） | `cargo make tauri-dev` |
| 生产打包 | `cargo make tauri-build` |

- 前端包管理器是 **pnpm**（`pnpm-lock.yaml`，CI 用 `--frozen-lockfile`）；`tauri.conf.json` 直连 `npm run dev/build`，故 `npm run` 仍可用，但**安装依赖用 pnpm**，别产生 `package-lock.json`。
- **`scripts/` 下的脚本只允许 Node 的 `.js` / `.mjs`**，不新增 PowerShell / Bash / Python 脚本；统一由 `Makefile.toml` 以 `node scripts/xxx.mjs` 调用。
- `crates/desktop/clippy.toml` 禁止 `unwrap`/`expect`；CI 以 `-D warnings` 对全 workspace 跑 clippy。`cargo make ci` 已包含无代码注释守卫；`docs-check` 另含提示词/看板/阶段门，提交前手动跑。
- CI 只在 `master` 上触发（`.github/workflows/ci.yml`）；Rust 任务与 CI 均覆盖整个 workspace（`crates/*`）。

### 关键版本约束

- **Rig 0.46**：provider **没有** feature flag（`features = ["openai"]` 会构建失败），正确写法是裸 `rig = "0.46"`；`schemars` 必须 1.2.x。详见 [architecture.md](docs/agents/architecture.md#rig-框架) 与 [traps.md](docs/agents/traps.md)。
- **禁止按字节截断字符串**（中文会 panic 在 `is not a char boundary`）；预览/截断统一用 `core::util::truncate_chars`。

### 扩展点（新增能力时改这里）

- **IPC 命令**：`crates/desktop/src/app/commands/`，在 **`crates/desktop/src/main.rs` 的 `generate_handler!`** 注册（不在 `lib.rs`）；新增业务 RPC 改 `crates/protocol/src/methods.rs`、`crates/server` 分发与 `crates/api` 实现，再在前端 `crates/desktop/frontend/src/api/` 暴露。
- **工具**：`crates/agent/src/tools/`，在 `ToolRegistry::new()` 注册；内置工具优先复用 `rig-tools`，不要手写 `impl Tool`。
- **provider**：`crates/llm/src/catalog.rs` 的 `PROVIDER_SPECS` 数据表 + `provider.rs` 装配 + `rig.rs` 构造分支；模型请求由 daemon 发出，桌面壳 CSP 仅允许本地 IPC，无需改 `connect-src`。
- **前端**：`crates/desktop/frontend/src/{api,components,store,types}`。

## 2. 代码风格与规范

完整规范见 [code-style.md](docs/agents/code-style.md)。

### 代码注释与说明文档

- **禁止在代码与配置中添加任何注释**：Rust 的 `//`、`///`、`//!`、`/* */`，前端的 `//`、`/* */`、JSDoc、JSX 注释，以及脚本、CSS、TOML、YAML、JSONC、`.gitignore` 注释一律不允许；shebang（`#!`）除外。
- 需要说明的业务规则、边界条件、设计取舍与示例统一写到 `docs/code-notes/` 对应模块文档（索引见 [README](docs/code-notes/README.md)）或 `docs/{prd,specs,design,plans,roadmap}/`；标识符、字符串字面量、`log::` 消息、错误 Display、IPC 事件名保持英文。
- `cargo make docs-check` 与 `cargo make ci` 运行 `scripts/check-no-comments.mjs`，发现任意代码注释即失败；`docs-check` 同时校验提示词字面量、任务看板与 change 阶段门。
- 文档一律写 `docs/{prd,specs,design,plans,roadmap}/`。`.omo/`、`openspec/`、`.opencode/`、`.superpowers/` 已 gitignore，不作为文档源（有参考价值的内容摘到 `docs/`）。

### 类型与安全红线

- 遵守 `clippy.toml`：不用 `unwrap`/`expect`。
- 禁止 `as any`、`@ts-ignore`、`@ts-expect-error`；Rust 优先强类型枚举。
- API key 不硬编码、SQL 全部参数化（`rusqlite::params!`）、日志不打印敏感值。

## 3. 业务上下文

本项目是一个 **Tauri 桌面 AI 编码代理**：`desktop` 是瘦客户端，连接常驻 `agent-server` daemon，经 JSON-RPC 转发调用 tauri-free 的 `crates/api`。核心领域见 [business.md](docs/agents/business.md) 与 [architecture.md](docs/agents/architecture.md)。

- **核心域**：会话（session）、Agent 定义（agents）、记忆（memory）、工具与审批（tools / MCP）、技能（外部 `skills` CLI 装 SKILL.md，不进本应用 ToolRegistry）、工作区索引、工作流引擎。
- **流程裁决**：遵循全局 `AGENTS.md`（Spec Kit 定规范 · OpenSpec 管日常变更 · GSD 管跨阶段长任务 · Superpowers 管 TDD/验证）；本项目日常变更走 **OpenSpec + branch-per-session**，详见 [business.md](docs/agents/business.md)。
- **Git**：AI 只做到本地 `commit` / `merge` 为止，**禁止主动 `git push`**；推送是纯人工操作。

## 4. 外部文档引用（按需加载）

| 想了解 | 加载 |
|--------|------|
| 技术栈、crate 分层、IPC、Rig、Agent 循环、工具、记忆、DB | [docs/agents/architecture.md](docs/agents/architecture.md) |
| 无代码注释/编码/类型安全/依赖管理/配置约定 | [docs/agents/code-style.md](docs/agents/code-style.md) |
| 产品域、Agent 定义、branch-per-session、OpenSpec 流程 | [docs/agents/business.md](docs/agents/business.md) |
| 构建环境长尾坑（MSVC D8050、WebView2 Low IL）、Rig 迁移史 | [docs/agents/traps.md](docs/agents/traps.md) |
| 文档/设计/计划归档与外部链接索引 | [docs/agents/references.md](docs/agents/references.md) |
| 历史设计决策 | `docs/design/` |
| 历史实施计划 | `docs/plans/` |
| 产品需求 / 规格 / 路线图 | `docs/prd/` · `docs/specs/` · `docs/roadmap/` |

> 加载顺序：先读第 1–3 段；只有当任务触及对应主题时再打开第 4 段指向的文件，避免一次性拉入全部上下文。
