# 常见陷阱

## Rig AI 框架

- **Rig 版本兼容**：项目当前使用 `rig = "0.46"`。0.37 → 0.45 是破坏性升级：`ToolDyn` / `CompletionClient` / `StreamingChat` / `ToolError` 均已移除，provider 改为「客户端 → model → `AgentBuilder`」；0.45 → 0.46 的 breaking change 集中在上游 CLI/TUI、plugin/ECS 与 memory API，本项目用到的 `AgentBuilder` / `DynamicTool` / `Message` / extractor 签名未变。迁移细节见 `docs/design/2026-10-29-rig-0.45-migration.md`
- **Provider 非 feature-gated**：Rig 0.46 中所有 provider 内置在 rig-core 中，**没有** `openai`/`anthropic` 等 feature flag。`features = ["openai", "anthropic"]` 会导致构建失败——正确方式：`rig = "0.46"`
- **schemars 版本匹配**：`extract_structured<T>()` 要求 T 实现 `schemars::JsonSchema`。Rig 内部使用 `schemars v1.2.x`，项目中需使用相同版本，否则 trait bound 不满足（错误："trait `schemars::JsonSchema` is not satisfied"）
- **客户端构造不再返回 Result**：`OpenAI::new(key)` / `Anthropic::new(key)` 现在是直接返回客户端；只有 `from_env()` 返回 `Result`。真正的错误边界在 `AgentRunner` 执行时
- **工具来自 `rig-tools`**：内置工具（`read` / `write` / `edit` / `search` / `list` / `shell` / `delete` / `move`）直接使用官方 `rig-tools` crate，不再手写 `impl Tool`；注册表只做启用状态、别名、审批与 MCP 包装。策略注解与 `footprint` 由 rig-tools 自带，`agent/tools/convert.rs` 负责转成 `DynamicTool`
- **流式工具事件**：`stream_with_tools()` 产出 `ToolCall` / `ToolResult`，`agent/fast_loop.rs` 转成 `StreamEvent` 推给前端；流结束只发一次 `Done`，错误走 `Error` 事件，不再把 `FinalResponse` 文本重复追加
- **记忆语义搜索依赖 OpenAI API**：`MemoryManager` 的语义搜索需要 OpenAI API key（`OPENAI_API_KEY` 环境变量或 config 中第一个 OpenAI 模型的 key）。无 key 时自动降级到关键词 LIKE 搜索
- **工具失败标志在 `ToolResult.is_error`**：Rig 0.46 的 `ToolResult` 用 `is_error: bool` 标记失败，`content` 里放失败原因。项目在 `agent/fast_loop.rs` 转成 `ToolResultInfo` 时必须透传该字段——丢失它会导致工具失败被当作成功上报给前端。用字符串前缀（如 `"Tool execution error:"`）判断失败是不可靠的：全仓没有代码产生该前缀，判定分支是死代码

## 字符串与编码

- **禁止按字节切片字符串**：`&s[..s.len().min(n)]` 按**字节**截断，切口落在多字节字符（中文 3 字节/字）中间会 panic（`byte index N is not a char boundary`）。本应用的模型输出经常是中文，所有「截取预览」场景必须用 `core::util::truncate_chars(s, n)`（按字符计数，不切半个字符）。另注意 `s.len()` 是字节数而非字符数。
- **源码 UTF-8 无 BOM**：用 PowerShell 写 `.rs` 文件时用 `UTF8Encoding($false)`，否则 BOM 会污染源码。仓库 `core.autocrlf=true` 且无 `.gitattributes`，工作区为 CRLF、仓库内为 LF。

## 项目配置

- **CSP 限制**：`connect-src` 白名单在 `crates/desktop/tauri.conf.json` 中——新增 provider 或修改 base URL 需同步添加
- **`beforeDevCommand` 的 cwd 由配置显式给出**：现在写成 `{ "script": "npm run dev", "cwd": "../../src-ui" }`，不再依赖 `dirs.frontend` 推断。改回字符串形式会退回「在 `crates/desktop` 下执行」的旧行为，vite 起不来且报错指向 npm
- **双 Cargo.lock**：`crates/desktop/Cargo.lock` 已提交，而根目录 `.gitignore` 有 `Cargo.lock` 条目。在仓库根执行 `cargo` 命令会生成过时的根 `Cargo.lock`。workspace 建立后统一只保留根锁（见构建文档）

## 消息流

