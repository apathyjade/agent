# shell 后台运行能力 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让 `shell` 工具能非阻塞地启动长期进程，并提供增量读输出、结束进程树、界面可见与手动停止。

**Architecture:** 进程表（`ShellProcesses`）放在 `crates/agent/src/tools/shell_process.rs`，由 api 层构造一份注入 `ToolRegistry` 与 `AppState`；shell 工具通过 `background` 参数走后台分支；读/杀是两个新工具；daemon 通过两个新 RPC 方法把列表与终止暴露给瘦客户端，前端用通用 `rpc()` 调用并可手动停止。

**Tech Stack:** Rust（tokio / rig 0.46 Tool trait / serde）、JSON-RPC（named pipe）、React 19 + Zustand + antd 6。

**Spec:** `docs/superpowers/specs/2026-12-16-shell-background-process-design.md`

## Global Constraints

- 注释、文档用简体中文；标识符、`log::` 消息、错误 Display、IPC/RPC 事件名保持英文。`cargo make docs-check` 会检查。
- 禁止 `unwrap` / `expect`（`crates/desktop/clippy.toml`，CI 以 `-D warnings` 跑 clippy）。
- 只用 `cargo make <task>`，禁止裸 `cargo` / `pnpm` / `npx`。
- 禁止 `git push`；每个任务结束只做本地 `commit`。
- `background` 默认 `false`：前台路径的行为、输出格式、超时语义一律不变。
- 日志单文件上限 10 MB，到顶停写并追加一行 `[输出已达上限，已停止记录]`；不做轮转。
- 后台进程存活由 `shell_kill` / 面板停止 / 会话删除 / daemon 优雅退出决定；关闭桌面窗口不杀。

## Review Focus

1. `background: true` 但 `Shell.procs` 未注入（旁路或测试构造）→ 必须返回明确错误“后台运行未启用”，不能 panic，也不能悄悄退化成前台阻塞。
2. `shell_output` 的 `offset` 大于文件长度、或同一 offset 重复轮询 → 返回空 output、`next_offset` 不变、不报错。
3. `shell_kill` 打在已退出/不存在的 id 上 → 幂等返回 `false`，不能把 `Exited`/`Killed` 改写成别的状态。
4. 日志文件数量 GC 不得删除仍处于 `Running` 的进程的日志。
5. 读取块正好切在多字节 UTF-8 字符中间 → 不 panic、不产生替换字符残留，`next_offset` 回退到字符边界。

---

### Task 0: 建卡与 change 记录

**Files:**
- Create: `openspec/changes/shell-background-process/proposal.md`
- Create: `openspec/changes/shell-background-process/design.md`（链接 spec）
- Create: `openspec/changes/shell-background-process/tasks.md`
- Create: `docs/tasks/items/shell-background-process.md`

- [ ] **Step 1: 建看板卡**（`status: 待办`，`change: shell-background-process`，标题「shell 后台运行与进程管理」），写一段“做什么/为什么”，进度 `0/5`。
- [ ] **Step 2: 建 OpenSpec change**，proposal 写动机与范围（含“命令级权限不做”），tasks 列出 Task 1–5 的标题。
- [ ] **Step 3: 校验并提交**

Run: `cargo make board-check && cargo make flow-check`
Expected: 两项通过。

```bash
git add docs/tasks/items/shell-background-process.md openspec/changes/shell-background-process
git commit -m "docs: card and change for shell background processes"
```

---

### Task 1: `ShellProcesses` 进程表

**Files:**
- Create: `crates/agent/src/tools/shell_process.rs`
- Modify: `crates/agent/src/tools/shell.rs`（把 `ShellKind`、`shell_kind()`、`build_command()` 改为 `pub(crate)`）
- Modify: `crates/agent/src/tools/mod.rs`（`pub mod shell_process;`）
- Test: 同文件 `#[cfg(test)]`

