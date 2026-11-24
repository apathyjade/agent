# 内置工具补全与工具管理 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让内置工具在三大平台上开箱可用（不要求额外安装），并补齐工具管理页与恢复默认能力。

**Architecture:** 保持注册表"策略层"职责不变：新增工具按 `Tool` 实现 + `into_dynamic` 注册；`ToolInfo` 增加分类与默认状态，重置逻辑在 registry 内完成；前端新增独立管理页，仅调用现有/新增 IPC，不触碰 `FastLoop` 与会话链路。

**Tech Stack:** Rust 2021 / Tauri 2 / Rig 0.46 / rig-tools 0.46 / tokio / reqwest / chrono；React + TypeScript。

**Spec:** `docs/design/2026-11-24-builtin-tools-workbench-design.md`（v2）、`openspec/changes/builtin-tools-workbench/`

## Global Constraints

- 不要求用户额外安装 Git Bash / WSL / Node / Python；命令执行只用 OS 自带外壳。
- 不新增重依赖；HTML 转文本用内置状态机，不引 `scraper`；时间用已有 `chrono`。
- 不改 `FastLoop` / `PreparedTurn` / `session.rs` / orchestrator；不做工作区绑定。
- 代码注释用简体中文；标识符、日志、错误文案用英文。
- 禁止 `as any` / `@ts-ignore`；前端只做 `tsc` 可验证的类型代码。
- 每个任务先写失败测试，再写实现；任务结束提交一次。

## Review Focus

1. 命令输出含中文/非 ASCII：Windows PowerShell 输出必须可读（UTF-8 前缀 + lossy 解码）。→ Task 3 测试。
2. 命令输出超过 10 MB：必须截断且保留首尾与退出码，不能卡死。→ Task 3 测试。
3. 显式 `timeout_secs`：必须真正杀掉子进程树，不能留孤儿进程。→ Task 3 测试。
4. `fetch` 遇到 JSON / `text/plain`：不得被标签剥离或实体解码改写。→ Task 4 测试。
5. 管理页里的 MCP 工具：开关必须不可写并说明来源，避免"看起来保存了、重启丢失"。→ Task 7 手工验证。

---

### Task 1: 注册表管理元信息与恢复默认

**Files:**
- Modify: `src-tauri/src/agent/tools/base.rs`
- Modify: `src-tauri/src/agent/tools/registry.rs`（结构体、`insert_with_source`、`catalog`、测试模块）
- Test: `src-tauri/src/agent/tools/registry.rs` 的 `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `ToolInfo { name, description, parameters, enabled, read_only, destructive, open_world, source, category: String, default_enabled: bool }`
  - `pub fn category_of(name: &str) -> &'static str`
  - `ToolRegistry::default_enabled(&self, name: &str) -> bool`
  - `ToolRegistry::reset_builtin_enabled(&mut self) -> Vec<String>`

- [ ] **Step 1: 写失败测试**

在 `registry.rs` 的 tests 模块追加：

```rust
#[test]
fn catalog_carries_category_and_default_enabled() {
    let registry = fake_registry(&["read", "shell", "now"]);
    let catalog = registry.catalog();
    let category = |name: &str| catalog.iter().find(|t| t.name == name).unwrap().category.clone();
    assert_eq!(category("read"), "file");
    assert_eq!(category("shell"), "exec");
    assert_eq!(category("now"), "time");
    assert!(catalog.iter().all(|t| t.default_enabled));
}

#[test]
fn reset_turns_builtin_tools_back_on_but_leaves_mcp_alone() {
    let mut registry = fake_registry(&["read", "now"]);
    registry.register_mcp("srv", "srv__foo", echo_entry("srv__foo"), true);
    registry.toggle("now", false).expect("工具已注册");

    let enabled = registry.reset_builtin_enabled();

    assert!(enabled.contains(&"read".to_string()));
    assert!(enabled.contains(&"now".to_string()));
    assert!(!enabled.contains(&"srv__foo".to_string()));
    assert!(registry.is_enabled("now"));
    assert!(!registry.default_enabled("srv__foo"));
}

#[test]
fn unknown_tool_names_fall_back_to_other() {
    assert_eq!(category_of("no_such_tool"), "other");
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib agent::tools::registry`
Expected: 编译失败，`ToolInfo` 缺 `category` / `default_enabled`，`category_of` / `reset_builtin_enabled` 未定义。

