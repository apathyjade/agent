# Agent 运行时与客户端分离 — Phase A：结构性抽取 — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把单 crate 的单体后端拆成 Cargo workspace 下的九个 crate，并抽掉 `AppHandle` 直接调用，为后续 daemon 化铺路 —— 全程行为零变化。

**Architecture:** 先搬目录（路径类改动一次做完），再把 `AppHandle::emit` 换成自定义 `EventSink` trait（编译期即可发现所有残留），最后按依赖序把 `core → runtime → llm → agent → features` 逐个提成独立 crate，用 `cargo check` 与既有测试守住等价性。

**Tech Stack:** Rust 2021 / Cargo workspace / Tauri 2.11 / serde / rusqlite / rig 0.46

**Spec:** `docs/design/2026-12-03-agent-daemon-split-design.md`

## 为什么拆成两个计划

设计文档的步骤 0–7 是一条链，但在步骤 3 结束处有一个天然的交付边界：**crate 拆完、行为不变、应用照常能跑**。Phase B（协议 + daemon 迁移）的任务细节依赖 Phase A 实际产出的 crate 名、目录与签名，现在写只能是猜。

所以本计划只覆盖 Phase A（设计文档 §9 的步骤 0–3）。Phase B 在 Phase A 落地后另写。

## Global Constraints

- edition 2021，`rust-version = "1.77.2"`
- 所有 crate `publish = false`
- **除 `desktop` 外，任何 crate 的依赖里不得出现 `tauri`**
- **`protocol` 不得依赖任何项目内 crate**
- 注释用简体中文；标识符、字符串字面量、`log::` 文本、IPC 事件名保持英文
- **只有一个 `Cargo.lock`，位于仓库根并提交**
- 不改 DB schema、不改前端组件（含 `src-ui/src/api/*.ts`）、不改工具实现、不改 Rig 版本
- 目标平台 Windows（路径与长生 slash 不通用），但 crate 结构保持跨平台

## Review Focus

后续任务不会自动覆盖、但最可能让使用者踩到的问题，最可能的在前：

1. **`beforeDevCommand` 的 cwd** —— 在 `crates/desktop` 下执行 `cargo tauri dev` 时，若 `cwd` 没显式写给 `../../src-ui`，vite 起不来，报错信息指向 npm 而不是路径。
2. **两个 `Cargo.lock` 并存** —— 旧的 `crates/desktop/Cargo.lock` 若没删，`cargo check` 会静默用错依赖图，症状是本地通过、CI 挂。
3. **`cargo tauri build` 的产物路径** —— workspace 后 target 目录上移到仓库根，打包若还指向 `crates/desktop/target` 会拿到空目录。
4. **事件 payload 被多加一层包裹** —— `TauriEventSink` 若把 `payload` 再包成 `{payload: …}`，前端 `listen('session_log')` 读不到 `entry`，界面静默空白、不报错。
5. **搬迁漏掉 `#[cfg]` 块** —— `#[cfg(test)]`、`#[cfg(windows)]` 的模块声明最容易在复制时丢，症状是 `cargo test` 少跑一批测试却不报错（测试数变了但没红）。

---

### Task 1: 目录搬迁 `src-tauri/` → `crates/desktop/`

**Files:**
- Move: `src-tauri/` → `crates/desktop/`（整目录，用 `git mv` 保留历史）
- Modify: `crates/desktop/tauri.conf.json`（`build.frontendDist`、`beforeDevCommand`、`beforeBuildCommand`）
- Modify: `Makefile.toml:8,16`
- Modify: `.gitignore:25`
- Modify: `.github/workflows/ci.yml`（6 处）
- Modify: `.github/dependabot.yml:4`
- Modify: `.vscode/tasks.json`（5 处）、`.vscode/settings.json:2`
- Modify: `AGENTS.md`（6 处）、`README.md`（3 处）、`docs/agents/overview.md`（3 处）、`docs/agents/traps.md`（4 处）

