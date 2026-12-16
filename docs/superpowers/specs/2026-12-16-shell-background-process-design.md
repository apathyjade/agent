# shell 后台运行能力设计

日期：2026-12-16
范围：`crates/agent`（shell 工具）· `crates/protocol` · `crates/api` · `crates/server` · `crates/desktop`（IPC）· `crates/desktop/frontend`

## 1. 意图

现在的 `shell` 工具是纯阻塞式的：spawn 之后 `wait_with_output` 一路等到进程退出，默认 300 秒超时，超时用 `taskkill /T /F` 结束整个进程树。这适合一次性命令，但**把“起服务”这条路堵死了**——`pnpm dev`、`cargo run`、本地 mock server 这类长期进程一启动就把整个回合卡到超时，然后被杀掉，服务也就没了。

用户要有能力：让 agent 非阻塞地启动一个长期运行的命令，回合继续往下走；需要时读它的输出；不需要时把它关掉（agent 自己关，或用户在界面上手动关）。

命令级权限拦截（按命令文本判定风险、给 `rm -rf` 之类单独设规则）这次**明确不做**，只保留现状：工具级 allow/ask/deny + shell 的绝对路径工作区审计。

## 2. 目标 / 非目标

**目标**

1. `shell` 新增 `background` 参数，`true` 时立即返回进程句柄（id + pid），不等待、不占超时预算。
2. 后台进程的输出可增量读取（按字节偏移），进程退出后仍可读到剩余输出与退出码。
3. 后台进程可被结束——工具侧 `shell_kill`、界面侧手动停止，两者走同一条终止路径（结束整棵进程树）。
4. 后台进程在界面可见：列出命令、pid、状态、启动时间、所属会话，可手动停止。

**非目标（这次不做）**

- 命令级权限/风险规则（`rm -rf`、`git push` 等按命令内容判定）。
- 交互式 stdin / PTY（后台进程 stdin 固定为 null）。
- 后台进程跨 daemon 重启存活（不做持久化守护）。
- 输出实时推送到 UI 做流式 tail（面板只在启动/退出/结束事件后刷新列表；输出由 agent 按需读取）。

**反目标（做得再“完整”也算失败）**

- 现有 `shell` 同步语义发生任何变化（默认 `background = false`，非后台路径一行不改）。
- 后台进程泄漏：daemon 退出后仍留孤儿进程占着端口。
- 为了后台能力引入新的运行时依赖或第二套命令执行器（必须复用现有 `build_command` 的解释器探测与 `taskkill /T /F` 语义）。

## 3. 约束

- 分层：`agent-engine → runtime → core`；`api → agent-engine`；`desktop → client(protocol)`；`server → api`。进程表放在 `crates/agent`（`tools/shell_process.rs`），api 持有句柄并通过 RPC 暴露，不新增跨层反向依赖。
- `crates/desktop/clippy.toml` 禁 `unwrap`/`expect`；注释必须简体中文，IPC 命令上方必须有 `///`。
- 只能用 `cargo make <task>` 跑构建与测试。
- 这是跨 crate 变更，走 OpenSpec（`openspec/changes/shell-background-process/`）+ `docs/tasks/items/` 看板卡。

## 4. 备选方案

### A. 扩展 `shell` + 两个配套工具（已选）

```
shell { command: "pnpm dev", background: true }         → "后台进程 id=bg-3f2a pid=24188"
shell_output { id: "bg-3f2a", offset?: 0 }              → 新产生的输出 + next_offset + 状态
shell_kill { id: "bg-3f2a" }                            → 结束整棵进程树
```

- `shell` 保持单一职责，后台只是一个开关；读输出与终止各有独立 schema，模型不易串参数。
- 代价：工具清单多两个名字（`shell_output`、`shell_kill`），需要在工具管理页多两个开关、agent 权限规则里可单独设 `deny`。

### B. 单个 `shell_bg` + `action` 分流

```
shell_bg { action: "start" | "output" | "kill" | "list", command?, id?, offset? }
```

- 只多一个工具名，`list` 顺带解决。
- 代价：字段全可选，语义靠 `action` 组合，模型容易漏字段或把 `start`/`output` 的参数混传；一个工具承担四种职责，权限也无法按动作粒度设规则。

### C. 靠命令自身后台化（`&` / `Start-Process`）

不引入新工具，让模型自己写后台命令。拿不到 pid、关不掉、输出丢失、进程可能随 shell 退出而死。**不可行，放弃。**

**选择 A**：用户确认。B 的“少一个工具名”抵不上它的误用成本；C 不解决“可观测 + 可关闭”。

## 5. 已定设计

### 5.1 进程表（`crates/agent/src/tools/shell_process.rs`，新文件）

