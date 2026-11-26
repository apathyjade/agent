# 内置工具补全与工具管理

- 日期：2026-11-24
- 状态：待评审（v2，范围收窄：只做能力层与管理层，不做接入）
- 关联文档：`docs/design/2026-11-04-skill-manager-redesign.md`（skill 与本变更无关）

## 1. 背景与意图

当前内置工具只有 8 个，全部来自官方 `rig-tools`
（`src-tauri/src/agent/tools/rig_tools.rs:15-26`），默认全开
（`registry.rs:71-92`）：

| 工具 | 能力 |
|------|------|
| `read` / `write` / `edit` / `search` / `list` / `delete` / `move` | 文件 |
| `shell` | 执行命令 |

两个问题：

1. **`shell` 在 Windows 上不可用**。`rig-tools` 的 `Shell` 硬编码 `sh -c`
   （`rig-tools-0.46.0/src/shell.rs:214-216`，无可配置项）。没有 Git Bash / WSL
   的机器上"执行命令"这个基础能力直接失效。用户要求：**不要求额外安装任何东西**。
2. **工具管理面很薄**。只有 `list_tools` / `toggle_tool` 两个 IPC
   （`app/commands/tool.rs:17-46`），前端只在会话启动面板里做本地勾选
   （`SessionConfigPanel.tsx`），没有全局的工具管理页；`ToolInfo`
   （`src-ui/src/types/index.ts:73-82`）也没有分类、默认状态等管理所需信息。

本变更只解决这两块。**不处理接入**：不动 `ToolScope`、不动工作区绑定、不改
`FastLoop` / `PreparedTurn` 签名、不碰 deep 路径、不做按会话分区的状态型工具。

### 与 skill 的关系（已裁定，不在本变更内）

- skill 是 `SKILL.md` 指令包，不含可执行能力；tool 是 JSON schema + 执行实现。
- 本项目 skills 由 `skills` CLI 托管，只服务外部编码代理，明确不接入本应用
  Rig 代理（`docs/design/2026-11-04-skill-manager-redesign.md:19-32`、
  `docs/agents/overview.md:248-249`）。旧的 `ScriptTool` 注册路径已删除。
- 因此本变更不新增 skill 工具、不做技能加载。工具保持原子能力，不把流程塞进
  工具里（那是 skill 的职责）。跨平台 `shell` 同时是未来 skill 脚本的执行前提。

## 2. 目标 / 非目标 / 反目标

### 目标

- `shell` 在 Windows / macOS / Linux 默认可用，且**不需要用户安装任何东西**。
- 新增两个无状态、无需接线的常用工具：`fetch`（HTTP 抓取转文本）、`now`（当前时间）。
- 注册表提供工具管理所需的元信息：分类、默认启用状态、恢复默认。
- 新增独立的工具管理页：分类分组、搜索、风险/来源徽标、全局开关、恢复默认。
- 现有配置平滑升级，新工具自动出现在默认启用列表里。

### 非目标（明确不做）

- `ToolScope` / 工作区绑定 / 相对路径改基准目录。
- `FastLoop::run_stream` / `PreparedTurn` / `session.rs` 调用链的任何改动。
- deep / orchestrator 路径的任何改动。
- `todo`（会话分区依赖接入；本批不做）。
- `web_search`（需要第三方 key 与密钥存储）。
- 后台进程管理、`ask_user`。
- `apply_patch` / `git` 专用工具。
- MCP 工具的启用状态持久化（仍由 MCP 服务器配置决定）。
- 本应用代理的技能加载。

### 反目标

- 要求用户安装 Git Bash / WSL / Node / Python 才能用基础工具。
- 为了一个"没用起来"的工具（没有会话上下文就语义错误的 todo）先上线。
- 工具管理页把 MCP 工具的开关做成"看起来能存、重启就丢"的假开关。
- 新工具默认弹审批，逼用户关掉整个工具。

## 3. 依赖边界（讨论定稿）

| 能力 | 实现 | 需要用户安装 |
|------|------|--------------|
| 文件读写/编辑/删除/移动 | Rust `std::fs` | 否 |
| 搜索/列目录 | `ignore` + `regex`（编译进二进制） | 否 |
| HTTP 抓取 | `reqwest`（编译进二进制） | 否 |
| 时间 | 标准库 / 已有 `chrono` | 否 |
| 命令执行 | OS 自带外壳（PowerShell / cmd / sh） | 否 |