**Interfaces:**
- Consumes: 无
- Produces: crate 目录 `crates/desktop/`，`tauri.conf.json` 仍在其内；`cargo` 相关命令此后一律在 `crates/desktop/` 下执行

**不要动** `docs/roadmap/*`、`docs/plans/*` —— 里面的 `src-tauri/` 是当时的事实记录。

- [ ] **Step 1: 搬目录**

```bash
mkdir crates
git mv src-tauri crates/desktop
```

- [ ] **Step 2: 改 `tauri.conf.json` 的三处路径**

```jsonc
"build": {
  "frontendDist": "../../src-ui/dist",
  "devUrl": "http://localhost:1420",
  "beforeDevCommand": { "script": "npm run dev", "cwd": "../../src-ui" },
  "beforeBuildCommand": { "script": "npm run build", "cwd": "../../src-ui" }
}
```

`BeforeDevCommand::ScriptWithOptions { script, cwd, wait }` 已在 `tauri-utils` 中确认支持该形状。

- [ ] **Step 3: 改构建与 CI 配置**

`Makefile.toml`：`RUST_DIR = "crates/desktop"`，第 8 行注释里「真实包在 src-tauri/」同步改成 `crates/desktop/`。

`.gitignore`：`src-tauri/target` → `/target`。

`.github/workflows/ci.yml`：`working-directory: ./src-tauri` → `./crates/desktop`；`hashFiles('src-tauri/Cargo.lock')` → `hashFiles('Cargo.lock')`；`src-tauri/target` 缓存路径 → `target`。

`.github/dependabot.yml`：`directory: '/src-tauri'` → `directory: '/crates/desktop'`。

`.vscode/tasks.json`：`--manifest-path` 与 `cwd` 全部改成 `crates/desktop/Cargo.toml` / `crates/desktop`。

`.vscode/settings.json`：`"rust-analyzer.linkedProjects": ["crates/desktop/Cargo.toml"]`。

- [ ] **Step 4: 改文档里的路径**

`AGENTS.md`（构建命令、速查表）、`README.md`（目录树、调试路径）、`docs/agents/overview.md`（目录树）、`docs/agents/traps.md` 四条全部换成 `crates/desktop/`。

`docs/agents/traps.md` 里这条要**重写结论**而不是替换路径：

> `beforeDevCommand` 的 cwd 是前端目录……路径必须写成 `cd src-ui && ...`

改成：cwd 现在由 `tauri.conf.json` 的 `cwd` 字段显式给出（`../../src-ui`），不再依赖 cwd 推断。

- [ ] **Step 5: 验证编译**

```bash
cargo check --manifest-path crates/desktop/Cargo.toml --all-targets
```

Expected: 与搬迁前同样的 warning 数量，0 error。

- [ ] **Step 6: 验证 dev 与 build**

```bash
cd crates/desktop && cargo tauri dev
cd crates/desktop && cargo tauri build
```

Expected: dev 窗口出现、`http://localhost:1420` 被 vite 服务、界面可交互；build 成功，安装包出现在**仓库根**的 `target/release/bundle/`（workspace 之后 target 上移，`crates/desktop/target/` 下不应有产物）。

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "chore: move src-tauri to crates/desktop"
```

---

### Task 2: `EventSink` trait 替换 `AppHandle::emit`

**Files:**
- Create: `crates/desktop/src/core/events.rs`
- Modify: `crates/desktop/src/core/mod.rs`
- Modify: `crates/desktop/src/app/state.rs`（`TurnLogBook`）
- Modify: `crates/desktop/src/agent/orchestrator/runtime.rs:24`、结构体字段与所有 `emit` 调用
- Modify: `crates/desktop/src/agent/fast_loop.rs`（若有直接 emit）
- Modify: `crates/desktop/src/agent/tools/approval.rs`
- Modify: `crates/desktop/src/main.rs`（构造 `TauriEventSink`）

**Interfaces:**
- Consumes: 无
- Produces:
  - `core::events::EventSink`：
    ```rust
    pub trait EventSink: Send + Sync {
        fn emit(&self, topic: &str, session_id: Option<&str>, turn_id: Option<&str>, payload: serde_json::Value);
    }
    ```
  - `core::events::RecordingSink`（`#[cfg(test)]` 可用，记录 `Vec<(String, Option<String>, Option<String>, Value)>`）
  - `desktop::TauriEventSink::new(app: tauri::AppHandle) -> Self`

