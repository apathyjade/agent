# 收尾：清理 daemon 拆分遗留

## 目标

让 `cargo make rust-verify`（fmt + clippy + test）成为可信的绿门，并修复拆分过程中丢失的入口。

## 范围

| 项 | 内容 |
|---|---|
| CLI 接线 | `main.rs` 用 `Cli::parse()`：有子命令走 `app::run`，无子命令启动窗口。恢复 `agent toolchain` |
| clippy | `crates/core/src/util.rs:45` 的 `len() >= 1` 改 `!is_empty()`；另修复 41 条 workspace 告警（`agent-api` 21 条、`agent-engine` 7 条、`agent-llm` 3 条、`agent-features` 1 条、desktop lib/bin 8 条） |
| warning | `crates/agent/src/tools/shell.rs` 的 `ShellKind::Sh` 在 Windows 上未构造，加 `cfg_attr(windows, allow(dead_code))` |
| fmt | 全仓库 `cargo fmt` 一次（独立提交，纯机械）。此前 120+ 文件从未格式化，`rust-fmt` 任务一直失败 |
| 文档 | `overview.md` 补 CLI 入口；设计文档记录非 Windows 支持待独立 change |

## 不做

- **非 Windows 命名管道替代**（Unix domain socket）：需要改 `agent-client`/`agent-server` 传输层，本机无法验证，独立 change。
- **CLI 走 daemon rpc**：`agent toolchain` 仍直连数据库/工具链目录，与 daemon 共享数据属已知限制；CLI 是短命令，暂不改架构。

## 验证

1. `cargo make rust-fmt`（`cargo fmt --check`）通过
2. `cargo make rust-clippy`（`-D warnings`）通过
3. `cargo test --workspace --all-targets` 全绿
4. `cd src-ui && npx tsc --noEmit` 通过
5. 手动：`cargo run -p agent -- toolchain status` 输出正常

## 执行记录

全部门槛已通过：

- `cargo fmt --check` → 0 diff
- `cargo clippy --workspace --all-targets -- -D warnings` → `Finished`（含测试目标）
- `cargo test --workspace --all-targets` → 全绿（desktop 138、api 99、其余略）
- `npx tsc --noEmit` → exit 0
- `cargo run -p agent -- toolchain status` → 列出 10 个运行时，4 个可用，exit 0

### 前端门（补齐）

- `npx vitest run` → 22 文件 / 121 用例全绿。此前 `plan.test.ts`、`intent.test.ts` 共 12 条
  仍在断言 B3 之前的 `invoke('cancel_plan', { planId })` 形态，已改为
  `invoke('rpc', { method: 'intent_plan.cancel_plan', params: { plan_id } })`。
- `cargo make ui-build` → `built in 8.72s`。
- **`ui-lint` / `ui-format` 从不可用补齐为可用**：这两个脚本原先调用 `eslint` / `prettier`，
  但两者从未声明为依赖（无 `package.json` 条目、无 lockfile、无 `node_modules`），因此
  `cargo make ui-verify` 必挂。本轮按用户决定补齐依赖：
  `pnpm add -D eslint@^8.57 @typescript-eslint/{parser,eslint-plugin}@^7.18
  eslint-plugin-react@^7.35 eslint-plugin-react-hooks@^4.6 prettier@^3.3`，
  并新增 `src-ui/.prettierrc`（`singleQuote` / `printWidth: 100` / `trailingComma: all`）。
  依赖落地后暴露 8 个真实 lint error，已逐条修复：
  - `HealthCenter.tsx`：`'\U0001F40D'` 等 JS 不支持的 `\U` 转义改 `'\u{1F40D}'`
  - `MemoryManagerPage.tsx` / `ToolManagerPage.tsx`：JSX 文本内裸 `"` 改 `&quot;`
  - `main.tsx`：空 `catch {}` 补注释
  - `runtimeSlice.ts`：`try { return await x } catch (e) { throw e }` 简化为直接返回
  结果：`eslint` 0 error / 70 warning（`no-explicit-any`、`no-console` 等既有告警）；
  `prettier --check src/` 全通过（格式化 96 个文件）；`vitest run` 22 文件 / 121 用例全绿；
  `cargo make ui-verify` 通过。

### 偏差

- clippy 实际是 43 条告警，不止 `util.rs` 一条。按 crate 分批修：能自动修的用
  `cargo clippy --fix`（`agent-api` 17 处 `let_unit_value` / `needless_borrow`），
  其余手工改（`search.rs` 删递归未用参数、`router.rs` 索引循环改 `iter_mut`、
  `persona` 排序改 `sort_by_key(Reverse)`、3 处 `too_many_arguments` 加 allow 等）。
- 桌面 `clippy.toml` 的 `disallowed-methods` 会作用到宏展开：`serde_json::json!`、
  `tauri::generate_context!` 内部使用 `unwrap`/`expect`。对应函数加
  `#[allow(clippy::disallowed_methods)]` 并注明原因；两个集成测试文件加文件级 allow。
- `search.rs` 的 `walk_tree` 删掉仅用于递归透传的 `root` 参数，5 处调用点同步调整。