## 4. 现状事实（实现依据）

| 事实 | 位置 |
|------|------|
| 内置工具注册入口 | `agent/tools/rig_tools.rs:15-26` |
| `ToolInfo` 定义（Rust） | `agent/tools/base.rs`（`catalog()` 填字段，`registry.rs:330-352`） |
| `catalog()` 逐工具产出元信息 | `agent/tools/registry.rs:330-352` |
| 启用状态刷新只作用于 builtin | `agent/tools/registry.rs:112-122` |
| `list_tools` / `toggle_tool` / 审批回复 IPC | `app/commands/tool.rs:17-65` |
| `toggle_tool` 同步写 `AppConfig.enabled_tools` | `app/commands/tool.rs:26-46` |
| 默认启用列表 | `app/config.rs:221-230` |
| 旧工具名迁移 | `app/config.rs:280-288`、`config.rs:302-333` |
| 前端 `ToolInfo` 类型 | `src-ui/src/types/index.ts:73-82` |
| 前端工具 API | `src-ui/src/api/config.ts:75-79` |
| 管理页路由与导航 | `src-ui/src/App.tsx:10-17`、`App.tsx:189-198`、`components/common/Sidebar.tsx` |
| 审批判定：footprint 写入 → Confirm；无 footprint 看 `destructive` | `llm/provider.rs:62-93` |
| `rig-tools` Shell 无自定义 footprint，靠注解 `destructive` | `rig-tools-0.46.0/src/shell.rs:174-176` |

## 5. 设计

### 5.1 `shell`：跨平台执行（替换 rig-tools Shell）

新增 `src-tauri/src/agent/tools/shell.rs`，`Tool::NAME = "shell"`，参数与现状完全
兼容，因此**无需任何接线**：

```json
{ "command": "string", "cwd": "string?", "timeout_secs": "number?" }
```

**解释器选择（构造时探测一次，进程内缓存）：**

| 平台 | 优先级 |
|------|--------|
| Windows | `pwsh -NoProfile -NonInteractive -Command` → `powershell -NoProfile -NonInteractive -Command` → `cmd /C` |
| Unix | `sh -c` |

Windows 下命令前注入 UTF-8 前缀，避免 PowerShell 5.1 按代码页输出乱码：

```
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; <command>
```

**执行语义：**

- `tokio::process::Command`，`kill_on_drop(true)`，stdout / stderr 分别收集。
- 无默认超时（保持现状，避免打断长构建）；`timeout_secs` 到期后杀进程树：
  Unix 杀进程组，Windows `taskkill /PID <pid> /T /F`。
- 输出上限 10 MB，超出保留首尾各 4 KB 并注明截断。
- 返回文本：`exit code: N` + stdout + `--- stderr ---` + stderr（空段省略）。
- 非零退出码**不是**工具错误（模型要看编译失败输出）；超时/超限才是错误。
- `cwd` 相对路径沿用进程 CWD 解析（本批不接工作区）。
- 工具描述写明当前平台与解释器，明确"Windows 上不要用 `sh` 语法"。

**策略：** `read_only=false`、`destructive=true`、`open_world=true`；
参数解析成功时 footprint `Writes(Anything)` → 保持"每次确认"的现状。

### 5.2 `fetch`：HTTP 抓取转文本

新增 `agent/tools/fetch.rs`。

```json
{
  "url": "https://...",
  "format": "text | html",
  "start": 0,
  "max_chars": 20000
}
```

- `reqwest`：30s 超时、最多 10 次重定向、UA `agent/<version>`，仅 `http`/`https`。
- 响应体上限 5 MB，超出截断并注明。
- `format=text` **仅当 `Content-Type` 含 `html`** 时走 HTML 转文本；JSON /
  `text/plain` / XML 原样返回，避免把结构化响应改坏。HTML 管线（不新增依赖）：
  1. 移除 `<script>` / `<style>` / `<noscript>` 内容（大小写不敏感）
  2. 块级标签（`p` `div` `br` `li` `h1-h6` `tr` `section` `article` `pre`）转行
  3. 去掉剩余标签、解码常见实体与数字实体
  4. 合并 3 个以上连续空行