```rust
pub struct ShellProcesses { /* Mutex<HashMap<String, BackgroundProcess>>, log_dir, notify */ }

pub struct ProcessInfo {
    pub id: String,            // bg-xxxxxxxx
    pub pid: Option<u32>,
    pub command: String,
    pub cwd: Option<String>,
    pub session_id: Option<String>,
    pub started_at_ms: u64,
    pub status: ProcessStatus,
    pub log_path: String,
}

pub enum ProcessStatus { Running, Exited(i32), Killed, Failed(String) }
```

方法：

| 方法 | 行为 |
|------|------|
| `start(command, cwd, session_id)` | 复用 `build_command(shell_kind(), command)`；**`kill_on_drop(false)`**、`stdin(null)`；stdout/stderr 同时写日志文件；立即返回 `ProcessInfo`；spawn 一个监视任务 `child.wait()` 在退出后更新状态并触发 notify |
| `read(id, offset)` | 打开日志文件，从 `offset` 读最多 256 KB，返回 `{ output, next_offset, status }`；进程不存在返回错误 |
| `kill(id)` | Windows `taskkill /PID <pid> /T /F`；Unix 对进程组 `kill(-pid, SIGKILL)`（spawn 时 `setsid`）；**先把状态置为 `Killed`** 再杀，监视任务返回后不覆盖已终态 |
| `list()` | 按 `started_at_ms` 倒序返回全部进程 |
| `kill_all()` | 杀掉全部存活进程；在 daemon 的**优雅退出路径显式调用**（`run_stdio` / `run_pipe` 返回前，与 `background.cancel_all()` 并列），不只依赖 `Drop` |
| `kill_session(session_id)` | 会话删除时清理**精确匹配**该 `session_id` 的后台进程；子代理起的服务归属子会话，删父会话不动 |
| `Drop` | 兜底杀掉残留进程（仅覆盖优雅卸载；`taskkill /F` 杀 daemon 时不执行，故不作为主保障） |

日志落盘到 `<app data>/shell-logs/<id>.log`（不写进工作区，避免污染仓库）。单文件 **10 MB 上限**：到顶后停止追加，并在尾部写一行 `[输出已达上限，已停止记录]`——这样 `offset` 始终单调有效，不做轮转，避免 `next_offset` 失效。启动新进程时按文件数上限（200）清理最旧的日志。

**窗口关闭不影响后台进程**：桌面端是瘦客户端，关窗只是断开连接；后台进程的生死只由 `shell_kill` / 面板停止 / 会话删除 / daemon 退出决定。

### 5.2 工具

- `Shell` 结构体加 `procs: Option<Arc<ShellProcesses>>`；`ShellArgs` 加 `background: Option<bool>`（`#[serde(default)]`）。
  - `background == Some(true)` 且 `procs` 为 `None` → 报错“后台运行未启用”。
  - 返回文本：`后台进程 id=bg-xxxx pid=NNNN；用 shell_output 查看输出，用 shell_kill 结束`。
- 新工具 `shell_output`（`ShellOutput`）：`{ id: Option<String>, offset: Option<u64> }`；
  - `id` 缺省 → 返回进程列表（等价 `list`）；
  - 有 `id` → 返回该 id 的增量输出、`next_offset` 与状态；annotations `read_only(true)`。
- 新工具 `shell_kill`（`ShellKill`）：`{ id: String }` → `bool`；annotations `destructive(true)`。
- 三者都在 `ToolRegistry::new()` 注册、默认启用；`shell_output`/`shell_kill` 不进 `tool_aliases()`。

### 5.3 会话归属

`ToolContext` 不携带会话，不能用它；`ToolRegistry` 是全局单例，也不能挂会话字段。归属分两条路：

1. **Rig 主路径**：`tool_runtime_with_policy*(…, session_id)` 已经有 `session_id`，新增 `bind_shell_entry(entry, base, session_id)` 把 `Shell { base, procs, session_id }` 绑好再交给 Rig。
2. **三条旁路**（deep / 工作流 / MCP 桥接）：`execute_with_policy` 与 `execute_in_workspace` 各增加一个可选 `session_id: Option<&str>` 参数（旧签名保留为不带会话的包装，不破坏既有调用点），三条旁路各自传入自己拿得到的会话；拿不到的落到 `None`，`kill_session` 不会误伤。

### 5.4 权限

- 后台启动与前台完全同一条路径：`decide()` 按工具名判定，`shell` 在 confirm 名单里时照旧弹审批，**不额外加门**（用户已确认）。
- `shell_output` / `shell_kill` 默认 allow；agent 定义可用现有 `permissions` 对 `shell_kill` 单独设 `deny`/`ask`，无需新机制。
- 现有 shell 审批“无超时”的行为不动。

### 5.5 老用户的工具可见性