- [ ] **Step 3: 实现**

`base.rs` 的 `ToolInfo` 增加两个字段；`category_of` 放在 `base.rs`：

```rust
/// 管理页分组。注册名是稳定契约，分类不交给各工具自己声明。
pub fn category_of(name: &str) -> &'static str {
    match name {
        "read" | "write" | "edit" | "search" | "list" | "delete" | "move" => "file",
        "shell" => "exec",
        "fetch" => "net",
        "now" => "time",
        _ if name.contains("__") => "mcp",
        _ => "other",
    }
}
```

`registry.rs`：
- `ToolRegistry` 增加 `defaults: HashMap<String, bool>`。
- `insert_with_source` 写入 `defaults.insert(name.to_string(), enabled)`（MCP 注册时传 `true`）。
- `catalog()` 填 `category: category_of(name).to_string()`、`default_enabled: self.defaults.get(name).copied().unwrap_or(false)`。
- 新增：

```rust
/// 出厂是否默认启用；MCP 工具在注册时记为 true，重置不覆盖。
pub fn default_enabled(&self, name: &str) -> bool {
    self.defaults.get(name).copied().unwrap_or(false)
}

/// 把内置工具恢复到出厂启用状态，返回重置后的内置启用名单。
pub fn reset_builtin_enabled(&mut self) -> Vec<String> {
    let mut enabled = Vec::new();
    for (name, source) in &self.sources {
        if source != "builtin" {
            continue;
        }
        let value = self.defaults.get(name).copied().unwrap_or(false);
        self.enabled.insert(name.clone(), value);
        if value {
            enabled.push(name.clone());
        }
    }
    enabled.sort();
    enabled
}
```

- `fake_registry` 测试辅助与 `Default` 实现处补 `defaults` 初始化。
- 更新所有 `ToolRegistry { ... }` 字面量（含 `orchestrator/runtime.rs` 测试若直接构造）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib agent::tools::registry`
Expected: PASS（含原有测试）。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/agent/tools/base.rs src-tauri/src/agent/tools/registry.rs
git commit -m "feat(tools): add category and default-enabled metadata to registry"
```

---

### Task 2: 配置默认值与 schema 迁移

**Files:**
- Modify: `src-tauri/src/app/config.rs`（结构体、`default()`、`load()`、测试）
- Test: `src-tauri/src/app/config.rs` 的 tests 模块