放在 `core` 而不是 `agent`：该 trait 只依赖 `serde_json`，放最底层后 `agent` / `features` / `server` 都能用，且不产生环。

- [ ] **Step 1: 写失败的测试**

新建 `crates/desktop/src/core/events.rs`，先只放测试与空 trait 声明：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_sink_collects_events() {
        let sink = RecordingSink::default();
        sink.emit("stream_chunk", Some("s1"), Some("t1"), serde_json::json!({"content": "hi"}));
        let seen = sink.events();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "stream_chunk");
        assert_eq!(seen[0].1.as_deref(), Some("s1"));
        assert_eq!(seen[0].2.as_deref(), Some("t1"));
        assert_eq!(seen[0].3["content"], serde_json::json!("hi"));
    }
}
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cargo test --manifest-path crates/desktop/Cargo.toml events::tests::recording_sink_collects_events
```

Expected: FAIL — `RecordingSink` 未定义。

- [ ] **Step 3: 实现 trait 与 `RecordingSink`**

```rust
/// 事件出口。业务层只依赖它，不认识 Tauri。
pub trait EventSink: Send + Sync {
    fn emit(&self, topic: &str, session_id: Option<&str>, turn_id: Option<&str>, payload: serde_json::Value);
}

/// 测试替身：把事件留在内存里。
#[derive(Default)]
pub struct RecordingSink {
    events: std::sync::Mutex<Vec<(String, Option<String>, Option<String>, serde_json::Value)>>,
}

impl RecordingSink {
    pub fn events(&self) -> Vec<(String, Option<String>, Option<String>, serde_json::Value)> {
        self.events.lock().unwrap().clone()
    }
}

impl EventSink for RecordingSink {
    fn emit(&self, topic: &str, session_id: Option<&str>, turn_id: Option<&str>, payload: serde_json::Value) {
        self.events.lock().unwrap().push((
            topic.to_string(),
            session_id.map(str::to_string),
            turn_id.map(str::to_string),
            payload,
        ));
    }
}
```

在 `core/mod.rs` 加 `pub mod events;`。

- [ ] **Step 4: 运行测试确认通过**

```bash
cargo test --manifest-path crates/desktop/Cargo.toml events::tests::recording_sink_collects_events
```

Expected: PASS。

- [ ] **Step 5: 把 `TurnLogBook` 换成 sink**

`app/state.rs` 的 `TurnLogBook`：字段 `app: Option<AppHandle>` → `sink: Option<Arc<dyn EventSink>>`；`new(app)` → `new(sink)`；`headless()` → `Self { sink: None, .. }`。两处 `app.emit("session_log", …)` / `app.emit("session_log_done", …)` 改成 `sink.emit("session_log", …)` / `sink.emit("session_log_done", …)`，payload 原样透传。

- [ ] **Step 6: 把 `ExecutionRuntime` 换成 sink**

`agent/orchestrator/runtime.rs`：删掉 `use tauri::Emitter;`，字段 `app_handle: Option<tauri::AppHandle>` → `sink: Option<Arc<dyn EventSink>>`，所有 `app_handle.as_ref().map(|a| a.emit(...))` 改为 `if let Some(sink) = &self.sink { sink.emit(...) }`。

- [ ] **Step 7: 加 `TauriEventSink` 并接线**

```rust
/// 把业务层事件转成 Tauri 事件。
///
/// payload 必须原样转发：调用点构造的已经是完整信封
/// （例如 `session_log` 的 `{session_id, turn_id, entry}`）。
/// 这里再加一层包裹会让前端 `listen()` 读不到字段，且不会报错。
pub struct TauriEventSink { app: tauri::AppHandle }