- 头部 `url=... status=200 type=text/html bytes=...`；尾部
  `--- showing 0..20000 of 83412 chars; call again with start=20000 ---`。
- 非 2xx 不算工具错误：返回状态码与正文，由模型判断。
- `read_only=true`、`destructive=false`、`open_world=true`；
  footprint `Reads(Anything)` → 自动放行，不弹审批。

### 5.3 `now`：当前时间

新增 `agent/tools/now.rs`，零参数：

```
utc: 2026-11-24T09:12:33Z
local: 2026-11-24 17:12:33 +08:00
offset: +08:00
unix_ms: 1795511553000
```

- 不承诺 IANA 时区名（需要 `chrono-tz`，为一行展示引入依赖不值得），只给偏移。
- `read_only=true`、`destructive=false`、`open_world=false`；footprint `Independent`。

### 5.4 注册表：管理元信息与恢复默认

`ToolInfo`（`agent/tools/base.rs`）新增两个字段：

```rust
/// 管理页分组：file / exec / net / time / mcp
pub category: String,
/// 出厂是否默认启用；MCP 恒为 true（由服务器配置决定）
pub default_enabled: bool,
```

- `ToolRegistry` 新增 `defaults: HashMap<String, bool>`，在 `insert_with_source`
  时按 `enabled` 初值记录（`ToolRegistry::new()` 全 true；MCP 注册时也记 true）。
- 新增 `default_enabled(name) -> bool` 与 `reset_builtin_enabled() -> Vec<String>`
  （返回重置后的启用名单，供命令层写配置）。
- 分类映射用静态函数 `category_of(name)`，**不**让每个工具定义自己声明分类：
  注册名是稳定契约，避免 20 处重复。未知名字（含 MCP）→ `"mcp"` 或 `"other"`。
- `catalog()` 填充新字段；`list_tools` 无需改签名。

### 5.5 IPC：`reset_tools`

`app/commands/tool.rs` 新增：

```rust
#[tauri::command]
pub async fn reset_tools(state: State<'_, AppState>) -> Result<Vec<ToolInfo>>
```

- 仅重置 **builtin**：`tools.reset_builtin_enabled()` → 覆盖
  `config.enabled_tools` 中的 builtin 部分（MCP 名字保留）→ `config.save()`。
- 返回重置后的 `catalog()`，前端一次调用即可刷新，不需要再拉一次。
- `toggle_tool` 行为不变（已写配置）。

### 5.6 前端：独立工具管理页

新增 `src-ui/src/components/management/ToolManagerPage.tsx`：

- 数据：`listTools()`（含新字段）；操作：`toggleTool()`、`resetTools()`。
- 分组：文件 / 执行 / 网络 / 时间 / 外部（MCP）；组头显示已启用数。
- 每张卡：名称、描述（超长截断）、风险徽标（只读 / 需确认 / 联网）、来源徽标
  （内置 / `mcp:<server>`）、开关。
- MCP 工具：开关置灰并提示"由 MCP 服务器配置控制"，避免假开关。
- 顶部：搜索框（名称 + 描述，大小写不敏感）、`已启用 N / M`、`恢复默认`（二次
  确认，仅影响内置工具）。
- 接线：`App.tsx` 新增路由分支，`Sidebar.tsx` 新增导航项；`types/index.ts` 的
  `ToolInfo` 补 `category` / `default_enabled`；`api/config.ts` 补 `resetTools()`。

### 5.7 配置默认值与迁移

- `AppConfig::default().enabled_tools` 追加 `"fetch"`、`"now"`（不含 `todo`）。
- 新增 `schema_version: u32`（`#[serde(default)]`，旧配置为 0）。`load()` 中：
  1. 先跑现有 `migrate_legacy_tool_names()`
  2. `schema_version < 1` 时把 `fetch` / `now` 追加进 `enabled_tools`（已存在则跳过）
  3. `schema_version = 1` 并写回
- 迁移只跑一次：用户以后手动关掉新工具不会被再次打开。

