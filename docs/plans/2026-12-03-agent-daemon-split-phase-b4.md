# Phase B4：删除 Local 模式与桌面直连命令

> 设计依据：`docs/design/2026-12-03-agent-daemon-split-design.md` §8.6、§9 步骤 7。
> 完成判据：`AppState` 从 `desktop` 彻底消失；桌面只剩「连接 daemon + 转发 + 窗口」。

## 目标

1. 删除 `AgentMode::Local`，桌面只走远程模式；非 Windows 明确报错而不是静默回退。
2. 删除 `crates/desktop/src/app/commands/` 下全部业务命令薄包装，仅保留 `rpc` 与 `set_window_position`。
3. 删除随 Local 模式存在的装配壳（`TauriEventSink`、`AppState` 兼容壳、`Ui` 壳）。
4. `crates/desktop` 不再构造或引用 `AppState`；依赖裁剪到远程连接所需。

## 范围

### 删除

| 目标 | 原因 |
|---|---|
| `src/app/commands/{execution,intent,intent_plan,lifecycle,mcp,memory,model,orchestrate,persona,project,project_env,prompt,provider,session,settings,skills,tool,toolchain,workflow}.rs` | 业务命令已由 `agent-api` + `agent-server` 承接 |
| `src/app/state.rs` | `AppState` 兼容壳，仅命令层引用 |
| `src/app/ui.rs` | `agent_api::ui` 转发壳，无引用 |
| `src/app/events.rs` | `TauriEventSink` 仅 Local 模式使用 |
| `src/app/config.rs` | 兼容壳；`cli/toolchain.rs` 改为直接 `use agent_api::config::AppConfig` |
| `tests/session_tauri_free.rs` | 被扫描的文件已删除，目的被新结构测试取代 |

### 修改

- `src/main.rs`
  - `invoke_handler` 只保留 `commands::rpc`、`commands::window::set_window_position`。
  - `setup` 删掉 `Local` 分支：只做 `RemoteState::connect_blocking` + 事件泵。
  - 删除 `AppState` / `TauriEventSink` 导入。
- `src/app/remote.rs`
  - 删除 `AgentMode` 枚举、`from_env`、`current_mode`。
  - 非 Windows 时 `connect_blocking` 前置检查返回明确错误（不连通即启动失败）。
  - `#[cfg(not(windows))]` 的 stop 辅助函数保留（不属模式切换）。
- `src/app/mod.rs` 移除已删模块声明与失效文档注释。
- `src/app/commands/mod.rs` 只声明并重导出 `remote`、`window`（window 用模块内路径注册）。
- `src/lib.rs` 文档注释更新：只装配远程连接，不再装配 `AppState`。
- `Cargo.toml` 删除确认无用的 workspace 依赖：`agent-engine`、`agent-llm`、`agent-features`（若 `cargo check` 报错则逐项回退）。
- `docs/agents/overview.md`：`desktop` 职责改为「连接 daemon + rpc 转发 + 窗口控制」；删除 Local 描述。
- 设计文档 §8.6 表格与 §9 步骤 7 补「已实现」状态。

### 新增

- `tests/desktop_is_thin_client.rs`：源码扫描红线
  - `crates/desktop/src` 内（排除注释行）不得出现 `AppState`、`TauriEventSink`。
  - `main.rs` 的 `generate_handler!` 只含 `commands::rpc` 与 `commands::window::set_window_position`。

### 不改

- `src/app/cli/`（`agent toolchain` 独立 CLI，直接使用 `agent_runtime`，不构造 `AppState`）。
- 前端：仅 `rpc` 与 `set_window_position` 两处 `invoke`，无需改动。
- `agent-api` / `agent-server` / `agent-client` / `agent-protocol`。

## 步骤

### B4.1 删除命令层与装配壳

删除上表文件；`main.rs` handler 精简；`app/mod.rs`、`commands/mod.rs`、`lib.rs` 同步；`cli/toolchain.rs` 改直接引用 `agent_api::config`。