impl EventSink for TauriEventSink {
    fn emit(&self, topic: &str, _session_id: Option<&str>, _turn_id: Option<&str>, payload: serde_json::Value) {
        let _ = self.app.emit(topic, payload);
    }
}
```

`session_id` / `turn_id` 两个参数本阶段不用，它们是 Phase B 事件路由与补发所需，先留着避免二次改签名。

在 `crates/desktop/src/lib.rs`（或 `app/mod.rs`）导出，`state.rs` 里用 `Arc::new(TauriEventSink::new(app_handle.clone()))` 构造。

- [ ] **Step 8: 全仓确认没有残留**

```bash
grep -rn "\.emit(" crates/desktop/src --include=*.rs | grep -v "sink.emit\|TauriEventSink\|core/events.rs"
```

Expected: 只剩 `app/commands/window.rs` 等纯客户端事件的 emit（那些不属于业务层，可保留）。

- [ ] **Step 9: 验证等价性**

```bash
cargo test --manifest-path crates/desktop/Cargo.toml
cd crates/desktop && cargo tauri dev
```

Expected: 测试数与改动前一致且全绿；界面发一条消息，流式输出与回合日志照旧。

- [ ] **Step 10: Commit**

```bash
git add -A && git commit -m "refactor: replace AppHandle::emit with EventSink trait"
```

---

### Task 3: workspace 根 + `crates/protocol` 骨架

**Files:**
- Create: `Cargo.toml`（仓库根，virtual workspace）
- Create: `crates/protocol/Cargo.toml`、`crates/protocol/src/lib.rs`
- Delete: `crates/desktop/Cargo.lock`
- Modify: `.gitignore`（去掉 `Cargo.lock` 条目）
- Modify: `crates/desktop/Cargo.toml`（加 `[workspace.package]` 继承，见 Step 3）

**Interfaces:**
- Consumes: 无
- Produces: workspace 根；crate `agent-protocol`（导入名 `agent_protocol`），此阶段只有 `PROTOCOL_VERSION` 常量

- [ ] **Step 1: 建 virtual workspace**

`Cargo.toml`（仓库根）：

```toml
[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.77.2"
license = "MIT"
publish = false
```

- [ ] **Step 2: 删旧锁文件、放行根锁**

```bash
git rm --cached crates/desktop/Cargo.lock
rm crates/desktop/Cargo.lock
```

`.gitignore` 里删掉 `Cargo.lock` 那一行，让根 `Cargo.lock` 可以提交。

- [ ] **Step 3: 建 protocol crate**

`crates/protocol/Cargo.toml`：

```toml
[package]
name = "agent-protocol"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
publish.workspace = true

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

`crates/protocol/src/lib.rs`：

```rust
//! 客户端与 agent-server 之间的协议类型。
//!
//! 本 crate 不依赖任何项目内 crate，也不依赖 tauri。

/// 协议版本。任何破坏性改动都要 +1。
pub const PROTOCOL_VERSION: u32 = 1;
```

- [ ] **Step 4: 让 desktop 继承 workspace 版本**

`crates/desktop/Cargo.toml` 的 `[package]` 里把 `version = "0.1.0"` / `edition = "2021"` / `rust-version` 换成 `.workspace = true`，并加 `publish = false`。`[lib]` 与 `[[bin]]` 保持不动。

- [ ] **Step 5: 验证只有一个锁文件**

```bash
cargo check --workspace
Get-ChildItem -Recurse -Filter Cargo.lock | Measure-Object
```

Expected: `cargo check` 0 error；`Count` 为 1，路径在仓库根。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "build: introduce cargo workspace with protocol crate"
```

---

### Task 4: 事件负载类型下沉到 `protocol`

**Files:**
- Create: `crates/protocol/src/events.rs`
- Modify: `crates/protocol/src/lib.rs`（`pub mod events;`）
- Modify: `crates/desktop/src/app/commands/session.rs:2620`（`IntentResolvedEvent` 移走，原位 `pub use`）
- Modify: `crates/desktop/src/agent/orchestrator/plan_types.rs`（`PlanProgressEvent`、`ExecutionLogEntry` 移走）
- Modify: `crates/desktop/src/agent/orchestrator/event_bridge.rs`（`OrchestrationEvent` 移走）
- Modify: `crates/desktop/Cargo.toml`（加 `agent-protocol` 依赖）

**Interfaces:**
- Consumes: `agent_protocol::PROTOCOL_VERSION`（Task 3）
- Produces: `agent_protocol::events::{PlanProgressEvent, ExecutionLogEntry, IntentResolvedEvent, OrchestrationEvent}`；原位置以 `pub use agent_protocol::events::X;` 保留同名，调用方零改动

原位置保留 `pub use`，是为了让这次搬迁不产生上百个调用点的改动。让它们最终消失是 Phase B 的事。

- [ ] **Step 1: 写序列化往返测试**

`crates/protocol/src/events.rs` 先只放测试：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_log_entry_round_trips() {
        let entry = ExecutionLogEntry {
            seq: 1,
            at: "2026-12-03T00:00:00Z".into(),
            stage: "execute".into(),
            level: "info".into(),
            title: "调用工具".into(),
            summary: "成功".into(),
            elapsed_ms: Some(10),
            detail: None,
        };
        let json = serde_json::to_string(&entry).unwrap();
        let back: ExecutionLogEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry);
    }
}
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cargo test -p agent-protocol execution_log_entry_round_trips
```

Expected: FAIL — `ExecutionLogEntry` 未定义。

- [ ] **Step 3: 逐个搬类型**

把四个类型连同它们的 `#[derive]` 与 `#[serde(...)]` 属性**原样**从原文件剪到 `crates/protocol/src/events.rs`。**不得改动任何字段名或 serde 属性** —— 这些是线上 wire 格式，前端已依赖。

每个原位置改成：

```rust
pub use agent_protocol::events::PlanProgressEvent;
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cargo test -p agent-protocol
```

Expected: PASS。

- [ ] **Step 5: 验证 desktop 仍全绿**

```bash
cargo test --manifest-path crates/desktop/Cargo.toml
```

Expected: 测试数不变，全绿。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor: move event payload types into agent-protocol"
```

---

### Task 5: 拆出 `crates/core`

**Files:**
- Move: `crates/desktop/src/core/**` → `crates/core/src/**`
- Create: `crates/core/Cargo.toml`
- Modify: 全仓 `crate::core::` → `agent_core::`
- Modify: `crates/desktop/Cargo.toml`、`crates/desktop/src/lib.rs`

**Interfaces:**
- Consumes: 无
- Produces: crate `agent-core`（导入名 `agent_core`），对外导出 `error`、`ipc`、`keychain`、`util`、`db`、`events`

- [ ] **Step 1: 建 crate 并搬文件**

```bash
mkdir crates/core
git mv crates/desktop/src/core crates/core/src
```

`crates/core/Cargo.toml` 依赖：`serde`、`serde_json`、`rusqlite`（`bundled`）、`thiserror`、`chrono`、`uuid`、`dirs`、`keyring`（`windows-native`）、`log`、`agent-protocol`（`path = "../protocol"`）。按 `crates/desktop/Cargo.toml` 里被 `core` 实际用到的清单裁剪，不要整份复制。

- [ ] **Step 2: 改导入路径**

全仓把 `crate::core::` 替换为 `agent_core::`（含 `#[cfg(test)]` 块）：

```bash
cargo check --workspace 2>&1 | Select-String "crate::core|unresolved"
```

先用编译错误定位，再逐一替换；机械替换可用编辑器全局替换。

- [ ] **Step 3: 从 desktop 移除模块声明**

`crates/desktop/src/lib.rs` 删掉 `pub mod core;`，在 `Cargo.toml` 加 `agent-core = { path = "../core" }`。

- [ ] **Step 4: 验证**

```bash
cargo check --workspace --all-targets
cargo test -p agent-core
cargo test --manifest-path crates/desktop/Cargo.toml
```

Expected: 0 error；`agent-core` 的测试数 = 搬迁前 `core` 模块的测试数；desktop 测试数不变。

- [ ] **Step 5: 检查 `core` 没引入违规依赖**

```bash
grep -rn "tauri" crates/core/ ; grep -rn "agent_llm\|agent_engine\|agent_features" crates/core/src
```

Expected: 两条都无输出。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor: extract agent-core crate"
```

---

### Task 6: 拆出 `crates/runtime`

**Files:**
- Move: `crates/desktop/src/runtime/**` → `crates/runtime/src/**`
- Create: `crates/runtime/Cargo.toml`
- Modify: 全仓 `crate::runtime::` → `agent_runtime::`；`crates/desktop/src/lib.rs`、`Cargo.toml`

**Interfaces:**
- Consumes: `agent_core::error::{AppError, Result}`、`agent_core::util`
- Produces: crate `agent-runtime`（导入名 `agent_runtime`），导出 `toolchain`、`project_env`

`runtime` 与 `llm` 并列，**互不依赖**。这一步只搬 `runtime`，不要顺手碰 `llm`。

- [ ] **Step 1: 建 crate 并搬文件**

```bash
mkdir crates/runtime
git mv crates/desktop/src/runtime crates/runtime/src
```

`crates/runtime/Cargo.toml` 依赖：`agent-core`（`path = "../core"`）、`tokio`、`reqwest`、`serde`、`serde_json`、`semver`、`zip`、`tar`、`flate2`、`sha2`、`regex`、`dirs`、`log`、`chrono`。按实际使用裁剪。

- [ ] **Step 2: 改导入路径**

全仓 `crate::runtime::` → `agent_runtime::`。

- [ ] **Step 3: 从 desktop 移除模块声明并接依赖**

`crates/desktop/src/lib.rs` 删 `pub mod runtime;`；`Cargo.toml` 加 `agent-runtime = { path = "../runtime" }`。

- [ ] **Step 4: 验证**

```bash
cargo check --workspace --all-targets
cargo test -p agent-runtime
cargo test --manifest-path crates/desktop/Cargo.toml
```

Expected: 0 error；测试数与搬迁前一致。

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "refactor: extract agent-runtime crate"
```

---

### Task 7: 拆出 `crates/llm`

**Files:**
- Move: `crates/desktop/src/llm/**` → `crates/llm/src/**`
- Create: `crates/llm/Cargo.toml`
- Modify: 全仓 `crate::llm::` → `agent_llm::`；`crates/desktop/src/lib.rs`、`Cargo.toml`

**Interfaces:**
- Consumes: `agent_core::*`、`agent_protocol::events::*`
- Produces: crate `agent-llm`（导入名 `agent_llm`），导出 `model`、`catalog`、`provider`、`rig`、`intent`、`prompt`、`embedding`

- [ ] **Step 1: 建 crate 并搬文件**

```bash
mkdir crates/llm
git mv crates/desktop/src/llm crates/llm/src
```

`crates/llm/Cargo.toml` 依赖：`agent-core`、`agent-protocol`、`rig`（0.46）、`rig-tools`（0.46）、`schemars`（1.2）、`rmcp`、`tokio`、`async-trait`、`futures`、`serde`、`serde_json`、`reqwest`、`log`、`chrono`、`uuid`。

- [ ] **Step 2: 改导入路径**

全仓 `crate::llm::` → `agent_llm::`。

- [ ] **Step 3: 从 desktop 移除模块声明并接依赖**

- [ ] **Step 4: 验证**

```bash
cargo check --workspace --all-targets
cargo test -p agent-llm
cargo test --manifest-path crates/desktop/Cargo.toml
```

Expected: 0 error；测试数不变。

- [ ] **Step 5: 确认没有 tauri 泄漏**

```bash
grep -rn "tauri" crates/llm/src crates/runtime/src
```

Expected: 无输出。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor: extract agent-llm crate"
```

---

### Task 8: 拆出 `crates/agent`（作为 `agent-engine`）

**Files:**
- Move: `crates/desktop/src/agent/**` → `crates/agent/src/**`
- Create: `crates/agent/Cargo.toml`
- Modify: 全仓 `crate::agent::` → `agent_engine::`；`crates/desktop/src/lib.rs`、`Cargo.toml`

**Interfaces:**
- Consumes: `agent_core::*`、`agent_llm::*`、`agent_protocol::events::*`
- Produces: crate `agent-engine`（导入名 `agent_engine`），导出 `fast_loop`、`tools`、`orchestrator`、`workers`、`critic`

包名用 `agent-engine` 而不是 `agent`：目录 `crates/agent` 与 crate 名 `agent` 混在一起读代码时无法分辨，而 `agent` 这个名字在 imports 里会与模块名冲突。

- [ ] **Step 1: 建 crate 并搬文件**

```bash
mkdir crates/agent
git mv crates/desktop/src/agent crates/agent/src
```

- [ ] **Step 2: 处理既有的分层例外**

`agent/orchestrator/pipeline_adapter.rs` 与 `agent/workers/code_explorer.rs` 现在引用 `crate::features::*`，拆出后就是「下层 crate 依赖上层 crate」，Cargo 会直接拒绝（循环依赖）。按 `docs/agents/overview.md:89` 已记录的计划处理：把这两处的具体实现移入 `features`，由调用方注入 trait 对象。

新增：

```rust
// crates/agent/src/orchestrator/pipeline_source.rs
pub trait PipelineSource: Send + Sync {
    fn load(&self, name: &str) -> Option<serde_json::Value>;
}

// crates/agent/src/workers/code_search.rs
#[async_trait::async_trait]
pub trait CodeSearch: Send + Sync {
    async fn search(&self, query: &str, limit: usize) -> Vec<String>;
}
```

`PipelineAdapter` 与 `CodeExplorerWorker` 改为持 `Arc<dyn ...>`，构造处（`app/state.rs`）传入 `features` 的实现。

- [ ] **Step 3: 改导入路径**

全仓 `crate::agent::` → `agent_engine::`。

- [ ] **Step 4: 从 desktop 移除模块声明并接依赖**

- [ ] **Step 5: 验证**

```bash
cargo check --workspace --all-targets
cargo test -p agent-engine
cargo test --manifest-path crates/desktop/Cargo.toml
```

Expected: 0 error；测试数不变。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor: extract agent-engine crate"
```

---

### Task 9: 拆出 `crates/features`

**Files:**
- Move: `crates/desktop/src/features/**` → `crates/features/src/**`
- Create: `crates/features/Cargo.toml`
- Modify: 全仓 `crate::features::` → `agent_features::`；`crates/desktop/src/lib.rs`、`Cargo.toml`

**Interfaces:**
- Consumes: `agent_core::*`、`agent_runtime::*`、`agent_llm::*`、`agent_engine::*`
- Produces: crate `agent-features`（导入名 `agent_features`）；同时实现 Task 8 定义的两个 trait：`WorkflowPipelineSource`、`WorkspaceCodeSearch`

- [ ] **Step 1: 建 crate 并搬文件**

```bash
mkdir crates/features
git mv crates/desktop/src/features crates/features/src
```

- [ ] **Step 2: 实现 Task 8 的两个 trait**

`crates/features/src/workflow/pipeline_source.rs`：`WorkflowPipelineSource` 包装 `features::workflow::scanner`，`load(name)` 返回工作流定义序列化后的 JSON。

`crates/features/src/workspace/code_search.rs`：`WorkspaceCodeSearch` 包装 `features::workspace::search`，`search(query, limit)` 返回匹配行。

- [ ] **Step 3: 改导入路径并从 desktop 移除模块声明**

全仓 `crate::features::` → `agent_features::`；`crates/desktop/src/lib.rs` 删 `pub mod features;`；`Cargo.toml` 加 `agent-features = { path = "../features" }`。

- [ ] **Step 4: 接线两个 trait 实现**

`crates/desktop/src/app/state.rs` 的 `build_orchestrator` 里，给 `PipelineAdapter` 与 `CodeExplorerWorker` 传入 `Arc::new(agent_features::workflow::pipeline_source::WorkflowPipelineSource::new(...))` 等实现。

- [ ] **Step 5: 验证**

```bash
cargo check --workspace --all-targets
cargo test --workspace
cd crates/desktop && cargo tauri dev
```

Expected: 0 error；全部测试绿；界面照常可用，深路径（计划执行）与代码探索仍工作。

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor: extract agent-features crate"
```

---

### Task 10: 边界检查测试

**Files:**
- Create: `crates/protocol/tests/boundaries.rs`

**Interfaces:**
- Consumes: 各 crate 的 `Cargo.toml` 文件（运行时读文件）
- Produces: 一个 `cargo test -p agent-protocol` 会执行的边界断言

- [ ] **Step 1: 写失败的测试**

```rust
// crates/protocol/tests/boundaries.rs
//! 结构红线：这些规则一旦破了，Phase B 就无法进行。

fn manifest(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().unwrap().parent().unwrap();
    std::fs::read_to_string(root.join("crates").join(name).join("Cargo.toml")).unwrap()
}

fn dependencies(name: &str) -> Vec<String> {
    let text = manifest(name);
    let mut deps = Vec::new();
    let mut in_deps = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_deps = t == "[dependencies]" || t.starts_with("[target");
        } else if in_deps && !t.is_empty() && !t.starts_with('#') {
            if let Some(key) = t.split('=').next() {
                deps.push(key.trim().trim_matches('"').to_string());
            }
        }
    }
    deps
}

#[test]
fn only_desktop_may_depend_on_tauri() {
    for name in ["protocol", "core", "runtime", "llm", "agent", "features"] {
        let deps = dependencies(name);
        assert!(
            !deps.iter().any(|d| d.starts_with("tauri")),
            "crate '{name}' 不得依赖 tauri：{deps:?}"
        );
    }
}

#[test]
fn protocol_has_no_project_dependencies() {
    let deps = dependencies("protocol");
    for dep in &deps {
        assert!(
            !dep.starts_with("agent-") && !dep.starts_with("agent_"),
            "agent-protocol 不得依赖项目内 crate，发现 '{dep}'"
        );
    }
}
```

- [ ] **Step 2: 运行测试**

```bash
cargo test -p agent-protocol --test boundaries
```

Expected: 两条都 PASS。

- [ ] **Step 3: 验证测试真的会失败**

临时在 `crates/protocol/Cargo.toml` 的 `[dependencies]` 里加一行 `agent-core = { path = "../core" }`，重跑：

```bash
cargo test -p agent-protocol --test boundaries
```

Expected: `protocol_has_no_project_dependencies` FAIL。**确认后把它删掉。**

- [ ] **Step 4: Commit**

```bash
git add -A && git commit -m "test: enforce crate boundary rules"
```

---

## Phase A 完成判据

```bash
cargo check --workspace --all-targets
cargo test --workspace
cd crates/desktop && cargo tauri dev
```

- 全 workspace 0 error
- 测试总数 ≥ 拆分前，全绿
- 桌面端功能与拆分前完全一致：发消息、流式输出、意图徽标、计划执行、MCP 工具、记忆召回、人设匹配
- `Get-ChildItem -Recurse -Filter Cargo.lock` 只有一个，在仓库根

Phase B（协议 + daemon 迁移，设计文档 §9 步骤 4–7）在此之后另写计划。