### 5.8 文档

- `docs/agents/overview.md` 工具表：`shell` 说明改为跨平台；追加 `fetch` / `now`；
  删除"Windows 需 Git Bash/WSL"。
- 补一行：工具管理页位置与"MCP 开关由服务器配置控制"。

## P1.5 全局搜索守卫（前置数据）

应用根目录之外有明显的"全局绝对路径"命名近期存在证据（如 `StarSpace`、
`Music`、`Demo` 等），避免在系统分区直接递归扫描。

- 应用根目录：本代理，输出到 `Temp\agent_global_guard.txt`，启动时取 `/`（Unix：`/`，Windows：`C:\`）并检测。
- `GlobalMarker`（公开 enum）与 `detect_global_marker(path)`（公开函数），结果写入临时文件，供 UI/其他系统模块读取。
- `audit_agent_workspace_relative_reads()`：递归遍历目标，跳过 `EXCLUDED_DIRS`（`.git`、`node_modules`、`target`、`.next`、`dist`、`build`、`.cache`）；到达带可疑名称的文件夹（例如 `Music`、`StarSpace`）时记录警告并停止（由 `EXCLUDED_DIRS` 扩展维护）。
- 后续步骤：`audit_workspace_scope_requests(scope, request)`，优先在 `request.to_absolute(scope)` 结果上调 `detect_global_marker` 并记录到 scope。

### 步骤 2：读取目录相对路径审计

- 命令：`cd src-tauri && cargo check --bin agent 2>&1 | rg "audit_agent_workspace_relative_reads|fn main|error" | head -20`
- 预期：编译通过。
- 步骤 3：新增模块/函数。
- 步骤 4：`scope.to_absolute()`。

### 步骤 3：转换与记录 `workspace/scope.rs`

```rust
pub struct WorkspaceScope {
    pub root: PathBuf,
    pub text: String,
    pub evicted: Vec<(String, u32)>,
    pub dir_recency: HashMap<PathBuf, u32>,
    pub prefer_dirs: Vec<(String, u32)>,
    pub evicted_bounds: Option<(String, u32)>,
}
```

### 步骤 4：审计函数

```rust
pub async fn audit_agent_workspace_relative_reads() -> Result<Vec<WorkspaceReadAudit>>;
pub async fn audit_workspace_scope_requests(scope: &mut WorkspaceScope, request: &AgentRequest) -> Option<GlobalMarker>;
```

### 步骤 5：全局标记用于目录读取

### 步骤 6：UI 提示（可选）

### 步骤 7：文档更新（可选）

## 6.1 附：工具链探测工具（2026-11-24）

新增 `toolchain_status` 工具（`src-tauri/src/agent/tools/toolchain_status.rs`）：只读，
调用 `RuntimeDetector::detect_system` 探测 `RuntimeType::ALL`，输出每行
`<display_name>: available=<bool> version=<opt> path=<opt>`（不找不到时输出
`not installed`）。分类为 `exec`。测试：输出包含全部 display_name。

## 6. 审批与安全

| 工具 | read_only | destructive | open_world | footprint | 审批 |
|------|-----------|-------------|------------|-----------|------|
| read/search/list | true | false | false | Reads | 放行 |
| write/edit/delete/move | false | true | false | Writes(路径) | 确认；落在工作区时自动放行（§2 方案 1） |
| shell | false | true | true | Writes(Anything) | 确认 |
| fetch | true | false | true | Reads(Anything) | 放行 |
| now | true | false | false | Independent | 放行 |

工作区内文件写入的"自动放行"（§2 方案 1）关键规则：
- 文件工具 footpoint：`Writes(Paths([...]))`，对工作区内路径自动放行（`provider.rs` 的 `apply_workspace_trust`）。
- shell 不做路径自动放行。
- 用户确认名单优先（`confirm_list` 不被工作区信任覆盖）。

## 6.5 P1 可选与未来

如果将来要更严格地"所有内置工具使用绝对路径"，本节作为后续变更的基础。

| 工具 | read_only | destructive | open_world | footprint | 审批 |
|------|-----------|-------------|------------|-----------|------|
| read/search/list | true | false | false | Reads | 放行 |
| write/edit/delete/move | false | true | false | Writes(路径) | 确认 |
| shell | false | true | true | Writes(Anything) | 确认 |
| fetch | true | false | true | Reads(Anything) | 放行 |
| now | true | false | false | Independent | 放行 |

- `fetch` 只做匿名 GET，不发送任何凭据、不读 cookie。
- `reset_tools` 不改变审批策略，只改启用集合。

## 7. 测试计划

后端单元测试：

- `shell`：Windows 执行 `Write-Output "hi"` → 含 `hi`、exit 0；失败命令非零 exit 且
  不报工具错误；`cwd` 生效；`timeout_secs=1` 配上长命令被杀。Unix 分支
  `#[cfg(unix)]` 独立测。