**Interfaces:**
- Produces（后续任务依赖这些名字与类型）:
  - `pub struct ShellProcesses`
  - `ShellProcesses::new(log_dir: PathBuf) -> Self`
  - `ShellProcesses::with_notify(self, notify: Arc<dyn Fn(ProcessEvent) + Send + Sync>) -> Self`
  - `async fn start(&self, command: &str, cwd: Option<PathBuf>, session_id: Option<String>) -> Result<ProcessInfo, ToolExecutionError>`
  - `fn read(&self, id: &str, offset: u64) -> Result<ReadResult, ToolExecutionError>`
  - `fn list(&self) -> Vec<ProcessInfo>`
  - `async fn kill(&self, id: &str) -> bool`、`async fn kill_all(&self)`、`async fn kill_session(&self, session_id: &str)`
  - `pub struct ProcessInfo { id: String, pid: Option<u32>, command: String, cwd: Option<String>, session_id: Option<String>, started_at_ms: u64, status: ProcessStatus, log_path: String }`（`Clone + Debug + Serialize + Deserialize`）
  - `pub enum ProcessStatus { Running, Exited(i32), Killed, Failed(String) }`（`Clone + Debug + Serialize + Deserialize`，`#[serde(tag = "state", content = "value", rename_all = "snake_case")]`：`{"state":"exited","value":0}` / `{"state":"killed"}`）
  - `pub struct ReadResult { output: String, next_offset: u64, status: ProcessStatus }`
  - `pub struct ProcessEvent { id: String, status: ProcessStatus }`

- [ ] **Step 1: 写失败测试**

```rust
#[cfg(windows)]
fn long_running_command() -> &'static str { "ping -n 30 127.0.0.1" }
#[cfg(unix)]
fn long_running_command() -> &'static str { "sleep 30" }

// 测试内允许 expect（被禁的是 desktop crate 的 clippy 规则）。
#[tokio::test]
async fn start_returns_immediately_with_running_status() {
    let procs = ShellProcesses::new(temp_log_dir());
    let info = procs.start(long_running_command(), None, Some("s-1".into())).await.expect("start");
    assert!(info.id.starts_with("bg-"));
    assert!(matches!(info.status, ProcessStatus::Running));
    assert_eq!(info.session_id.as_deref(), Some("s-1"));
    assert!(procs.kill(&info.id).await);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let list = procs.list();
    assert!(matches!(list[0].status, ProcessStatus::Killed));
}

#[tokio::test]
async fn read_is_monotonic_and_does_not_lose_output() {
    // 命令：写两行后退出（Windows "Write-Output a; Write-Output b"，Unix "printf 'a\\nb\\n'"）
    let procs = ShellProcesses::new(temp_log_dir());
    let info = procs.start(short_command(), None, None).await.expect("start");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let first = procs.read(&info.id, 0).expect("read");
    let second = procs.read(&info.id, first.next_offset).expect("read");
    assert!(first.output.contains('a'));
    assert_eq!(second.output, "");
    assert_eq!(second.next_offset, first.next_offset);
    assert!(matches!(second.status, ProcessStatus::Exited(_)));
}

#[tokio::test]
async fn offset_past_end_is_not_an_error() {
    let info = /* 起一个已退出的短命令并等待 500ms */;
    let res = procs.read(&info.id, u64::MAX).expect("超界 offset 不是错误");
    assert_eq!(res.output, "");
    assert_eq!(res.next_offset, std::fs::metadata(&info.log_path).expect("log").len());
}

#[tokio::test]
async fn kill_is_idempotent_for_finished_process() {
    let info = /* 短命令，等待退出 */;
    assert!(!procs.kill(&info.id).await);
    assert!(matches!(procs.list()[0].status, ProcessStatus::Exited(_)));
    assert!(!procs.kill("bg-不存在").await);
}

#[tokio::test]
async fn read_never_splits_a_utf8_char() {
    // 输出 > READ_CHUNK 的中文串；循环 read 直到状态非 Running，拼接结果
    assert!(joined.contains("中文"));
    assert!(!joined.contains('\u{FFFD}'));
}

#[tokio::test]
async fn gc_keeps_running_process_logs() {
    // 先起一个 Running，再塞满 200 个终态日志 → Running 的 log_path 仍存在
    assert!(std::path::Path::new(&running.log_path).exists());
}

#[test]
fn log_cap_stops_appending_and_reports() {
    // 直接调用写日志的内部函数超过 10 MB
    assert!(std::fs::metadata(&path).expect("log").len() <= 10 * 1024 * 1024);
    assert!(std::fs::read_to_string(&path).expect("log").ends_with("[输出已达上限，已停止记录]"));
}

#[tokio::test]
async fn kill_session_only_touches_its_own() {
    // 两个会话各起一个 → kill_session("s-1")
    assert!(matches!(by_session("s-1"), ProcessStatus::Killed));
    assert!(matches!(by_session("s-2"), ProcessStatus::Running));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one shell_process`
Expected: 编译失败（`ShellProcesses` 未定义）。

- [ ] **Step 3: 实现进程表**

