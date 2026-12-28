# 代码说明：配置与工作流

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `.gitignore`

### 原 L1 · 配置注释
关联代码：`target/`

> Rust
> 任意层级的 target/ 都忽略（历史上 crates/desktop/target 曾残留 79GB 产物）

### 原 L5 · 配置注释
关联代码：`**/node_modules`

> Node
> 前端目录名历史上有过 src-ui / ui 等变体，用通配避免重命名时漏改

### 原 L10 · 配置注释
关联代码：`.idea`

> IDE

### 原 L14 · 配置注释
关联代码：`.obsidian/`

> Obsidian 本地配置（看板等插件设置，不入库）

### 原 L16 · 配置注释
关联代码：`.vscode/*`

> Shared VS Code configs (debug + workspace settings) are tracked

### 原 L23 · 配置注释
关联代码：`.DS_Store`

> OS

### 原 L27 · 配置注释
关联代码：`.omo/`

> Agent tools & temp

### 原 L33 · 配置注释
关联代码：`crates/desktop/frontend/*.png`

> 仅忽略前端截图产物；crates/desktop/icons/ 的应用图标必须保持跟踪

### 原 L36 · 配置注释
关联代码：`**/.eslintcache`

> Lint / format cache

### 原 L39 · 配置注释
关联代码：`**/test-results/`

> Test artifacts

### 原 L43 · 配置注释
关联代码：`*.log`

> Log files

### 原 L46 · 配置注释
关联代码：`.playwright-cli/`

> Playwright CLI

## `.vscode/launch.json`

### 原 L2 · 行注释
关联代码：`"version": "0.2.0",`

> VS Code debugging for the Tauri app.
> The Rust backend is a Cargo project (crates/desktop/Cargo.toml); a debug build
> compiles `tauri` without the `custom-protocol` feature, so the binary loads
> the Vite dev server at http://localhost:1420 (see crates/desktop/tauri.conf.json).

### 原 L10 · 行注释
关联代码：`"name": "Tauri: Debug (start Vite)",`

> Recommended: builds the Rust backend with Cargo and starts Vite first.
> Requires the CodeLLDB extension (vadimcn.vscode-lldb).

### 原 L38 · 行注释
关联代码：`"name": "Tauri: Debug (Vite already running)",`

> Same as above, but reuse a Vite server that is already running.

### 原 L64 · 行注释
关联代码：`"name": "Tauri: Attach to Rust process",`

> Attach to an app started outside VS Code, e.g. `cargo tauri dev`.

### 原 L72 · 行注释
关联代码：`"name": "Tauri: Debug (MSVC, Windows)",`

> Windows-only alternative to CodeLLDB, uses the MSVC debugger.
> Requires the C/C++ extension (ms-vscode.cpptools).

### 原 L88 · 行注释
关联代码：`"name": "UI: Chrome (Vite)",`

> Debug the frontend itself in Chrome/Edge.

## `.vscode/tasks.json`

### 原 L5 · 行注释
关联代码：`"label": "ui: dev",`

> Background Vite dev server used by the Tauri debug configs.
> Ends when Vite prints "ready in ...", so the debugger can start.

### 原 L79 · 行注释
关联代码：`"label": "tauri: dev",`

> Full Tauri dev loop (start Vite + build + run) without a debugger.

## `Cargo.toml`

### 原 L5 · 配置注释
关联代码：`[profile.dev.package."*"]`

> 依赖包关闭 debuginfo：cc-rs 在 debug 构建下会给 C 源文件加 -Z7，本机 MSVC 14.44
> 在「被 Rust 进程以 CreateProcess 方式启动 + -Z7」时会报 D8050
> （cannot execute c1.dll: failed to get command line into debug records），
> 导致 aws-lc-sys / stacker / libsqlite3-sys 等 C 依赖无法从零编译。
> 该设置不影响 workspace 自身 crate 的调试信息。

## `Makefile.toml`

### 原 L1 · 配置注释
关联代码：`[config]`

> cargo-make 任务定义 —— 项目统一构建入口
> 用法：
>   cargo make                  # 列出全部任务
>   cargo make <task>           # 执行任务，例如 cargo make ci
>   cargo make --list-all-steps # 查看任务与分类
> 注意：workspace 根在仓库根，桌面端真实包在 crates/desktop/。
> 桌面相关任务用 cwd 切换进去；server 任务直接跑在 workspace 根。

### 原 L19 · 配置注释
关联代码：`[tasks.rust-fmt]`

> ─────────────────────────── Rust ───────────────────────────

### 原 L86 · 配置注释
关联代码：`[tasks.ui-install]`

> ─────────────────────────── 前端 ───────────────────────────

### 原 L135 · 配置注释
关联代码：`[tasks.daemon-reset]`

> ─────────────────────────── Tauri ──────────────────────────

### 原 L158 · 配置注释
关联代码：`[tasks.check]`

> ─────────────────────────── 组合任务 ────────────────────────

### 原 L222 · 配置注释
关联代码：`[tasks.default]`

> ─────────────────────────── 默认任务 ────────────────────────