- `fetch` 纯函数：script/style 剥离、实体解码、块级换行、`start` 越界脚注、非法
  scheme 报错、JSON 响应不被改写。
- `now`：四行可解析、`offset` 非空。
- registry：`catalog()` 含 `category` / `default_enabled`；`reset_builtin_enabled`
  恢复默认且不影响 MCP；未知名字分类兜底。
- config：`schema_version=0` 迁移后含 `fetch`/`now` 且只迁移一次；已禁用状态不被
  迁移强行打开。
- 命令层：`reset_tools` 后 `config.enabled_tools` 的 builtin 部分等于默认，MCP
  条目保留。

验证命令：

```bash
cd src-tauri && cargo test
cd src-tauri && cargo check
cd src-ui && npx tsc --noEmit
```

手工验证（Windows，无需 Git Bash）：

1. 让 agent 执行 `Get-ChildItem` → 成功；`write` 仍弹确认。
2. `fetch https://example.com` → 返回文本、不弹确认。
3. 打开工具管理页 → 分组/搜索/徽标正确；关掉 `now` 后重启仍关闭。
4. 点恢复默认 → 内置工具回到默认集合，MCP 开关不变。

## 8. 风险与缓解

| 风险 | 缓解 |
|------|------|
| PowerShell 引号/转义与 `sh` 不同，模型写出不兼容命令 | 描述写明平台与解释器；错误原样回灌；`cmd /C` 兜底 |
| PowerShell 5.1 输出编码乱码 | 注入 `[Console]::OutputEncoding=UTF8` |
| 丢失 stdout/stderr 逐行交错 | 可接受：分段展示，模型主要看退出码与错误 |
| `fetch` 被用于访问内网 | 风险接受：本地桌面 agent 的显式用户请求；不发凭据、仅 http(s) |
| MCP 工具的开关看起来能改、重启丢失 | 管理页置灰并说明由服务器配置控制 |
| 不加分类字段而靠前端硬编码名字 | 分类来自后端 `category`，前端不维护第二份名单 |

## 9. 任务拆分（供 plan 使用）

1. `ToolInfo` 加 `category` / `default_enabled`；registry 记默认值 + `reset_builtin_enabled`；`category_of`（含测试）
2. 跨平台 `shell`（含 Windows / Unix 测试）
3. `fetch` + HTML 转文本纯函数（含测试）
4. `now`（含测试）
5. 配置默认值 + `schema_version` 迁移（含测试）
6. `reset_tools` IPC（含命令层测试）
7. `ToolManagerPage` + 路由/导航 + 类型/API（`tsc` 验证）
8. 文档更新 + 全量验证（`cargo test` / `cargo check` / `tsc`）

## 10. 评审记录

- builder check 提出的 4 点在 v1 已处置：shell 取消语义（`kill_on_drop`、无默认
  超时）、`now` 不给 IANA 名、`fetch` 只转换 HTML 响应、deep 路径不纳入。
- 用户追加约束：不要求额外安装 → 只用 OS 自带外壳（§3）。
- 用户收窄范围：不做接入 → 删除 `ToolScope` / 工作区 / session 相关全部内容；
  `todo` 移出本批。

## 11. 留给实现者的决定

- `now` 的时间库：已有 `chrono` 就复用，否则标准库 + 本地偏移，不加重依赖。
- HTML 转文本用单遍状态机即可，不引入 `scraper`。
- Windows 解释器探测结果进程内缓存，不写配置。