要点（不写死的部分由实现者决定）：
- `start`：`build_command(shell_kind(), command)`；`kill_on_drop(false)`、`stdin(null)`、stdout/stderr 都用 `File` 追加写同一个日志文件（`File::try_clone`）；spawn 后拿 `pid`，插入表，spawn 监视任务 `child.wait().await`，退出后**只在状态仍为 `Running` 时**改成 `Exited(code)` 并触发 notify。
- `kill`：先把状态置 `Killed` 并 notify，再 Windows `taskkill /PID <pid> /T /F`、Unix 杀进程组（`setsid` 起，`kill(-pid, SIGKILL)`）；pid 为 `None` 时只改状态返回 `true`。
- `read`：见 Review Focus 2/5；`READ_CHUNK = 256 * 1024`，读到尾部若不是字符边界就向前回退最多 3 字节并把 `next_offset` 同步回退。
- 日志写：每次写入前检查当前长度，超过 `10 * 1024 * 1024` 就停写并保证尾行提示只出现一次。
- 写日志与 `start` 的 stdout 管道需要一层转发任务（`tokio::io::copy` 到受限写入器），因为要限长就不能直接把 `File` 交给子进程。
- `Drop`：尽力杀掉存活进程（不依赖它作为主保障）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cargo make rust-test-one shell_process`
Expected: 全部 PASS。

- [ ] **Step 5: 提交**

```bash
git add crates/agent/src/tools/shell_process.rs crates/agent/src/tools/shell.rs crates/agent/src/tools/mod.rs
git commit -m "feat(agent): add background shell process table"
```

---

### Task 2: 工具层（`background` 参数 + `shell_output` + `shell_kill`）

**Files:**
- Modify: `crates/agent/src/tools/shell.rs`
- Create: `crates/agent/src/tools/shell_control.rs`（`ShellOutput`、`ShellKill` 两个 tool 实现）
- Modify: `crates/agent/src/tools/mod.rs`
- Modify: `crates/agent/src/tools/base.rs`（`category_of` 增两行）
- Modify: `crates/agent/src/tools/registry.rs`
- Test: `shell_control.rs` 与 `registry.rs` 的 `#[cfg(test)]`

**Interfaces:**
- Consumes: Task 1 的 `ShellProcesses` / `ProcessInfo` / `ReadResult`。
- Produces:
  - `pub struct Shell { pub base: Option<PathBuf>, pub procs: Option<Arc<ShellProcesses>>, pub session_id: Option<String> }`（`Shell::default()` 仍可用）
  - `ShellArgs { command: String, cwd: Option<String>, timeout_secs: Option<u64>, background: Option<bool> }`
  - `pub struct ShellOutput`（`NAME = "shell_output"`，`Args { id: Option<String>, offset: Option<u64> }`，`Output = String`）
  - `pub struct ShellKill`（`NAME = "shell_kill"`，`Args { id: String }`，`Output = String`）
  - `ToolRegistry::set_shell_processes(&mut self, procs: Arc<ShellProcesses>)`
  - `ToolRegistry::execute_with_policy_in_session(&self, name: &str, input: Value, allowed: Option<&[String]>, session_id: Option<&str>)`
  - `ToolRegistry::execute_in_workspace_with_session(&self, name, input, allowed, base: Option<&Path>, session_id: Option<&str>)`（原有两个方法保留为不带会话的包装）

- [ ] **Step 1: 写失败测试**

```rust
// shell_control.rs
#[tokio::test]
async fn shell_output_without_id_lists_processes() { /* 空表 → "当前没有后台进程" */ }

#[tokio::test]
async fn shell_output_returns_increment_and_status() { /* 用 Task 1 起进程，断言 next_offset 前进 */ }

#[tokio::test]
async fn shell_kill_unknown_id_reports_not_found() { /* 文本含 id，不是 panic */ }

// registry.rs
#[tokio::test]
async fn background_shell_without_process_table_errors() { /* Shell{procs:None} + background:true → Err，文本含"后台运行未启用" */ }

#[tokio::test]
async fn registry_binds_session_into_shell() { /* execute_in_workspace_with_session(Some("s-9")) 后进程的 session_id == "s-9" */ }

#[test]
fn category_of_puts_shell_controls_in_exec() {
    assert_eq!(category_of("shell_output"), "exec");
    assert_eq!(category_of("shell_kill"), "exec");
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one shell_control`
Expected: 编译失败（`ShellOutput` 未定义）。

- [ ] **Step 3: 实现**