- **`stream_chunk` 事件监听时机**：必须在调用 `send_message_stream` 之前完成监听——前端在 `api/tauri.ts` 中处理此逻辑
- **上下文窗口裁剪**：Agent 循环根据模型的 `context_window` 配置裁剪消息历史（保留 system 消息 + 最近消息）

## MCP

- **启动时自动连接**：MCP 服务器启动时自动连接，连接失败仅打日志不阻塞应用启动
- **工具确认模式**：每个 MCP 工具可配置 `auto_allow` / `confirm_once` / `deny`
- **调试手段**：通过 `get_mcp_server_logs` 获取服务器 stderr 日志排查连接问题

## 工具系统

- **静态注册**：内置工具硬编码在 `ToolRegistry::new()` 中；MCP 工具在连接时批量注册、断开时注销。技能不参与工具注册
- **技能只服务外部代理**：技能管理页不做本应用的工具注册，只调用外部 `skills` CLI 安装/移除 SKILL.md 指令包；清单来自 `skills list --json`，前端不自己解析目录
- **测试覆盖**：测试文件在 `crates/desktop/tests/` 下（calculator、toolchain\*、project_detector、llm）

## 运行时管理

- **初次检测较慢**：`RuntimeManager` 首次 `detect_all()` 需要遍历系统 PATH 和常见安装目录
- **版本切换机制**：通过版本别名（alias）实现活动版本切换，而非修改系统 PATH
- **PATH 冲突**：同一运行时可能存在多个版本在 PATH 中，用 `detect_path_conflicts` 检测

## 记忆系统

- **种子记忆**：首次启动自动填充 17 条内置记忆。已是"已填充"状态后不再重复填充
- **检索机制**（语义优先）：有 OpenAI API key 时使用 Rig `EmbeddingModel` 进行余弦相似度语义搜索；降级到 SQLite 关键词 LIKE
- **向量索引重建**：应用启动时 `MemoryManager` 从 SQLite 批量重建内存向量索引，首次 `retrieve_relevant()` 调用触发
- **上下文注入**：每次发送消息时自动检索相关记忆，注入为 `<remembered_context>` system message
- **API key 获取**：`MemoryManager` 从 config 中第一个 OpenAI 模型的 api_key 获取；其次尝试 `OPENAI_API_KEY` 环境变量

## 构建环境

- **C 依赖 D8050（MSVC 14.44）**：cc-rs 在 debug 构建下会给 C 源文件加 `-Z7`；本机 MSVC 14.44.35207 在「cl.exe 由 Rust 进程通过 `CreateProcess` 启动 + `-Z7`」时报
  `cl : Command line error D8050 : cannot execute '...c1.dll': failed to get command line into debug records`，
  `aws-lc-sys` / `stacker` / `libsqlite3-sys` / `bzip2-sys` 从零编译都会失败（同样的命令行由 cmd.exe 启动则正常）。
  规避方式已写入根 `Cargo.toml`：`[profile.dev.package."*"] debug = false`（`test` 同理），依赖不带 debuginfo，workspace 自身 crate 不受影响。
  升级/降级 MSVC 后可尝试删除该配置验证问题是否消失。
- **低完整性标签（Low IL）导致 WebView2 启动失败**：在受限沙箱 shell 里构建时，产物会继承 `Mandatory Label\Low Mandatory Level`。
  此时运行 `target/debug/agent.exe` 会 panic 在 `Failed to setup app: ... failed to create webview`，
  错误码随状态变化：`0x80070005`（拒绝访问）/ `0x800700AA`（资源在使用中）/ `0x8000FFFF`（灾难性故障），
  且 WER 里可见 `msedgewebview2.exe` 以 `msedge_elf.dll` / `0x80000003` 崩溃 —— 子进程继承 Low IL，无法写入 Medium IL 的用户数据目录。
  判定与修复：
  - `icacls target\debug\agent.exe` 若显示 `Mandatory Label\Low Mandatory Level` 即命中；把**同一字节**复制到新目录（无显式 IL 即 Medium）后能正常起窗口即可确认。
  - 提权改标签不可行（提高 IL 需要 `SeRelabelPrivilege`，`icacls /setintegritylevel Medium` 会报拒绝访问）。
  - 修复：删掉 `target/` 后在**普通终端**（非沙箱）重建，新产物继承 Medium IL。
  - 结论：**构建与 WebView2 冒烟都应在普通终端执行**；沙箱里出的产物不要直接当验收依据。