判据：`cargo check -p agent` 通过（此时 Local 分支仍存在但已无命令可调，允许暂时编译不过的唯一原因只能是 missing `commands::*`，下一步一起修）。

### B4.2 删除 Local 模式

`remote.rs` 删 `AgentMode` 及环境变量解析；`main.rs` `setup` 单一路径；非 Windows 明确报错。删除 `TauriEventSink` 引用。

判据：`cargo check -p agent` 通过；`grep` 不再命中 `AgentMode`、`AGENT_MODE`。

### B4.3 结构红线测试 + 依赖裁剪

新增 `tests/desktop_is_thin_client.rs`；`Cargo.toml` 裁三项依赖。

判据：`cargo test -p agent --test desktop_is_thin_client` 通过。

### B4.4 文档同步 + 全量验证

更新 `docs/agents/overview.md`、设计文档；跑：
`cargo test --workspace --all-targets`、`cargo make server-build`、`cargo tree -p agent-server | Select-String tauri`（空）、`cd src-ui && npx tsc --noEmit`、`cargo fmt --check`（仅历史 diff）。

### B4.5 桌面冒烟（用户，普通终端）

`cargo make tauri-dev`：首屏加载、发送流式回合、关窗后 daemon 存活、重开连回。

## 执行记录

| 步 | 内容 | 结果 |
|---|---|---|
| B4.1 | 删除 19 个业务命令文件、`state.rs`/`ui.rs`/`events.rs`/`config.rs` 四个壳、`tests/session_tauri_free.rs`；`main.rs` handler 只留 `rpc` + `set_window_position` | `cargo check -p agent --all-targets` 通过 |
| B4.2 | `remote.rs` 删除 `AgentMode`/`AGENT_MODE`；`setup` 单路径；非 Windows 在 `connect_blocking` 明确报错 | `grep AgentMode` 无命中 |
| B4.3 | 新增 `tests/desktop_is_thin_client.rs`（源码扫描 `AppState`/`TauriEventSink` + handler 数量） | 2 passed |
| B4.4 | 文档同步（设计 §8.6/§8.8/§9、`overview.md`） | 已更新 |
| B4.5 | 桌面冒烟 | 已通过（首屏、读操作、流式、关窗存活） |

### 偏差

- **依赖裁剪范围变更**：`agent-engine` / `agent-llm` / `agent-features` 被 `crates/desktop/tests` 直接使用，
  不能删。改为删除 24 个确认零引用的直接依赖（`reqwest`、`rusqlite`、`git2`、`rmcp`、`keyring`、
  `tokio-cron-scheduler`、`zip`/`tar`/`flate2`、`chrono`、`uuid`、`dirs`、`regex`、`semver`、
  `sha2`、`glob`、`notify`、`urlencoding`、`futures`、`async-trait`、`thiserror`、`serde_yaml`、
  `tauri-plugin-log`、`rig-harness`）。`rig` / `rig-tools` 被工具测试使用，保留。
- **`cli/toolchain.rs` 与 `tests/intent_decomposition_eval.rs`** 原引用 `app::config` 兼容壳，
  改为直接 `agent_api::config`。
- **遗留（非 B4 范围）**：`app::run(Cli)` 在 `main.rs` 中没有调用点，`agent toolchain` 子命令当前不可达
  （B3.2 重写 `main.rs` 时丢失）。CLI 仍与 daemon 共享数据库/工具链目录，属已知限制。

## 风险与偏差

- **非 Windows**：命名管道尚只有 Windows 实现，B4 后非 Windows 无法启动桌面端。设计文档本就以 Windows 为先；Unix socket 属后续批次。明确报错优于静默回退成双所有者。
- **CLI 与 daemon 共享数据库**：`agent toolchain` 直接读配置与工具链目录，不经 daemon。属已知限制（短命令、无长事务），不在 B4 处理。
- **依赖裁剪不确定**：`agent-engine`/`agent-llm`/`agent-features` 若仍被 `cli` 或测试间接引用，回退对应项并记录。
- 桌面冒烟仍受 WebView2 沙箱限制，需用户普通终端执行。