- `shell.rs`：`call` 里 `background == Some(true)` → 取 `self.procs`，`None` 返回 `ToolExecutionError::other("后台运行未启用")`；`Some(procs)` 则 `procs.start(&args.command, 解析后的 cwd, self.session_id.clone())`，返回 `format!("后台进程 id={} pid={}；用 shell_output 查看输出，用 shell_kill 结束", info.id, pid)`。前台分支原样不动。
- `shell_control.rs`：两个 tool 实现，annotations：`shell_output` 只读、`shell_kill` destructive；`procs` 为 `None` 时同样报“后台运行未启用”。
- `base.rs`：`"shell" | "shell_output" | "shell_kill" => "exec"`。
- `registry.rs`：新增 `shell_processes: Option<Arc<ShellProcesses>>` 字段与 `set_shell_processes`；`new()` 注册两个新工具；`bind_entry` 增加 `session_id` 参数，shell 条目改为构造 `Shell { base, procs, session_id }`；`run_entry` 增加 `session_id`，`execute_with_policy_in_session` / `execute_in_workspace_with_session` 把会话透传下去。

- [ ] **Step 4: 跑测试**

Run: `cargo make rust-test`
Expected: PASS（含既有用例，确认前台 shell 行为未变）。

- [ ] **Step 5: 提交**

```bash
git add crates/agent/src/tools
git commit -m "feat(agent): shell background flag with output and kill tools"
```

---

### Task 3: api 装配、RPC 方法、配置迁移与退出清理

**Files:**
- Modify: `crates/api/src/state.rs:157-166`（构造 `ShellProcesses` 并注入 registry + `AppState`）
- Modify: `crates/api/src/tool.rs`（新增两个函数）
- Modify: `crates/api/src/config.rs:546-566`（新增 v4 迁移）
- Modify: `crates/protocol/src/methods.rs`（两个方法常量）
- Modify: `crates/protocol/src/events.rs`（事件名常量 `shell_process_changed`）
- Modify: `crates/server/src/methods/tool.rs`
- Modify: `crates/server/src/dispatch.rs:345-350`（两个分支）
- Modify: `crates/server/src/main.rs:111-114,147-149`（退出前 `kill_all()`）
- Test: `crates/api/src/tool.rs` 内联测试 / `crates/api/src/config.rs` 迁移测试

**Interfaces:**
- Consumes: Task 1/2 的 `ShellProcesses`、`ToolRegistry::set_shell_processes`。
- Produces:
  - `AppState.shell_processes: Arc<ShellProcesses>`
  - `agent_api::tool::list_shell_processes(state: &AppState) -> Result<Vec<ProcessInfo>>`
  - `agent_api::tool::kill_shell_process(state: &AppState, id: String) -> Result<bool>`
  - RPC：`shell.list_processes`（`{}` → 数组）、`shell.kill_process`（`{ id }` → `{ killed: bool }`）
  - 事件：`shell_process_changed`，payload `{ id, status }`

- [ ] **Step 1: 写失败测试**

```rust
#[tokio::test]
async fn config_migration_enables_shell_control_tools() {
    // schema_version = 3 的 AppConfig，enabled_tools 不含 shell_output/shell_kill
    // → migrate 后两者都在名单里，schema_version == 4；已是 4 时再跑一次不变
}

#[tokio::test]
async fn kill_unknown_process_returns_false() { /* kill_shell_process(state, "bg-nope") → Ok(false) */ }
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make rust-test-one config_migration_enables_shell_control_tools`
Expected: FAIL（函数/字段不存在）。

- [ ] **Step 3: 实现**

- `state.rs`：`let shell_processes = Arc::new(ShellProcesses::new(paths.data_dir.join("shell-logs")).with_notify(...))`；notify 里用 `emit_serde(&*events, events::SHELL_PROCESS_CHANGED, None, None, &event)`。构造顺序注意：`events` 先于 registry 可用。
- `tool.rs`：两个函数直接查 `state.shell_processes`，`kill_shell_process` 调用 `kill(id).await`。
- `config.rs`：`migrate_shell_control_tools(&mut self) -> bool`，`schema_version < 4` 时把两个名字补进 `enabled_tools` 并置 4；在 `load` 的迁移链里紧跟 `migrate_builtin_tools_v1` 之后调用并 `save()`。
- `methods.rs`：`pub const SHELL_LIST_PROCESSES: &str = "shell.list_processes";`、`pub const SHELL_KILL_PROCESS: &str = "shell.kill_process";`
- `server/src/methods/tool.rs`：两个 handler，参数用 `required_str(params, "id")`。
- `dispatch.rs`：两个 match 分支。
- `server/src/main.rs`：两个退出路径在 `background.cancel_all()` 旁加 `state.shell_processes.kill_all().await`（按实际持有方式取句柄）。