`AppConfig.enabled_tools` 是持久化的，`apply_builtin_enabled` 会关掉所有不在名单里的内置工具，新注册的工具对老用户默认是关的——那就会出现“能起后台进程但没有工具读/关”的死角。按既有先例（`migrate_builtin_tools_v1` 为 `fetch`/`now` 做过同样的事）加一次 **`schema_version` 迁移（当前是 3 → 4）**，把 `shell_output` / `shell_kill` 写进老配置的启用名单。新装用户无需迁移（直接按出厂默认启用）。

### 5.5 协议层（`crates/protocol` / `crates/api` / `crates/server`）

新增两个 JSON-RPC 方法 + 一个事件：

| 名称 | 签名 |
|------|------|
| `shell.list_processes` | `{}` → `Vec<ShellProcessInfo>`（serde 序列化的 `ProcessInfo`） |
| `shell.kill_process` | `{ id: String }` → `{ killed: bool }` |
| 事件 `shell_process_changed` | `{ id, status }`，在 start/exit/kill 时发出，前端收到即重新拉列表 |

- `crates/api/src/tool.rs` 增加 `list_shell_processes` / `kill_shell_process`，`AppState` 持有 `Arc<ShellProcesses>`（在 `state.rs` 构造 `ToolRegistry` 处创建并注入）。
- `crates/server/src/rpc/tool.rs` + `dispatch.rs` 注册方法；notify 回调在 api 侧接到 `EventSink`，用 `emit_serde` 发 `shell_process_changed`。

### 5.6 桌面与前端

- **不需要新的 Tauri IPC 命令**：前端有通用入口 `rpc(method, params)`（`crates/desktop/frontend/src/api/rpc.ts`），直接调 `shell.list_processes` / `shell.kill_process`；daemon 事件由现有 event pump 转成前端可 `listen` 的事件。
- 前端：
  - `src/api/shellProcess.ts` 两个调用封装；
  - `src/store/shellProcessSlice.ts`：`processes`、`loadProcesses()`、`killProcess(id)`；
  - `src/components/management/ShellProcessPanel.tsx`：表格（命令 / pid / 状态 / 启动时间 / 会话）+「结束」按钮 + 空态「当前没有后台进程」，挂在 **`ToolManagerPage`** 新增的「后台进程」区块；
  - 监听 `shell_process_changed` → 重新拉列表。

> 面板挂在工具管理页是我的决定（后台进程是工具能力的一部分，且该页已有工具开关，不需要新导航入口）。如果希望它常驻在 `ExecutionStatusBar` 旁边，改挂载点即可，不改接口。

### 5.7 调用流程图

```
模型: shell{command:"pnpm dev", background:true}
  → Shell::call → ShellProcesses::start
      ├─ spawn(child) → 日志文件 → 返回 id/pid
      └─ 监视任务 child.wait() ──退出──→ 更新状态 + notify → EventSink 发 shell_process_changed
  → 工具立即返回，回合继续

模型: shell_output{id} → 读日志增量 → { output, next_offset, status }
模型: shell_kill{id}   → taskkill /T /F → 状态更新 + notify
用户: 面板「结束」→ IPC → RPC → 同一个 kill
```

## 6. 验收

1. `shell{background:true}` 起一个长驻命令后工具**立即**返回且回合不阻塞（Win/Mac 各一条测试）。
2. `shell_output` 两次调用拿到的输出不重复、不丢失（`next_offset` 单调）；单文件超 10 MB 后停止追加且 `offset` 语义不变。
3. `shell_kill` 后进程树全部消失（Unix 用进程组、Windows 用 `taskkill /T /F`），状态为 `Killed`，监视任务不覆盖终态。
4. daemon 优雅退出路径（`run_stdio` / `run_pipe` 返回前）杀掉全部后台进程；`Drop` 兜底另有单测；端到端验证一条（起服务 → 停 daemon → 端口释放）。
5. 老配置经 v2 迁移后 `shell_output` / `shell_kill` 为启用状态（api/config 迁移测试）。
6. RPC 两个方法有 api 层测试；前端面板至少一条 vitest（渲染列表 + 点击结束调用封装）。
7. 手动验证：`cargo make tauri-dev` 里让 agent 起 `pnpm dev` → 回合正常结束 → 面板可见 → 点「结束」→ 端口释放；关窗再开，进程仍在且面板能查到。

## 7. 留给 builder

- `ProcessInfo` 的 serde 字段命名、协议层具体 struct 名与方法参数类型（`methods.rs` 风格）。
- 日志读取的缓冲大小与截断提示文案（沿用 `truncate_middle` 风格）。
- 面板的具体排版、时间格式化、以及是否需要「查看输出」抽屉（可先只做停止按钮）。
- Unix `setsid` 是否需要引入 `libc`/`nix` 依赖，或复用 `std::os::unix::process::CommandExt::pre_exec`。
