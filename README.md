# Agent - Cross-platform AI Agent Client

A cross-platform AI coding agent desktop built with Rust (Tauri 2.x) and React. The desktop is a thin client connected to a long-running `agent-server` daemon, supporting multiple LLM providers, built-in tools, MCP servers, skills and workflow orchestration.

> 开发文档见 [AGENTS.md](AGENTS.md) 和 [docs/](docs/) 目录。

## Features

- **Cross-platform desktop**: Windows / macOS / Linux (Tauri 2.x)
- **Multi-provider LLM**: OpenAI, Anthropic and other providers through a data-driven provider registry (Rig 0.46)
- **Agent engine**: multi-turn tool loop, approvals, clarifications, subagents, tests and skills
- **MCP & tools**: built-in tools (file read/write/edit, grep, shell, etc.) plus external MCP servers and skills
- **Persistent storage**: SQLite sessions, messages, memory and traces
- **Modern UI**: React 19 + TypeScript + Vite + antd + TailwindCSS

## Tech Stack

| Layer | Technology |
|-------|------------|
| Framework | Tauri 2.x |
| Backend | Rust workspace (Tokio, reqwest, rusqlite, Rig 0.46) |
| Frontend | React 19 + TypeScript + Vite 5 |
| Styling | TailwindCSS 3 + antd 6 |
| State | Zustand |
| Database | SQLite |

## Project Structure

```
agent/
├── Cargo.toml                 # Cargo workspace（仅 members = ["crates/*"]）
├── crates/
│   ├── core/                  # 基础设施：配置、SQLite 仓储、提示词、通用类型
│   ├── protocol/              # JSON-RPC 协议与共享消息类型
│   ├── llm/                   # LLM provider 注册、Rig 适配、工具策略
│   ├── runtime/               # 运行时与进程管理
│   ├── agent/                 # agent-engine：工具循环、工具注册表、编排
│   ├── features/              # 业务特性：工作流、技能、MCP、工作区、记忆
│   ├── api/                   # 面向 daemon 的业务 API（会话、任务、配置等）
│   ├── client/                # 轻量协议客户端（依赖 protocol）
│   ├── server/                # agent-server daemon（JSON-RPC/pipe 服务端）
│   ├── sdk/                   # 本机引擎嵌入 SDK（Engine / EngineOptions / TurnHandle）
│   └── desktop/               # Tauri 桌面壳 + frontend/（React 前端）
├── docs/                      # 项目文档（见 AGENTS.md）
├── scripts/                   # AI 工作流脚本（Node .mjs）
└── Makefile.toml              # cargo make 任务入口
```

## Getting Started

### Prerequisites

- Rust（stable 工具链）
- Node.js 20.19+（满足 jsdom 要求；CI 使用 20.x）与 pnpm 9+
- [cargo-make](https://github.com/sagiegurari/cargo-make)（`cargo install cargo-make`）

### Development

统一通过 `cargo make` 执行任务（不要直接调用底层 `cargo` / `pnpm`）：

```bash
# 安装前端依赖
cargo make ui-install

# 查看全部任务
cargo make

# 启动桌面开发（Vite 端口 1420 + Tauri）
cargo make tauri-dev

# 生产打包
cargo make tauri-build

# 本地复现 CI（fmt + clippy + tsc + eslint + vitest + rust 测试 + ui 构建）
cargo make ci
```

其他常用任务：`cargo make rust-test`、`cargo make server-test`、`cargo make ui-test`、`cargo make ui-typecheck`、`cargo make ui-lint`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`。

### VS Code Debugging

共享调试配置在 `.vscode/`（需要安装推荐扩展：rust-analyzer、CodeLLDB）：

| 配置 | 用途 |
|------|------|
| `Tauri: Debug (start Vite)` | 启动 Vite → 用 Cargo 构建并调试 Rust 后端（F5 默认） |
| `Tauri: Debug (Vite already running)` | Vite 已在运行时复用，避免端口 1420 冲突 |
| `Tauri: Attach to Rust process` | 附加到已运行的进程（例如 `cargo make tauri-dev` 启动的应用） |
| `Tauri: Debug (MSVC, Windows)` | Windows 下改用 MSVC 调试器（需 C/C++ 扩展） |
| `UI: Chrome (Vite)` / `UI: Edge (Vite)` | 调试 React 前端 |

Rust 断点直接打在 `crates/desktop/src/**/*.rs`；前端断点打在 `crates/desktop/frontend/src/**/*.ts(x)`。
调试构建会加载 `http://localhost:1420`（见 `crates/desktop/tauri.conf.json` 的 `devUrl`）。

## Configuration

配置文件位于数据目录：Windows 为 `%APPDATA%\agent\config.json`，Linux / macOS 为 `~/.config/agent/config.json`。Provider 由 `crates/llm/src/catalog.rs` 的数据驱动注册表提供（`openai`、`anthropic`、`google`、`groq`、`deepseek`、`zhipu`、`moonshot`、`siliconflow`、`ollama`、`lmstudio`、`llamacpp`、`opencode-go`）。

API key 优先从系统 keychain（服务名 `agent-ai-client`，条目 `provider:<id>`）读取，`config.json` 中的 `api_key` 仅作明文回退：

```json
{
  "providers": [
    {
      "id": "openai",
      "name": "OpenAI",
      "api_key": "",
      "base_url": "",
      "enabled": true,
      "models": [
        { "id": "gpt-4o", "name": "GPT-4o" },
        { "id": "gpt-4-turbo", "name": "GPT-4 Turbo" }
      ]
    },
    {
      "id": "anthropic",
      "name": "Anthropic",
      "api_key": "",
      "base_url": "",
      "enabled": true,
      "models": [
        { "id": "claude-3-opus-20240229", "name": "Claude 3 Opus" }
      ]
    }
  ],
  "default_model": { "provider": "openai", "model_id": "gpt-4o" }
}
```

## Adding Custom Tools

In `crates/agent/src/tools/` implement `Tool` (or prefer `rig-tools` built-ins) and register it in `ToolRegistry::new()`（在 `registry/` 子模块中装配）：

```rust
registry.register("my_tool", Arc::new(MyTool::new()), true);
```

## License

MIT