- [ ] **Step 4: 跑测试**

Run: `cargo make rust-test && cargo make server-test`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add crates/api/src crates/protocol/src crates/server/src
git commit -m "feat(api): expose shell background processes over rpc"
```

---

### Task 4: 前端面板

**Files:**
- Create: `crates/desktop/frontend/src/api/shellProcess.ts`
- Create: `crates/desktop/frontend/src/store/shellProcessSlice.ts`
- Create: `crates/desktop/frontend/src/components/management/ShellProcessPanel.tsx`
- Create: `crates/desktop/frontend/src/components/management/__tests__/ShellProcessPanel.test.tsx`
- Modify: `crates/desktop/frontend/src/store/index.ts`
- Modify: `crates/desktop/frontend/src/components/management/ToolManagerPage.tsx`

**Interfaces:**
- Consumes: RPC `shell.list_processes` / `shell.kill_process`、事件 `shell_process_changed`。前端只走通用 `rpc()`（`src/api/rpc.ts`），不新增 Tauri 命令。
- Produces:
  - `listShellProcesses(): Promise<ShellProcessInfo[]>`、`killShellProcess(id: string): Promise<{ killed: boolean }>`
  - 类型 `ShellProcessInfo { id, pid, command, cwd, session_id, started_at_ms, status: { state: 'running' | 'exited' | 'killed' | 'failed'; value?: number; message?: string }, log_path }`
  - store：`processes`、`loading`、`loadProcesses()`、`killProcess(id)`

- [ ] **Step 1: 写失败测试**

```tsx
it('renders processes and calls kill', async () => {
  mockRpc.mockResolvedValueOnce([{ id: 'bg-1', pid: 42, command: 'pnpm dev', status: { state: 'running' }, started_at_ms: 0, log_path: '', cwd: null, session_id: null }]);
  render(<ShellProcessPanel />);
  expect(await screen.findByText('pnpm dev')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: '结束' }));
  expect(mockRpc).toHaveBeenCalledWith('shell.kill_process', { id: 'bg-1' });
});

it('shows empty state', async () => { /* [] → "当前没有后台进程" */ });
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cargo make ui-test-one ShellProcessPanel`
Expected: FAIL（模块不存在）。

- [ ] **Step 3: 实现**

- `shellProcess.ts`：两个函数包 `rpc(...)`。
- `shellProcessSlice.ts`：照 `runtimeSlice.ts` 的 slice 形状；`loadProcesses` 在面板挂载时调用一次；`listen('shell_process_changed', () => loadProcesses())` 并在卸载时 `unlisten`（参考 `runtimeSlice.ts:167`）。
- `ShellProcessPanel.tsx`：antd `Table`，列：命令（截断）、pid、状态（`running` 绿 / `killed` 灰 / `exited` 灰 / `failed` 红）、启动时间、会话；操作列「结束」按钮仅 `running` 可点；空态 `EmptyState`。
- `ToolManagerPage.tsx`：在工具列表下方加「后台进程」区块挂载面板。

- [ ] **Step 4: 跑测试与类型检查**

Run: `cargo make ui-test-one ShellProcessPanel && cargo make ui-typecheck`
Expected: PASS / 无类型错误。

- [ ] **Step 5: 提交**

```bash
git add crates/desktop/frontend/src
git commit -m "feat(ui): background shell process panel"
```

---

### Task 5: 收尾验证与看板归档

**Files:**
- Modify: `docs/tasks/items/shell-background-process.md`

- [ ] **Step 1: 跑完整门**

Run: `cargo make ci && cargo make docs-check`
Expected: 全绿。

- [ ] **Step 2: 手动验收**

`cargo make tauri-dev`：让 agent 起 `pnpm dev` → 回合正常结束 → 工具管理页看到进程 → 点「结束」→ 端口释放；关窗再开，面板仍能查到（进程未死）。

- [ ] **Step 3: 更新看板卡**：`progress: 5/5`、`status: 待验收`，填 `verified: <commit sha>`。

- [ ] **Step 4: 提交**

```bash
git add docs/tasks/items/shell-background-process.md
git commit -m "chore: mark shell background process task verified"
```