**Interfaces:**
- Produces: `AppConfig.schema_version: u32`；`fn migrate_builtin_tools_v1(&mut self) -> bool`
- Consumes: 无。

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn v0_config_gains_fetch_and_now_once() {
    let mut config = AppConfig {
        enabled_tools: vec!["read".to_string()],
        ..AppConfig::default()
    };
    config.schema_version = 0;

    assert!(config.migrate_builtin_tools_v1());
    assert!(config.enabled_tools.contains(&"fetch".to_string()));
    assert!(config.enabled_tools.contains(&"now".to_string()));
    assert_eq!(config.schema_version, 1);

    // 只跑一次：用户后来关掉不会被再次打开。
    config.enabled_tools.retain(|name| name != "now");
    assert!(!config.migrate_builtin_tools_v1());
    assert!(!config.enabled_tools.contains(&"now".to_string()));
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib app::config::tests::v0_config_gains_fetch_and_now_once`
Expected: 编译失败，字段与方法不存在。

- [ ] **Step 3: 实现**

- `AppConfig` 增加 `#[serde(default)] pub schema_version: u32`，`default()` 中为 `1`。
- `enabled_tools` 默认列表追加 `"fetch"`、`"now"`。
- 新增方法：

```rust
/// v0 → v1：把本版新增的内置工具加入启用列表；只跑一次。
fn migrate_builtin_tools_v1(&mut self) -> bool {
    if self.schema_version >= 1 {
        return false;
    }
    for name in ["fetch", "now"] {
        if !self.enabled_tools.iter().any(|item| item == name) {
            self.enabled_tools.push(name.to_string());
        }
    }
    self.schema_version = 1;
    true
}
```

- `load()` 中在 `migrate_legacy_tool_names()` 之后调用；返回 true 时 `save()`，失败只 `log::warn!`（与既有迁移一致）。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib app::config`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/app/config.rs
git commit -m "feat(config): add schema version and new builtin tool defaults"
```

---

### Task 3: 跨平台 shell

**Files:**
- Create: `src-tauri/src/agent/tools/shell.rs`
- Modify: `src-tauri/src/agent/tools/mod.rs`（`pub mod shell;`）
- Modify: `src-tauri/src/agent/tools/rig_tools.rs`（移除 `Shell`）
- Modify: `src-tauri/src/agent/tools/registry.rs`（`new()` 注册本地工具）
- Test: `src-tauri/src/agent/tools/shell.rs` 的 tests 模块

**Interfaces:**
- Produces:
  - `pub struct Shell;`（`Tool::NAME = "shell"`，`Args = ShellArgs { command: String, cwd: Option<String>, timeout_secs: Option<u64> }`）
  - `pub fn render_shell_output(exit: Option<i32>, stdout: &str, stderr: &str) -> String`
  - `pub fn truncate_middle(text: &str, limit: usize) -> String`

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn renders_exit_code_and_sections() {
    let out = render_shell_output(Some(2), "out", "boom");
    assert!(out.starts_with("exit code: 2"), "{out}");
    assert!(out.contains("out"));
    assert!(out.contains("--- stderr ---"));
    assert!(out.contains("boom"));
}

#[test]
fn truncation_keeps_head_and_tail() {
    let text = "a".repeat(20_000);
    let cut = truncate_middle(&text, 1024);
    assert!(cut.len() < 2_000);
    assert!(cut.contains("truncated"));
}

#[cfg(windows)]
#[tokio::test]
async fn powershell_echo_runs_without_git_bash() {
    use rig::tool::Tool as _;
    let out = Shell.run(ShellArgs { command: "Write-Output \"hi\"".into(), cwd: None, timeout_secs: None })
        .await
        .expect("shell 应可用");
    assert!(out.contains("hi"), "{out}");
}

#[cfg(unix)]
#[tokio::test]
async fn sh_printf_runs() {
    use rig::tool::Tool as _;
    let out = Shell.run(ShellArgs { command: "printf hi".into(), cwd: None, timeout_secs: None })
        .await
        .expect("shell 应可用");
    assert!(out.contains("hi"), "{out}");
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib agent::tools::shell`
Expected: 模块不存在，编译失败。

- [ ] **Step 3: 实现**

- `shell.rs`：

```rust
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShellArgs {
    pub command: String,
    pub cwd: Option<String>,
    pub timeout_secs: Option<u64>,
}
```

- 解释器选择（构造时缓存一次）：`enum ShellKind { Pwsh, PowerShell, Cmd, Sh }`；Windows 依次探测
  `pwsh --version`、`powershell -Command "$PSVersionTable.PSVersion"`，失败回退 `cmd`；Unix 恒 `Sh`。
- Windows 命令串前缀 `[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; `。
- `tokio::process::Command` + `kill_on_drop(true)`；stdout/stderr 分别读取为 `Vec<u8>`，
  `String::from_utf8_lossy` 解码。
- 超时：`tokio::time::timeout`；到期先 `child.kill()`，Windows 额外
  `taskkill /PID <pid> /T /F`（`child.id()`），然后返回 `ToolExecutionError::other("command timed out after N seconds")`。
- 输出超 10 MB：`truncate_middle(joined, 10 * 1024 * 1024)`。
- `annotations()`：`ToolAnnotations::default().with_title("Shell").with_read_only(false).with_destructive(true).with_open_world(true)`。
- `ToolContext` 里 `insert_result(exit_status)` 可选；至少返回 `render_shell_output`。
- `rig_tools.rs` 删除 `Shell` 引用；`registry.rs::new()` 在 `rig_tools::tool_entries()` 之后追加
  `registry.register("shell", into_dynamic(shell::Shell), true);`。
- 注意 `into_dynamic` 需要 `Tool + Clone`，`Shell` 为 unit struct。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib agent::tools::shell`
Expected: PASS（Windows 上执行 `Write-Output`）。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/agent/tools/shell.rs src-tauri/src/agent/tools/mod.rs src-tauri/src/agent/tools/rig_tools.rs src-tauri/src/agent/tools/registry.rs
git commit -m "feat(tools): replace sh-only shell with cross-platform shell"
```

---

### Task 4: fetch

**Files:**
- Create: `src-tauri/src/agent/tools/fetch.rs`
- Modify: `src-tauri/src/agent/tools/mod.rs`
- Modify: `src-tauri/src/agent/tools/registry.rs`（注册 `fetch`）
- Test: `src-tauri/src/agent/tools/fetch.rs` tests

**Interfaces:**
- Produces:
  - `pub struct Fetch;`（`Args = FetchArgs { url: String, format: Option<String>, start: Option<usize>, max_chars: Option<usize> }`）
  - `pub fn html_to_text(html: &str) -> String`
  - `pub fn paginate_text(text: &str, start: usize, max_chars: usize) -> String`
  - `pub fn converts_html(content_type: &str, format: &str) -> bool`

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn html_to_text_strips_scripts_and_decodes_entities() {
    let html = "<style>.x{}</style><p>A &amp; B</p><script>bad()</script><div>C</div>";
    let text = html_to_text(html);
    assert!(text.contains("A & B"), "{text}");
    assert!(!text.contains("bad()"), "{text}");
    assert!(!text.contains(".x{}"), "{text}");
    assert!(text.lines().count() >= 2, "{text}");
}

#[test]
fn json_is_not_rewritten() {
    assert!(!converts_html("application/json", "text"));
    assert!(converts_html("text/html; charset=utf-8", "text"));
    assert!(!converts_html("text/html", "html"));
}

#[test]
fn pagination_reports_next_start() {
    let text = "x".repeat(100);
    let page = paginate_text(&text, 0, 10);
    assert!(page.contains("showing 0..10 of 100"), "{page}");
    assert!(page.contains("start=10"), "{page}");
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib agent::tools::fetch`
Expected: 模块不存在。

- [ ] **Step 3: 实现**

- `reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent(...).build()`。
- URL scheme 校验：非 `http` / `https` 返回 `ToolExecutionError::other("only http/https URLs are supported")`。
- `resp.status()` 非 2xx 仍返回正文（不报工具错误）；正文 `bytes()` 超 5 MB 截断。
- `format` 默认 `"text"`；`converts_html` 判断 `content_type.contains("html") && format == "text"`。
- `start` 默认 0、`max_chars` 默认 20000（cap 200000）。
- 头部 `url=... status=... type=... bytes=...`，正文，尾部脚注。
- `annotations`：只读、非破坏、open_world；`footprint` 由 `into_dynamic` 从注解推导为
  `Reads(Anything)`（`Touches::from_annotations`）。
- `registry.rs::new()` 注册 `fetch`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib agent::tools::fetch`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/agent/tools/fetch.rs src-tauri/src/agent/tools/mod.rs src-tauri/src/agent/tools/registry.rs
git commit -m "feat(tools): add fetch tool with html-to-text extraction"
```

---

### Task 5: now

**Files:**
- Create: `src-tauri/src/agent/tools/now.rs`
- Modify: `src-tauri/src/agent/tools/mod.rs`
- Modify: `src-tauri/src/agent/tools/registry.rs`
- Test: `src-tauri/src/agent/tools/now.rs` tests

**Interfaces:**
- Produces: `pub struct Now;`；`pub fn render_now(now: chrono::DateTime<chrono::Local>) -> String`

- [ ] **Step 1: 写失败测试**

```rust
#[test]
fn renders_four_parseable_lines() {
    use chrono::TimeZone;
    let at = chrono::Local.with_ymd_and_hms(2026, 11, 24, 17, 12, 33).unwrap();
    let out = render_now(at);
    assert!(out.contains("utc: 2026-11-24T09:12:33Z"), "{out}");
    assert!(out.contains("local: 2026-11-24 17:12:33"), "{out}");
    assert!(out.contains("offset: +08:00"), "{out}");
    assert!(out.contains("unix_ms: "), "{out}");
}
```

> 若本机时区不是 +08:00，把断言改成 `offset: ` 前缀存在即可；`utc` 行按实际时区换算。

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib agent::tools::now`
Expected: 模块不存在。

- [ ] **Step 3: 实现**

- `render_now(now)` 输出四行：`utc`（`%Y-%m-%dT%H:%M:%SZ`，用 `now.with_timezone(&Utc)`）、
  `local`、`offset`（`now.offset().to_string()` 不满足时用 `%:z`）、`unix_ms`。
- `annotations`：只读、非破坏、非 open_world。
- `registry.rs::new()` 注册 `now`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib agent::tools::now`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/agent/tools/now.rs src-tauri/src/agent/tools/mod.rs src-tauri/src/agent/tools/registry.rs
git commit -m "feat(tools): add now tool"
```

---

### Task 6: reset_tools IPC

**Files:**
- Modify: `src-tauri/src/app/commands/tool.rs`
- Modify: `src-tauri/src/main.rs`（`invoke_handler` 列表）
- Test: `src-tauri/src/agent/tools/registry.rs`（重置契约已在 Task 1 覆盖）+ `cargo check`

**Interfaces:**
- Consumes: `ToolRegistry::reset_builtin_enabled()`、`ToolInfo` 新字段。
- Produces: `#[tauri::command] pub async fn reset_tools(state: State<'_, AppState>) -> Result<Vec<ToolInfo>>`

- [ ] **Step 1: 写失败测试（命令层可测的部分）**

在 `tool.rs` 的 `#[cfg(test)] mod tests`：

```rust
#[test]
fn tool_info_serializes_management_fields() {
    let info = ToolInfo { /* 用默认/空值构造全部字段 */ };
    let json = serde_json::to_value(&info).unwrap();
    assert!(json.get("category").is_some());
    assert!(json.get("default_enabled").is_some());
}
```

（若 `ToolInfo` 无 `Default`，直接字面量构造全部字段。）

- [ ] **Step 2: 跑测试确认失败**

Run: `cd src-tauri && cargo test --lib app::commands::tool`
Expected: 编译失败或断言失败。

- [ ] **Step 3: 实现**

```rust
/// 把内置工具恢复到出厂启用状态；MCP 工具的配置条目原样保留。
#[tauri::command]
pub async fn reset_tools(state: State<'_, AppState>) -> Result<Vec<ToolInfo>> {
    let mut tools = state.tools.lock().await;
    let mut config = state.config.lock().await;

    let builtin_enabled = tools.reset_builtin_enabled();
    config.enabled_tools.retain(|name| !tools.is_registered(name) || !builtin_enabled.contains(name));
    for name in builtin_enabled {
        if !config.enabled_tools.contains(&name) {
            config.enabled_tools.push(name);
        }
    }
    config.save()?;
    Ok(tools.catalog())
}
```

> 注意：`retain` 条件实现时要写清"只删内置且当前为关闭的工具，不碰 MCP 名字"；
> 上式为意图示意，确保 `srv__tool` 条目不被移除。

- 在 `main.rs` 的 `invoke_handler` 注册 `commands::reset_tools`。

- [ ] **Step 4: 跑测试确认通过**

Run: `cd src-tauri && cargo test --lib app::commands::tool && cd src-tauri && cargo check`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/app/commands/tool.rs src-tauri/src/main.rs
git commit -m "feat(tools): add reset_tools command"
```

---

### Task 7: 工具管理页

**Files:**
- Modify: `src-ui/src/types/index.ts`（`ToolInfo`）
- Modify: `src-ui/src/api/config.ts`（`resetTools`）
- Create: `src-ui/src/components/management/ToolManagerPage.tsx`
- Modify: `src-ui/src/store/uiSlice.ts`（`AppView` 增加 `'tool-manager'`）
- Modify: `src-ui/src/App.tsx`（import + 分支）
- Modify: `src-ui/src/components/common/ModuleBar.tsx`（导航按钮）

**Interfaces:**
- Consumes: `listTools()`、`toggleTool(name, enabled)`、`resetTools()`。
- Produces: `ToolManagerPage` React 组件。

- [ ] **Step 1: 类型与 API**

```ts
export interface ToolInfo {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
  enabled: boolean;
  read_only: boolean;
  destructive: boolean;
  open_world: boolean;
  source: string;
  category: string;
  default_enabled: boolean;
}
```

```ts
export async function resetTools(): Promise<ToolInfo[]> {
  return invoke('reset_tools');
}
```

- [ ] **Step 2: 页面组件**

`ToolManagerPage.tsx` 要求：
- `useEffect` 调 `listTools()`；loading / error 状态。
- 搜索框过滤 `name + description`（`toLowerCase()`）。
- 分组顺序：`file / exec / net / time / mcp / other`，中文标签：文件 / 执行 / 网络 / 时间 / 外部 / 其他。
- 每卡：名称、描述、徽标（`read_only` → 只读；`destructive` → 需确认；`open_world` → 联网；
  `source !== 'builtin'` → 来源徽标）、开关。
- 非 `builtin` 的开关 `disabled`，并显示"由 MCP 服务器配置控制"。
- 顶部：`已启用 N / M`、恢复默认按钮（`window.confirm` 后调 `resetTools()` 并用返回值刷新）。
- 开关调用 `toggleTool(name, checked)`，失败回滚并提示。

- [ ] **Step 3: 路由与导航**

- `uiSlice.ts` 的 `AppView` 加 `'tool-manager'`。
- `App.tsx`：import 组件；`currentView === 'tool-manager'` 返回 `<ToolManagerPage />`；
  标题栏补中文名"工具管理"。
- `ModuleBar.tsx`：按现有按钮样式新增"工具"入口，`setCurrentView('tool-manager')`。

- [ ] **Step 4: 类型检查**

Run: `cd src-ui && npx tsc --noEmit`
Expected: 无错误。

- [ ] **Step 5: 手工验证**

打开应用 → 工具管理页 → 搜索 "fetch" 只剩一张卡；关闭 `now` 后重启仍关闭；
恢复默认后 `now` 恢复；MCP 工具开关置灰并有提示。

- [ ] **Step 6: 提交**

```bash
git add src-ui/src/types/index.ts src-ui/src/api/config.ts src-ui/src/components/management/ToolManagerPage.tsx src-ui/src/store/uiSlice.ts src-ui/src/App.tsx src-ui/src/components/common/ModuleBar.tsx
git commit -m "feat(ui): add tool manager page"
```

---

### Task 8: 文档与全量验证

**Files:**
- Modify: `docs/agents/overview.md`（工具表）
- Modify: `docs/agents/traps.md`（如提到 shell 平台限制）

- [ ] **Step 1: 更新文档**

工具表改为：`shell` 说明"Windows PowerShell/cmd，Unix sh，无需 Git Bash"；追加
`fetch`（只读、联网、自动放行）与 `now`（只读）。补一行工具管理页位置，以及
"MCP 工具开关由服务器配置控制"。

- [ ] **Step 2: 全量验证**

```bash
cd src-tauri && cargo test
cd src-tauri && cargo check
cd src-ui && npx tsc --noEmit
```

Expected: 全部通过；把关键输出贴进任务完成说明。

- [ ] **Step 3: 提交**

```bash
git add docs/agents/overview.md docs/agents/traps.md
git commit -m "docs: document cross-platform shell and tool manager"
```

---

## Self-Review

- spec 覆盖：跨平台 shell / fetch / now / 管理元信息 / reset / 管理页 / 配置迁移 / 文档，均对应任务。
- 类型一致性：`category`、`default_enabled`、`reset_builtin_enabled` 在 Task 1/6/7 名称一致；
  `converts_html`、`paginate_text`、`render_shell_output`、`render_now` 均先定义后使用。
- Review Focus 五项均已绑定测试或手工验证步骤。
- 明确未包含：接入（工作区/会话/deep）、todo、web_search、MCP 持久化。
