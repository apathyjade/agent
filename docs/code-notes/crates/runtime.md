# 代码说明：runtime

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/runtime/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod project_env;`

> 运行时能力层：工具链检测/安装与应用级项目环境探测。
> 只依赖 `agent-core`；与 `agent-llm` 并列，二者互不依赖。

## `crates/runtime/src/project_env/detector.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 项目探测器：扫描项目目录中的运行时版本需求。

### 原 L11 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 绑定到运行时版本管理的项目。

### 原 L24 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 项目中的单条运行时需求。

### 原 L28 · 行注释
关联代码：`pub version_spec: String,`

> ">=18"、"3.12.x"、"stable"、"20.18.3"

### 原 L29 · 行注释
关联代码：`pub source_file: String,`

> ".nvmrc"、"go.mod"、".runtime-version"

### 原 L33 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 扫描项目目录的结果。

### 原 L42 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 同步项目运行时版本的结果。

### 原 L51 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单条同步动作。

### 原 L55 · 行注释
关联代码：`pub action: String,`

> "install"、"switch"、"already_matched"、"skipped"

### 原 L61 · 行注释
关联代码：`#[derive(Debug, Deserialize)]`

> ── .runtime-version YAML 结构 ──

### 原 L70 · 文档注释
关联代码：`pub struct ProjectDetector;`

> 从项目配置文件中检测运行时版本需求。
> 扫描 `.runtime-version`（权威来源）、`.nvmrc`、`.python-version`、
> `go.mod`、`package.json`（engines.node）与 `Cargo.toml`。

### 原 L76 · 文档注释
关联代码：`pub async fn scan(path: &Path) -> Result<ProjectScanResult> {`

> 扫描目录中的所有版本配置文件。
> 优先级从高到低：`.runtime-version`，其次是各独立配置文件
> （`.nvmrc`、`.python-version`、`go.mod`、`package.json`、`Cargo.toml`）。
> 找到 `.runtime-version` 时会跳过其余检查（它是权威来源）。
> 该函数只读取本地文件，不访问网络。

### 原 L87 · 行注释
关联代码：`let runtime_version_path = path.join(".runtime-version");`

> 1. 先检查权威的 .runtime-version

### 原 L106 · 行注释
关联代码：`let nvmrc_path = path.join(".nvmrc");`

> 2. 检查独立配置文件（按优先级排序）
> .nvmrc

### 原 L120 · 行注释
关联代码：`let python_version_path = path.join(".python-version");`

> .python-version

### 原 L133 · 行注释
关联代码：`let go_mod_path = path.join("go.mod");`

> go.mod

### 原 L146 · 行注释
关联代码：`let package_json_path = path.join("package.json");`

> package.json 的 engines.node 字段

### 原 L159 · 行注释
关联代码：`if Self::has_cargo_toml(path) {`

> Cargo.toml（意味着需要 Rust）

### 原 L177 · 文档注释
关联代码：`fn parse_runtime_version(path: &Path) -> Option<Vec<ProjectRuntimeRequirement>> {`

> 解析 .runtime-version YAML 文件。
> 结构：
> ```yaml
> version: 1
> runtimes:
>   node: "20.18.3"
>   python: "3.12.x"
>   go: "1.22.4"

### 原 L206 · 文档注释
关联代码：`fn parse_nvmrc(path: &Path) -> Option<String> {`

> 读取 .nvmrc，返回版本规格。

### 原 L217 · 文档注释
关联代码：`fn parse_python_version(path: &Path) -> Option<String> {`

> 读取 .python-version 文件。

### 原 L228 · 文档注释
关联代码：`fn parse_go_mod(path: &Path) -> Option<String> {`

> 解析 go.mod 中的 `go X.Y` 指令。

### 原 L231 · 行注释
关联代码：`let re = regex::Regex::new(r"(?m)^go\s+(\d+\.\d+(?:\.\d+)?)").ok()?;`

> 在行首查找 "go X.Y"

### 原 L237 · 文档注释
关联代码：`fn parse_package_json_engines(path: &Path) -> Option<String> {`

> 读取 package.json 中的 engines.node。

### 原 L246 · 文档注释
关联代码：`fn has_cargo_toml(path: &Path) -> bool {`

> 检查 Cargo.toml 是否存在。

### 原 L251 · 文档注释
关联代码：`fn project_name_from_path(path: &Path) -> String {`

> 从路径中提取项目名（目录名）。

## `crates/runtime/src/project_env/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod detector;`

> 项目环境：绑定项目所需的运行时版本。
> 位于运行时引擎之上的项目级封装。它扫描项目文件中的运行时需求，并把
> 绑定关系持久化到应用数据库。底层工具链引擎位于
> `crate::toolchain`。

## `crates/runtime/src/project_env/service.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 项目运行时绑定服务。
> 扫描项目文件中的运行时需求，持久化绑定关系并应用它们。这是独立工具链
> 引擎之上的项目级封装。

### 原 L20 · 文档注释
关联代码：`pub async fn list(db: &Arc<Mutex<Database>>) -> Result<Vec<BoundProject>> {`

> 列出已绑定项目，并解码其运行时需求。

### 原 L27 · 文档注释
关联代码：`pub async fn bind(db: &Arc<Mutex<Database>>, path: &str) -> Result<BoundProject> {`

> 扫描目录并将其持久化为绑定项目。

### 原 L35 · 行注释
关联代码：`let scan = ProjectDetector::scan(&project_path).await?;`

> 先扫描再取锁，避免慢速文件系统阻塞其它数据库使用者。

### 原 L61 · 文档注释
关联代码：`pub async fn remove(db: &Arc<Mutex<Database>>, id: &str) -> Result<()> {`

> 删除一个绑定项目。

### 原 L67 · 文档注释
关联代码：`pub async fn sync(`

> 应用项目的运行时需求。
> 对每条需求：解析版本规格、切换到目标版本；若本地未安装则先安装。结果会
> 逐条上报，便于调用方展示部分成功。该过程可能访问网络（安装/解析）并阻塞
> 直到所有需求处理完毕。

### 原 L126 · 行注释
关联代码：`match services`

> 目标版本未安装：先安装再重试

### 原 L174 · 文档注释
关联代码：`fn skipped(requirement: &ProjectRuntimeRequirement, current: String, target: String) -> SyncAction {`

> 构造一条“跳过”的同步动作。

### 原 L185 · 文档注释
关联代码：`fn bound_project_from_model(model: BoundProjectModel) -> BoundProject {`

> 把数据库模型转换为 `BoundProject`。

### 原 L199 · 文档注释
关联代码：`pub fn decode_requirements(raw: Option<&str>) -> Vec<ProjectRuntimeRequirement> {`

> 解码数据库中存储的需求 JSON；内容缺失或非法时返回空列表。

## `crates/runtime/src/toolchain/alias.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 别名管理：运行时的具名版本别名。

### 原 L10 · 文档注释
关联代码：`pub struct AliasManager {`

> 管理具名版本别名（例如 "default" → "20.18.3"）。
> 目前主要维护每个运行时的默认版本。

### 原 L17 · 文档注释
关联代码：`pub fn new() -> Self {`

> 创建一个空的别名管理器。

### 原 L22 · 文档注释
关联代码：`pub fn with_defaults(defaults: HashMap<RuntimeType, String>) -> Self {`

> 创建别名管理器，并预填已持久化的默认版本。

### 原 L29 · 文档注释
关联代码：`pub async fn get_default(&self, rt: &RuntimeType) -> Option<String> {`

> 获取某个运行时的默认版本（没有则返回 `None`）。

### 原 L35 · 文档注释
关联代码：`pub async fn set_default(&self, rt: &RuntimeType, version: String) {`

> 设置某个运行时的默认版本。

### 原 L41 · 文档注释
关联代码：`pub async fn resolve_alias(&self, rt: &RuntimeType, alias: &str) -> Option<String> {`

> 把具名别名解析为版本字符串。
> 目前支持 "default" → 读取默认版本。

### 原 L47 · 行注释
关联代码：`let defaults = self.defaults.lock().await;`

> 检查该别名是否以具名别名形式存储

### 原 L54 · 文档注释
关联代码：`pub async fn list_defaults(&self) -> HashMap<RuntimeType, String> {`

> 列出所有已配置的默认版本。

### 原 L59 · 文档注释
关联代码：`pub async fn clear_default(&self, rt: &RuntimeType) {`

> 清除某个运行时的默认版本。

## `crates/runtime/src/toolchain/detector.rs`

### 原 L1 · 模块文档
关联代码：`use std::process::Stdio;`

> 运行时探测器。
> 通过以下方式检测已安装的运行时：
>   1. 用 `where`（Windows）/ `which`（Unix）检查 PATH
>   2. 运行 `<command> --version` 验证并捕获版本号

### 原 L11 · 文档注释
关联代码：`pub struct RuntimeDetector;`

> 基于系统 PATH 检测运行时。

### 原 L21 · 文档注释
关联代码：`pub fn new() -> Self {`

> 创建探测器。

### 原 L26 · 文档注释
关联代码：`pub async fn detect_system(&self, rt: &RuntimeType) -> Option<RuntimeInfo> {`

> 检测系统 PATH 中已安装的运行时。
> 只做本地命令探测，不访问网络；找不到或命令无法正常响应时返回 `None`。

### 原 L30 · 行注释
关联代码：`for cmd in rt.commands() {`

> 依次尝试每个命令变体（例如先 "python3" 再 "python"）

### 原 L39 · 文档注释
关联代码：`async fn try_command(&self, rt: &RuntimeType, cmd: &str) -> Option<RuntimeInfo> {`

> 尝试某个具体命令，找到且可用时返回 `Some`。

### 原 L41 · 行注释
关联代码：`let exec_path = self.resolve_path(cmd).await?;`

> 1. 先解析可执行文件路径

### 原 L44 · 行注释
关联代码：`let args = rt.version_args();`

> 2. 运行版本检查

### 原 L66 · 文档注释
关联代码：`async fn resolve_path(&self, cmd: &str) -> Option<String> {`

> 用 `where`（Windows）或 `which`（Unix）解析命令的完整路径。

### 原 L95 · 文档注释
关联代码：`async fn get_version_with_args(&self, cmd: &str, args: &[&str]) -> Option<String> {`

> 运行 `<command> <version_args>` 获取版本字符串。

### 原 L106 · 行注释
关联代码：`let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();`

> 某些运行时会向 stderr 输出版本（例如某些环境下的 node --version）

### 原 L117 · 行注释
关联代码：`let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();`

> 回退到 stderr

### 原 L128 · 行注释
关联代码：`pub async fn detect_path_conflicts(&self, rt: &RuntimeType) -> Vec<PathConflict> {`

> ── PATH 冲突检测 ──

### 原 L130 · 文档注释
关联代码：`pub async fn detect_path_conflicts(&self, rt: &RuntimeType) -> Vec<PathConflict> {`

> 检测某个运行时的所有 PATH 冲突。
> 返回该运行时各命令在 PATH 中找到的全部可执行文件。

### 原 L148 · 行注释
关联代码：`all_exes[0].is_active = true;`

> 判断哪个是“生效”的（PATH 中第一个）

### 原 L158 · 文档注释
关联代码：`async fn resolve_all_paths(&self, cmd: &str) -> Vec<String> {`

> 解析某个命令的所有路径（不只第一个）。

### 原 L183 · 文档注释
关联代码：`async fn get_version_for_exe(&self, exe_path: &str, rt: &RuntimeType) -> Option<String> {`

> 获取指定可执行文件路径的版本字符串。

## `crates/runtime/src/toolchain/http_client.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::OnceLock;`

> 运行时下载用的 HTTP 客户端。
> 提供一个全局单例 HTTP 客户端，会遵循代理设置。应用启动时用配置的代理
> 地址初始化一次。

### 原 L14 · 文档注释
关联代码：`pub fn init_http_client(proxy_url: Option<&str>) {`

> 用可选的代理设置初始化全局 HTTP 客户端。
> 应在应用启动时调用一次；重复调用不会覆盖已初始化的客户端。

### 原 L33 · 文档注释
关联代码：`pub fn get_http_client() -> &'static reqwest::Client {`

> 获取全局 HTTP 客户端；未初始化时用默认配置懒加载。

### 原 L49 · 文档注释
关联代码：`pub async fn download_bytes<F: Fn(u64, u64) + Send + 'static>(`

> 从 URL 下载字节，并上报下载进度。
> `on_progress` 接收 `(已下载字节, 总字节)`；服务器未提供 `Content-Length`
> 时不会触发回调。这是网络操作，会阻塞直到下载完成。

### 原 L87 · 文档注释
关联代码：`pub async fn download_bytes_simple(url: &str) -> Result<Vec<u8>> {`

> 从 URL 下载字节（不报告进度）。

## `crates/runtime/src/toolchain/installer.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 运行时安装器。
> 按版本安装运行时，版本存放于 `{install_dir}/{rt}/{version}/`，并通过
> 清单文件 `.manifest.json` 记录当前生效版本。

### 原 L20 · 文档注释
关联代码：`pub struct RuntimeInstaller {`

> 负责下载、解压并登记运行时版本的安装器。

### 原 L26 · 文档注释
关联代码：`pub fn new(install_dir: PathBuf) -> Self {`

> 用指定的运行时根目录创建安装器。

### 原 L31 · 文档注释
关联代码：`pub fn set_runtimes_dir(&mut self, new_dir: PathBuf) {`

> 更新运行时根目录（不会移动已安装的文件）。

### 原 L36 · 文档注释
关联代码：`pub async fn install(`

> 安装运行时的指定版本。
> `version` 为 `None` 时按各运行时约定安装 "latest"。下载与解压是异步
> 网络操作，进度通过 `on_progress` 回调同步推送；安装失败时会自动清理
> 未完成的版本目录。

### 原 L45 · 行注释
关联代码：`_install_dir: PathBuf,`

> caller passes the current dir

### 原 L100 · 行注释
关联代码：`let version_str = version.clone().unwrap_or_else(|| "latest".to_string());`

> 决定要安装的版本

### 原 L103 · 行注释
关联代码：`let dl_info = info_fn(&version_str).ok_or_else(|| {`

> 获取下载信息（支持 "latest" 或具体版本）

### 原 L114 · 行注释
关联代码：`let mut _cleanup = CleanupGuard::new(ver_dir.clone());`

> 守卫：失败时清理未完成的安装目录

### 原 L129 · 行注释
关联代码：`if ver_dir.exists() {`

> 清空版本目录并重新创建

### 原 L135 · 行注释
关联代码：`if let Some(subdir) = dl_info.extract_subdir {`

> 解压

### 原 L146 · 行注释
关联代码：`#[cfg(not(target_os = "windows"))]`

> 设置可执行权限

### 原 L157 · 行注释
关联代码：`let manifest_path = rt_dir.join(".manifest.json");`

> 更新清单：把该版本设为生效版本并加入版本列表

### 原 L181 · 行注释
关联代码：`_cleanup.disarm();`

> 解除清理守卫：安装成功

### 原 L184 · 行注释
关联代码：`Ok(RuntimeInfo {`

> 通过简单检测返回更新后的 RuntimeInfo

### 原 L213 · 行注释
关联代码：`let rustup_check = tokio::process::Command::new("rustup")`

> 检查 rustup 是否可用

### 原 L229 · 行注释
关联代码：`let install_result = tokio::process::Command::new("rustup")`

> 安装请求的工具链

### 原 L245 · 行注释
关联代码：`let _ = tokio::process::Command::new("rustup")`

> 设为默认工具链

### 原 L284 · 行注释
关联代码：`Err(agent_core::error::AppError::InvalidInput(`

> rustup 不可用

### 原 L377 · 行注释
关联代码：`Err(agent_core::error::AppError::InvalidInput(`

> Ruby 难以作为便携二进制安装，
> 建议使用 rbenv、RVM 或系统包管理器。

### 原 L385 · 行注释
关联代码：`pub fn available_versions(rt: &RuntimeType) -> Vec<AvailableVersion> {`

> ── 可下载版本 ──

### 原 L387 · 文档注释
关联代码：`pub fn available_versions(rt: &RuntimeType) -> Vec<AvailableVersion> {`

> 返回某个运行时可直接下载的版本列表。
> 注意：这里返回的是**离线静态清单**，不访问网络；实时版本请使用
> `sources` 中的版本源。Docker 通过独立安装程序安装，因此返回空列表。

### 原 L400 · 行注释
关联代码：`Docker => vec![],`

> Docker 通过安装程序下载

### 原 L406 · 行注释
关联代码：`fn node_versions() -> Vec<AvailableVersion> {`

> 下面 9 个函数结构相似，但每个运行时的下载地址模板、默认版本与资产命名
> 规则都不同（例如 Java 每个大版本对应不同仓库，Ruby 使用源码包，Rust 由
> rustup 管理没有下载地址）。因此保留为独立函数，而不是强行合并成一张表：
> 一旦某个运行时的 URL 规则变化，只需修改对应函数，避免表格驱动带来的隐式
> 假设。平台相关部分统一委托给 `platform` 模块。

### 原 L415 · 行注释
关联代码：`["22.14.0", "20.18.3", "18.20.7"]`

> 已知的 LTS 版本

### 原 L493 · 行注释
关联代码：`vec![`

> Rust 由 rustup 管理 —— 没有直接下载地址
> 返回 rustup 可安装的工具链名称

### 原 L525 · 行注释
关联代码：`let os = platform::java_platform_os();`

> 来自 Adoptium 的 JDK 版本

### 原 L529 · 行注释
关联代码：`vec![`

> 已知 JDK 版本及其下载地址

### 原 L605 · 行注释
关联代码：`struct RuntimeDownloadInfo {`

> ── 下载描述符 ──

### 原 L607 · 文档注释
关联代码：`struct RuntimeDownloadInfo {`

> 单个版本的下载描述信息。

### 原 L609 · 文档注释
关联代码：`url: String,`

> 下载地址（随平台变化）。

### 原 L611 · 文档注释
关联代码：`version: String,`

> 实际安装的版本号（"latest" 已解析为具体版本）。

### 原 L613 · 文档注释
关联代码：`ext: &'static str,`

> 压缩包扩展名。

### 原 L615 · 文档注释
关联代码：`extract_subdir: Option<String>,`

> 解压后需要重命名的子目录（部分归档会多包一层）。

### 原 L617 · 文档注释
关联代码：`#[cfg_attr(target_os = "windows", allow(dead_code))]`

> 仅 Unix 下读取，用于给解压出的二进制加可执行权限。

### 原 L716 · 行注释
关联代码：`let major = v.split('.').next().unwrap_or("21");`

> 解析大版本号以选择正确的 Adoptium 仓库

### 原 L726 · 行注释
关联代码：`let subdir = format!("jdk-{}", v.replace('+', "%2B"));`

> JDK 归档解压后会得到形如 "jdk-21.0.7+9" 的目录

### 原 L778 · 行注释
关联代码：`fn emit_progress<F: Fn(InstallProgress) + Send + 'static>(`

> ── 辅助函数 ──

### 原 L890 · 文档注释
关联代码：`struct CleanupGuard {`

> 清理守卫：若未解除，在 drop 时删除跟踪的目录。
> 用于 `install_portable` 失败时清理未完成的安装。

## `crates/runtime/src/toolchain/lifecycle.rs`

### 原 L1 · 模块文档
关联代码：`#![allow(dead_code)]`

> 版本生命周期：判断每个版本所处的支持阶段。
> 每个运行时都有已知的支持生命周期。本模块把版本映射到生命周期阶段
> （Latest、LTS、Active、Maintenance、EOL）。

### 原 L6 · 行注释
关联代码：`#![allow(dead_code)]`

> 这些公开 API 由前端通过 IPC 使用。

### 原 L11 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]`

> 运行时版本的生命周期阶段。

### 原 L14 · 文档注释
关联代码：`Latest,`

> 最新稳定版本。

### 原 L16 · 文档注释
关联代码：`Lts { codename: String },`

> 长期支持版本。

### 原 L18 · 文档注释
关联代码：`Active,`

> 活跃支持期（尚未进入 LTS）。用于 Node.js 的奇数大版本。

### 原 L20 · 文档注释
关联代码：`Maintenance { eol_date: Option<String> },`

> 维护期，临近 EOL。

### 原 L22 · 文档注释
关联代码：`Eol { eol_date: String },`

> 已停止支持。

### 原 L27 · 文档注释
关联代码：`pub fn label(&self) -> &'static str {`

> 面向用户的中文标签。

### 原 L38 · 文档注释
关联代码：`pub fn emoji(&self) -> &'static str {`

> 生命周期阶段对应的 emoji。

### 原 L49 · 文档注释
关联代码：`pub fn color_class(&self) -> &'static str {`

> UI 展示用的 CSS 颜色类名。

### 原 L61 · 行注释
关联代码：`const NODE_LTS_CODENAMES: &[(u64, &str, &str)] = &[`

> ── Node.js 生命周期 ──
> Node.js 的 LTS 计划是可预测的：
> - 偶数大版本（18、20、22）会进入 LTS
> - 奇数大版本（19、21、23）只停留在 Current/Active
> - LTS 版本有代号

### 原 L68 · 文档注释
关联代码：`const NODE_LTS_CODENAMES: &[(u64, &str, &str)] = &[`

> Node.js 已知 LTS 代号及其大版本。
> 按“最新 → 最旧”排列，因此第一项被当作最新 LTS 大版本。元组含义为
> `(大版本, 代号, EOL 日期)`。

### 原 L73 · 行注释
关联代码：`(22, "Jod", "2027-04-30"),`

> (大版本, 代号, EOL 日期)

### 原 L83 · 文档注释
关联代码：`const NODE_EOL_MAINTENANCE: &[(u64, &str)] = &[`

> Node.js 进入维护期的 LTS 大版本及其 EOL 日期。
> 元组含义为 `(大版本, 维护期 EOL 日期)`；用于区分“维护期”与“已停止支持”。

### 原 L87 · 行注释
关联代码：`(18, "2025-04-30"),`

> (大版本, 维护期 EOL 日期)

### 原 L93 · 文档注释
关联代码：`pub fn node_lifecycle(version: &str, lts_codename: Option<&str>) -> VersionLifecycle {`

> 根据版本号与 LTS 代号判断 Node.js 生命周期阶段。

### 原 L99 · 行注释
关联代码：`if let Some(codename) = lts_codename {`

> 带代号的 LTS 版本

### 原 L101 · 行注释
关联代码：`if major == latest_lts_major {`

> 判断是否为最新 LTS

### 原 L108 · 行注释
关联代码：`for &(eol_major, eol_date) in NODE_EOL_MAINTENANCE {`

> 检查维护期 / EOL 状态

### 原 L122 · 行注释
关联代码：`if major < latest_lts_major - 2 {`

> 不在维护期表中的旧 LTS（例如 Node 16 Gallium）
> —— 落后最新版超过 2 个大版本时视为 EOL

### 原 L135 · 行注释
关联代码：`if major % 2 == 0 {`

> 没有 LTS 代号：偶数大版本为 Active，奇数大版本为 EOL

### 原 L145 · 行注释
关联代码：`const PYTHON_EOL_DATES: &[(u64, &str)] = &[`

> ── Python 生命周期 ──
> Python 发布节奏：
> - 每个 major.minor 先经历约 18 个月的 bugfix 发布，再进入约 18 个月的安全修复
> - 每个 minor 版本总支持期约 3 年

### 原 L151 · 文档注释
关联代码：`const PYTHON_EOL_DATES: &[(u64, &str)] = &[`

> Python 各 minor 版本的 EOL 日期。
> 元组含义为 `(minor, EOL 日期)`，仅比较版本号的第二段。

### 原 L155 · 行注释
关联代码：`(7, "2023-06-27"),`

> (minor, EOL 日期)

### 原 L165 · 文档注释
关联代码：`const PYTHON_MAINTENANCE_START: &[(u64, &str)] = &[`

> Python 各 minor 版本进入安全维护期的日期。
> 元组含义为 `(minor, 维护期开始日期)`。

### 原 L169 · 行注释
关联代码：`(10, "2025-04-07"),`

> (minor, 维护期开始日期)

### 原 L176 · 文档注释
关联代码：`pub fn python_lifecycle(version: &str) -> VersionLifecycle {`

> 根据版本号判断 Python 生命周期阶段。

### 原 L181 · 行注释
关联代码：`let latest_minor = 13;`

> 当前最新 Python 版本是 3.13

### 原 L187 · 行注释
关联代码：`for &(eol_minor, eol_date) in PYTHON_EOL_DATES {`

> 检查 EOL 状态

### 原 L196 · 行注释
关联代码：`for &(maint_minor, _) in PYTHON_MAINTENANCE_START {`

> 检查维护期状态

### 原 L208 · 行注释
关联代码：`VersionLifecycle::Active`

> 活跃支持期

### 原 L212 · 行注释
关联代码：`const GO_SUPPORTED_MAJORS: &[(u64, u64)] = &[`

> ── Go 生命周期 ──
> Go 发布策略：最近两个大版本仍接收安全更新。
> 截至 2025 年：Go 1.22 与 1.23 受支持，1.21 及更早版本已 EOL。

### 原 L217 · 文档注释
关联代码：`const GO_SUPPORTED_MAJORS: &[(u64, u64)] = &[`

> Go 当前仍受支持的 `(major, minor)` 列表。
> 按“最新 → 最旧”排列，第一项视为最新版本。

### 原 L221 · 行注释
关联代码：`(1, 24),`

> (major, minor) —— 当前受支持

### 原 L227 · 文档注释
关联代码：`const GO_EOL_DATES: &[(u64, u64, &str)] = &[`

> Go 已停止支持版本的 EOL 日期表。
> 元组含义为 `(major, minor, EOL 日期)`。

### 原 L231 · 行注释
关联代码：`(1, 21, "2024-08-13"),`

> (major, minor, EOL 日期)

### 原 L238 · 文档注释
关联代码：`pub fn go_lifecycle(version: &str) -> VersionLifecycle {`

> 根据版本号判断 Go 生命周期阶段。

### 原 L247 · 行注释
关联代码：`let latest = GO_SUPPORTED_MAJORS.first().copied();`

> 最新 Go 版本

### 原 L255 · 行注释
关联代码：`let is_supported = GO_SUPPORTED_MAJORS`

> 是否在受支持列表中

### 原 L260 · 行注释
关联代码：`for &(eol_maj, eol_min, eol_date) in GO_EOL_DATES {`

> 检查是否 EOL

### 原 L270 · 行注释
关联代码：`VersionLifecycle::Active`

> 在支持列表中但不是最新 = 维护 / 活跃

### 原 L273 · 行注释
关联代码：`VersionLifecycle::Eol {`

> 不在支持列表且未显式标记 EOL = 假定已 EOL

### 原 L280 · 行注释
关联代码：`pub fn rust_lifecycle(version: &str) -> VersionLifecycle {`

> ── Rust 生命周期 ──

### 原 L282 · 文档注释
关联代码：`pub fn rust_lifecycle(version: &str) -> VersionLifecycle {`

> 根据版本号判断 Rust 生命周期阶段。

### 原 L294 · 行注释
关联代码：`pub fn java_lifecycle(version: &str) -> VersionLifecycle {`

> ── Java 生命周期 ──

### 原 L296 · 文档注释
关联代码：`pub fn java_lifecycle(version: &str) -> VersionLifecycle {`

> 根据版本号判断 Java 生命周期阶段。

### 原 L308 · 行注释
关联代码：`pub fn deno_lifecycle(_version: &str) -> VersionLifecycle {`

> ── Deno 生命周期 ──

### 原 L310 · 文档注释
关联代码：`pub fn deno_lifecycle(_version: &str) -> VersionLifecycle {`

> Deno 发布节奏很快 —— 所有版本都视为 Active。

### 原 L315 · 行注释
关联代码：`pub fn bun_lifecycle(_version: &str) -> VersionLifecycle {`

> ── Bun 生命周期 ──

### 原 L317 · 文档注释
关联代码：`pub fn bun_lifecycle(_version: &str) -> VersionLifecycle {`

> Bun 发布节奏很快 —— 所有版本都视为 Active。

### 原 L322 · 行注释
关联代码：`pub fn ruby_lifecycle(version: &str) -> VersionLifecycle {`

> ── Ruby 生命周期 ──
> Ruby 发布策略：
> - 每约 12 个月发布新的 major.minor
> - 每个版本约 2 年 bugfix 支持，之后约 1 年安全维护
> - 总生命周期约 3 年

### 原 L329 · 文档注释
关联代码：`pub fn ruby_lifecycle(version: &str) -> VersionLifecycle {`

> 根据版本号判断 Ruby 生命周期阶段。

### 原 L348 · 文档注释
关联代码：`pub fn for_runtime(rt: &RuntimeType, version: &str, lts: Option<&str>) -> VersionLifecycle {`

> 按运行时类型分发到对应的生命周期函数。

### 原 L359 · 行注释
关联代码：`RuntimeType::Docker | RuntimeType::Uv => VersionLifecycle::Active,`

> Docker 与 uv 没有正式的生命周期阶段

## `crates/runtime/src/toolchain/manager_detector.rs`

### 原 L1 · 模块文档
关联代码：`use crate::toolchain::RuntimeType;`

> 外部版本管理器探测：列出可用的管理器及其安装状态。

### 原 L6 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一个外部版本管理器的描述信息。

### 原 L9 · 文档注释
关联代码：`pub id: String,`

> 管理器标识（如 "fnm"、"built-in"）。

### 原 L11 · 文档注释
关联代码：`pub display_name: String,`

> 展示名称。

### 原 L13 · 文档注释
关联代码：`pub runtime_type: RuntimeType,`

> 所属运行时。

### 原 L15 · 文档注释
关联代码：`pub installed: bool,`

> 是否已安装。

### 原 L17 · 文档注释
关联代码：`pub install_path: Option<String>,`

> 安装路径（已安装时）。

### 原 L19 · 文档注释
关联代码：`pub version: Option<String>,`

> 管理器版本号。

### 原 L21 · 文档注释
关联代码：`pub can_install: bool,`

> 是否支持通过该管理器安装版本。

### 原 L23 · 文档注释
关联代码：`pub install_guide: Option<String>,`

> 安装指引（URL 或说明）。

### 原 L25 · 文档注释
关联代码：`pub recommended: bool,`

> 是否为推荐管理器。

### 原 L31 · 文档注释
关联代码：`fn check_command(cmd: &str, args: &[&str]) -> Option<(String, String)> {`

> 检查命令是否存在，并返回 `(路径, 版本号)`。

### 原 L77 · 行注释
关联代码：`if let Some((path, version)) = check_command("fnm", &["--version"]) {`

> fnm

### 原 L106 · 行注释
关联代码：`let nvm_cmd = "nvm";`

> nvm（macOS/Linux）或 nvm-windows

### 原 L152 · 行注释
关联代码：`if let Some((path, version)) = check_command("volta", &["--version"]) {`

> volta

### 原 L187 · 行注释
关联代码：`if let Some((path, version)) = check_command("uv", &["--version"]) {`

> uv

### 原 L216 · 行注释
关联代码：`if let Some((path, version)) = check_command("pyenv", &["--version"]) {`

> pyenv

### 原 L251 · 行注释
关联代码：`if let Some((path, version)) = check_command("rustup", &["--version"]) {`

> rustup

### 原 L286 · 行注释
关联代码：`if let Some((path, version)) = check_command("gvm", &["version"]) {`

> gvm

### 原 L318 · 文档注释
关联代码：`fn builtin_manager(rt: RuntimeType) -> VersionManager {`

> 构造内置管理器的描述项。

### 原 L334 · 文档注释
关联代码：`pub fn detect_managers(rt: &RuntimeType) -> Vec<VersionManager> {`

> 检测某个运行时可用的外部管理器，并附带内置管理器。
> 只做本地命令探测，不访问网络；未安装的管理器也会返回（`installed = false`），
> 供 UI 展示安装指引。

### 原 L350 · 文档注释
关联代码：`pub fn detect_all_managers() -> Vec<VersionManager> {`

> 检测所有运行时的外部管理器。

## `crates/runtime/src/toolchain/manager_executor.rs`

### 原 L1 · 模块文档
关联代码：`use crate::toolchain::RuntimeType;`

> 通过外部版本管理器执行安装、切换与卸载。

### 原 L6 · 文档注释
关联代码：`pub type ManagerResult<T> = std::result::Result<T, String>;`

> 外部管理器操作的结果类型；错误为可直接展示的字符串。

### 原 L9 · 文档注释
关联代码：`fn run_cmd(cmd: &str, args: &[&str]) -> ManagerResult<String> {`

> 执行命令并返回 trim 后的 stdout；失败时返回包含 stderr 的错误。

### 原 L191 · 文档注释
关联代码：`pub fn install_version(manager: &str, rt: &RuntimeType, version: &str) -> ManagerResult<()> {`

> 通过指定外部管理器安装某个运行时的版本。

### 原 L201 · 文档注释
关联代码：`pub fn switch_version(manager: &str, rt: &RuntimeType, version: &str) -> ManagerResult<()> {`

> 通过指定外部管理器切换运行时版本。

### 原 L211 · 文档注释
关联代码：`pub fn uninstall_version(manager: &str, rt: &RuntimeType, version: &str) -> ManagerResult<()> {`

> 通过指定外部管理器卸载运行时版本。

## `crates/runtime/src/toolchain/manager.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::{HashMap, HashSet};`

> 运行时管理器：检测、版本切换与安装的统一入口。

### 原 L17 · 行注释
关联代码：`pub struct RuntimeManager {`

> ── 管理器 ──

### 原 L19 · 文档注释
关联代码：`pub struct RuntimeManager {`

> 本地运行时检测、版本管理与安装的中心管理器。

### 原 L25 · 文档注释
关联代码：`installing: Arc<Mutex<HashSet<RuntimeType>>>,`

> 记录正在安装的运行时，避免并发安装同一个运行时。

### 原 L30 · 文档注释
关联代码：`pub fn new(install_dir: PathBuf) -> Self {`

> 用指定的安装根目录创建管理器。

### 原 L42 · 文档注释
关联代码：`pub async fn set_install_dir(&self, new_dir: PathBuf) {`

> 更新安装目录。

### 原 L53 · 文档注释
关联代码：`pub async fn get_install_dir(&self) -> PathBuf {`

> 获取当前安装目录。

### 原 L58 · 行注释
关联代码：`pub async fn detect_all(&self) -> Vec<RuntimeInfo> {`

> ── 检测 ──

### 原 L60 · 文档注释
关联代码：`pub async fn detect_all(&self) -> Vec<RuntimeInfo> {`

> 检测所有运行时：先查系统，再扫描本地已安装版本。

### 原 L74 · 文档注释
关联代码：`pub async fn detect(&self, rt: &RuntimeType) -> RuntimeInfo {`

> 检测某个运行时。
> 显式激活的内置版本优先于 PATH；否则上报系统安装。这正是
> `switch_version` 能被观察到的原因：应用优先使用用户选择的版本。

### 原 L102 · 行注释
关联代码：`if let Some(version) = active_version {`

> 即使生效版本的可执行文件已损坏，也继续上报该版本，
> 以便 UI 说明运行时为何不可用。

### 原 L120 · 行注释
关联代码：`pub async fn list_installed_versions(&self, rt: &RuntimeType) -> Vec<InstalledVersion> {`

> ── 版本管理 ──

### 原 L122 · 文档注释
关联代码：`pub async fn list_installed_versions(&self, rt: &RuntimeType) -> Vec<InstalledVersion> {`

> 列出某个运行时在本地已安装的所有版本。

### 原 L128 · 行注释
关联代码：`if let Some(manifest) = read_manifest(&manifest_path) {`

> 存在清单时读取清单

### 原 L146 · 行注释
关联代码：`let mut versions = Vec::new();`

> 回退：扫描目录中的版本文件夹

### 原 L170 · 文档注释
关联代码：`pub async fn switch_version(&self, rt: &RuntimeType, version: &str) -> Result<()> {`

> 切换某个运行时的生效版本。

### 原 L176 · 行注释
关联代码：`let ver_dir = rt_dir.join(version);`

> 确认版本目录存在

### 原 L185 · 行注释
关联代码：`let mut manifest = read_manifest(&manifest_path).unwrap_or_else(|| RuntimeManifest {`

> 更新清单

### 原 L193 · 行注释
关联代码：`manifest`

> 确保版本已记录在清单中

### 原 L204 · 行注释
关联代码：`let mut cache = self.cache.lock().await;`

> 更新缓存

### 原 L211 · 文档注释
关联代码：`pub async fn uninstall_version(&self, rt: &RuntimeType, version: &str) -> Result<()> {`

> 卸载指定版本。

### 原 L221 · 行注释
关联代码：`let manifest_path = rt_dir.join(".manifest.json");`

> 更新清单

### 原 L231 · 行注释
关联代码：`let mut cache = self.cache.lock().await;`

> 使该运行时的版本缓存失效，下次读取时重新检测

### 原 L238 · 行注释
关联代码：`pub async fn install_runtime(`

> ── 安装 ──

### 原 L240 · 文档注释
关联代码：`pub async fn install_runtime(`

> 安装某个运行时的指定版本。

### 原 L254 · 文档注释
关联代码：`pub async fn try_begin_install(&self, rt: &RuntimeType) -> std::result::Result<(), String> {`

> 尝试开始安装某个运行时；若已在安装中则返回错误。

### 原 L264 · 文档注释
关联代码：`pub async fn end_install(&self, rt: &RuntimeType) {`

> 标记某个运行时的安装已结束（无论成功或失败）。

### 原 L270 · 文档注释
关联代码：`pub async fn list_available_versions(&self, rt: &RuntimeType) -> Vec<AvailableVersion> {`

> 获取可下载的版本列表（离线静态清单，不访问网络）。

### 原 L275 · 行注释
关联代码：`pub async fn validate_runtime(&self, rt: &RuntimeType) -> std::result::Result<(), String> {`

> ── 校验（供 MCP 模块使用）──

### 原 L277 · 文档注释
关联代码：`pub async fn validate_runtime(&self, rt: &RuntimeType) -> std::result::Result<(), String> {`

> 校验某个运行时是否可用。
> 可用时返回 `Ok(())`，否则返回带安装指引的错误字符串。

### 原 L290 · 行注释
关联代码：`pub async fn get_cached(&self, rt: &RuntimeType) -> Option<RuntimeInfo> {`

> ── 缓存 ──

### 原 L292 · 文档注释
关联代码：`pub async fn get_cached(&self, rt: &RuntimeType) -> Option<RuntimeInfo> {`

> 获取某个运行时的缓存检测结果。

### 原 L297 · 文档注释
关联代码：`pub async fn get_all_cached(&self) -> Vec<RuntimeInfo> {`

> 获取所有缓存的检测结果，按显示名排序。

### 原 L309 · 行注释
关联代码：`pub async fn get_disk_usage(&self, rt: &RuntimeType) -> u64 {`

> ── 磁盘占用 ──

### 原 L311 · 文档注释
关联代码：`pub async fn get_disk_usage(&self, rt: &RuntimeType) -> u64 {`

> 获取某个运行时的总磁盘占用（字节）。

### 原 L329 · 文档注释
关联代码：`pub async fn get_all_disk_usage(&self) -> Vec<DiskUsageItem> {`

> 获取所有运行时的磁盘占用，按大小降序排列。

### 原 L357 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单个运行时的磁盘占用统计。

### 原 L367 · 文档注释
关联代码：`fn dir_size(path: &std::path::Path) -> u64 {`

> 递归计算目录的总大小。

### 原 L383 · 文档注释
关联代码：`fn built_in_info(`

> 为已激活的内置版本构造 `RuntimeInfo`。

### 原 L412 · 文档注释
关联代码：`fn find_exe_in_version(base: &std::path::Path, rt: &RuntimeType, version: &str) -> Option<String> {`

> 在版本目录中查找可执行文件路径。
> 同时检查根目录与 `bin/` 子目录（Go 把二进制放在 `bin/`）。

### 原 L432 · 文档注释
关联代码：`fn check_exe_works(path: &str, rt: &RuntimeType) -> bool {`

> 快速检查可执行文件是否能响应 `--version`。

## `crates/runtime/src/toolchain/manifest.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 运行时版本清单。
> 每个运行时目录下都有一个 `.manifest.json`，记录已安装版本与当前生效版本。

### 原 L10 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 单个已安装版本的记录。

### 原 L17 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 运行时目录的版本清单。

### 原 L20 · 文档注释
关联代码：`pub active_version: Option<String>,`

> 当前生效版本。`None` 表示没有生效版本。

### 原 L22 · 文档注释
关联代码：`pub versions: HashMap<String, VersionInfo>,`

> 所有已安装版本，以版本字符串为键。

### 原 L26 · 文档注释
关联代码：`pub fn read_manifest(path: &Path) -> Option<RuntimeManifest> {`

> 读取清单文件。文件不存在或内容非法时返回 `None`。

### 原 L35 · 文档注释
关联代码：`pub fn write_manifest(path: &Path, manifest: &RuntimeManifest) -> std::io::Result<()> {`

> 写入清单文件，必要时自动创建父目录。

## `crates/runtime/src/toolchain/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod alias;`

> 工具链模块：本地运行时检测、版本管理与安装。
> 这是一个独立的运行时工具链管理器（Node、Python 等），不依赖桌面应用本身，
> 也不依赖其数据库或 UI 状态。上层（app / CLI）通过 [`services::RuntimeServices`]
> 组合这些能力，避免两个入口的安装、切换语义出现分歧。

### 原 L37 · 行注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]`

> ── 运行时类型 ──

### 原 L39 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]`

> 受支持的运行时环境。
> 序列化时统一使用 `snake_case`，与前端 / 数据库中的运行时标识保持一致。

### 原 L102 · 文档注释
关联代码：`pub fn display_name(&self) -> &'static str {`

> 面向用户展示的运行时名称。
> 仅用于 UI 文案，不参与路径或命令解析；持久化请使用 [`RuntimeType::dir_name`]
> 或 `Display` 实现。

### 原 L121 · 文档注释
关联代码：`pub fn commands(&self) -> &[&'static str] {`

> 该运行时对应的 CLI 命令列表，按探测优先级排列（用于 PATH 检测）。
> 例如 Python 优先探测 `python3`，其次 `python`；列表第一项即
> [`RuntimeType::primary_command`] 的返回值。

### 原 L140 · 文档注释
关联代码：`pub fn primary_command(&self) -> &'static str {`

> 主命令名，即 [`RuntimeType::commands`] 的第一项。
> 用于在内置版本目录中查找可执行文件。

### 原 L147 · 文档注释
关联代码：`pub fn version_args(&self) -> &'static [&'static str] {`

> 查询版本号时传给命令的参数。
> 大多数运行时使用 `--version`，但 **Go 与 Java 不同**：
> - Go 使用子命令 `version`（`go version`）；
> - Java 使用单短横线 `-version`（`java -version`，输出到 stderr）。
> 探测代码必须使用该函数，不能硬编码 `--version`。

### 原 L162 · 文档注释
关联代码：`pub fn infer_from_command(cmd: &str) -> Option<Self> {`

> 从可执行命令推断运行时类型，忽略命令后面的参数。
> 例如 `"npx -y foo"` 会按可执行文件名 `npx` 推断出 Node。无法识别时返回
> `None`，不会报错。

### 原 L175 · 文档注释
关联代码：`pub fn all() -> &'static [RuntimeType] {`

> 全部运行时变体，顺序固定，供遍历检测与 UI 展示使用。

### 原 L191 · 文档注释
关联代码：`pub fn dir_name(&self) -> &'static str {`

> 磁盘上存放该运行时各版本的目录名。
> 与 `Display` 输出不同，该值用于拼接安装路径，一经发布不应随意改动，
> 否则会找不到已安装的版本。

### 原 L211 · 行注释
关联代码：`#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]`

> ── 安装来源 ──

### 原 L213 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]`

> 运行时版本的来源。

### 原 L217 · 文档注释
关联代码：`System,`

> 来自系统 PATH 中已有的安装。

### 原 L219 · 文档注释
关联代码：`BuiltIn,`

> 由应用内置安装器下载并管理。

### 原 L221 · 文档注释
关联代码：`#[serde(rename = "none")]`

> 没有找到可用安装；序列化时保持为 `"none"` 供 UI 判断。

### 原 L226 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── 已安装版本 ──

### 原 L228 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 某个运行时的单个已安装版本。

### 原 L237 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── 运行时信息 ──

### 原 L239 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 检测到的运行时详细信息。

### 原 L245 · 文档注释
关联代码：`pub version: Option<String>,`

> 当前生效的版本号（未安装时为 `None`）。

### 原 L247 · 文档注释
关联代码：`pub installed_versions: Vec<InstalledVersion>,`

> 本地已安装的全部版本。

### 原 L249 · 文档注释
关联代码：`pub executable_path: Option<String>,`

> 当前生效可执行文件的路径。

### 原 L255 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── PATH 冲突检测 ──

### 原 L257 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> PATH 中找到的单个可执行文件。

### 原 L266 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 某个运行时的 PATH 冲突信息。

### 原 L274 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── 安装进度 ──

### 原 L276 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 安装过程中的进度事件，通过回调推送给 UI。

### 原 L286 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── 可下载版本 ──

### 原 L288 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 可从网络下载的版本条目。

### 原 L296 · 行注释

> ── Manager 已拆分到 manager.rs ──

## `crates/runtime/src/toolchain/node_integration.rs`

### 原 L1 · 模块文档
关联代码：`use std::path::PathBuf;`

> Node.js 外部版本管理器集成。
> 检测并包装用户已有的 Node.js 版本管理器（fnm、volta、nvm、nvm-windows），
> 让应用可以复用现有工具链，而不是另起一套 Node 版本管理。

### 原 L13 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]`

> 应用可集成的外部 Node.js 版本管理器。

### 原 L16 · 文档注释
关联代码：`Fnm,`

> Fast Node Manager（Rust 实现）—— https://fnm.vercel.app

### 原 L18 · 文档注释
关联代码：`Volta,`

> Volta JS 工具链管理器（Rust 实现）—— https://volta.sh

### 原 L20 · 文档注释
关联代码：`Nvm,`

> nvm（Shell 实现）—— https://github.com/nvm-sh/nvm

### 原 L22 · 文档注释
关联代码：`NvmWindows,`

> nvm-windows（Go 实现）—— https://github.com/coreybutler/nvm-windows

### 原 L27 · 文档注释
关联代码：`pub fn name(&self) -> &'static str {`

> 管理器的短名称（用于日志与配置）。

### 原 L38 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]`

> 应用解析 Node.js 版本的集成策略。
> 三种策略的取舍：
> - [`NodeIntegrationStrategy::Standalone`]：完全使用应用内置下载，适合干净
>   环境，行为可预测但会重复占用磁盘。
> - [`NodeIntegrationStrategy::WrapExisting`]：只使用外部管理器；检测不到时
>   直接报错，适合用户已明确用 fnm/volta/nvm 管理版本的项目。
> - [`NodeIntegrationStrategy::Hybrid`]（默认）：优先外部管理器，失败时回退
>   到内置下载，兼顾复用与可用性。

### 原 L49 · 文档注释
关联代码：`Standalone,`

> 只使用应用内置的 Node 下载（不包装外部管理器）。

### 原 L51 · 文档注释
关联代码：`WrapExisting,`

> 只使用外部管理器；一个都没检测到时失败。

### 原 L53 · 文档注释
关联代码：`#[default]`

> 优先使用外部管理器，失败时回退到应用自管理。

### 原 L58 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize)]`

> 外部管理器检测结果。

### 原 L67 · 文档注释
关联代码：`pub struct ExternalNodeManager {`

> 检测并包装外部 Node.js 版本管理器。

### 原 L73 · 文档注释
关联代码：`pub fn new(strategy: NodeIntegrationStrategy) -> Self {`

> 用指定策略创建管理器。

### 原 L78 · 文档注释
关联代码：`pub async fn detect_all() -> Vec<(ExternalManager, bool)> {`

> 检测系统上有哪些外部管理器可用。
> 会依次执行各管理器的版本命令；`nvm` 是 Shell 函数，改用环境变量与
> 常见安装路径判断。该函数只做本地探测，不访问网络。

### 原 L85 · 行注释
关联代码：`let fnm_ok = Self::check_command("fnm", &["--version"]).await;`

> fnm：检查 `fnm --version`

### 原 L89 · 行注释
关联代码：`let volta_ok = Self::check_command("volta", &["--version"]).await;`

> volta：检查 `volta --version`

### 原 L93 · 行注释
关联代码：`let nvm_ok = Self::detect_nvm().await;`

> nvm：检查 $NVM_DIR/nvm.sh 或 `nvm --version`（nvm 是 Shell 函数）

### 原 L97 · 行注释
关联代码：`let nvmw_ok = Self::check_command("nvm", &["version"]).await;`

> nvm-windows：检查 `nvm version`

### 原 L100 · 行注释
关联代码：`results.push((ExternalManager::NvmWindows, nvmw_ok));`

> 只有 fnm 不存在时才认为这是 nvm-windows
> （两者都会响应 `nvm --version`，存在歧义）

### 原 L108 · 文档注释
关联代码：`async fn check_command(cmd: &str, args: &[&str]) -> bool {`

> 快速检查：命令是否存在且能正常响应。

### 原 L120 · 文档注释
关联代码：`async fn detect_nvm() -> bool {`

> nvm 检测：检查环境变量与 Shell 函数。

### 原 L122 · 行注释
关联代码：`if std::env::var("NVM_DIR").is_ok() {`

> 检查 NVM_DIR 环境变量

### 原 L126 · 行注释
关联代码：`let home = std::env::var("HOME")`

> 尝试 source nvm.sh 并运行 nvm --version
> 这种做法本身不稳定，因此同时检查常见安装路径

### 原 L142 · 文档注释
关联代码：`pub async fn get_manager_node_version(manager: &ExternalManager) -> Option<String> {`

> 获取某个外部管理器当前使用的 Node 版本。

### 原 L174 · 行注释
关联代码：`output.lines().next().and_then(|line| {`

> 解析："Node.js v20.18.3 (default)"

### 原 L185 · 行注释
关联代码：`let out = Command::new("bash")`

> nvm 是 Shell 函数，需通过 bash -c 调用

### 原 L214 · 行注释
关联代码：`output.lines().find(|l| l.contains('*')).and_then(|l| {`

> 找到带 "*" 标记的当前版本行

### 原 L227 · 文档注释
关联代码：`pub async fn list_manager_versions(manager: &ExternalManager) -> Vec<String> {`

> 列出某个外部管理器管理的所有 Node 版本。

### 原 L302 · 文档注释
关联代码：`async fn run_cmd_parse_lines<F>(cmd: &str, args: &[&str], parser: F) -> Option<Vec<String>>`

> 辅助函数：执行命令并用闭包解析 stdout 的每一行。

### 原 L322 · 文档注释
关联代码：`pub async fn install_via_manager(manager: &ExternalManager, version: &str) -> Result<()> {`

> 使用首选的外部管理器安装 Node 版本。

### 原 L406 · 文档注释
关联代码：`pub async fn switch_via_manager(manager: &ExternalManager, version: &str) -> Result<()> {`

> 通过首选管理器切换当前 Node 版本。

### 原 L427 · 行注释
关联代码：`let pin_arg = format!("node@{}", version);`

> Volta 使用 shim —— 无需显式 "use"。
> 但可以通过 `volta pin node@<ver>` 固定默认版本

## `crates/runtime/src/toolchain/node_toolchain.rs`

### 原 L1 · 模块文档
关联代码：`use std::str::FromStr;`

> Node.js 工具链兼容矩阵。
> 维护 Node.js 与包管理器（npm、pnpm、yarn）之间的版本兼容关系，提供
> 版本推荐与安装状态检查。

### 原 L8 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 针对某个 Node.js 版本推荐的 npm / pnpm / yarn 版本。

### 原 L17 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 当前已安装工具链组件的状态。

### 原 L24 · 文档注释
关联代码：`pub mismatches: Vec<ToolchainMismatch>,`

> 推荐版本与实际版本之间的所有不一致。

### 原 L28 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单条版本不一致警告。

### 原 L38 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 不一致的严重程度。

### 原 L41 · 文档注释
关联代码：`Error,`

> 破坏性：工具可能无法正常工作

### 原 L43 · 文档注释
关联代码：`Warning,`

> 非破坏性，但建议修复

### 原 L45 · 文档注释
关联代码：`Info,`

> 仅提示信息

### 原 L49 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 轻量的 semver 版本约束（本文件不引入额外依赖）。

### 原 L56 · 文档注释
关联代码：`pub fn new(raw: &str) -> Self {`

> 用原始约束字符串构造。

### 原 L63 · 文档注释
关联代码：`pub fn matches(&self, version: &str) -> bool {`

> 非常基础的 semver 匹配：判断 `version` 是否满足 `raw`。
> 支持 `>=X.Y.Z`、`^X.Y.Z`、`~X.Y.Z`、`>X.Y.Z`、`<X.Y.Z` 与精确版本
> `X.Y.Z`。该实现只比较数字段，不处理预发布标签，仅用于兼容性建议。

### 原 L78 · 行注释
关联代码：`let req_parts: Vec<u64> = stripped.split('.').filter_map(|s| s.parse().ok()).collect();`

> ^X.Y.Z：第一个非零段固定，其余段只要求不小于约束

### 原 L83 · 行注释
关联代码：`if req_parts[0] != ver_parts[0] {`

> 主版本必须一致

### 原 L87 · 行注释
关联代码：`if req_parts.len() > 1 && ver_parts.len() > 1 && req_parts[1] > ver_parts[1] {`

> 约束带次版本时，实际次版本不能更小

### 原 L93 · 行注释
关联代码：`let req_parts: Vec<u64> = stripped.split('.').filter_map(|s| s.parse().ok()).collect();`

> ~X.Y.Z：只允许补丁级变化

### 原 L105 · 行注释
关联代码：`Self::cmp_version(version, raw) == std::cmp::Ordering::Equal`

> 精确匹配

### 原 L110 · 文档注释
关联代码：`fn cmp_version(a: &str, b: &str) -> std::cmp::Ordering {`

> 逐段按数值比较两个版本号（升序语义，缺失段按 0 处理）。

### 原 L133 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 兼容条目：Node.js 版本区间 → 工具版本区间。

### 原 L140 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> Node.js ↔ npm/pnpm/yarn 兼容矩阵。

### 原 L143 · 文档注释
关联代码：`pub npm_compat: Vec<CompatEntry>,`

> npm 版本兼容条目。

### 原 L145 · 文档注释
关联代码：`pub pnpm_compat: Vec<CompatEntry>,`

> pnpm 版本兼容条目。

### 原 L147 · 文档注释
关联代码：`pub yarn_compat: Vec<CompatEntry>,`

> yarn 版本兼容条目。

### 原 L152 · 文档注释
关联代码：`pub fn builtin() -> Self {`

> 内置兼容数据（依据 Node.js 与 npm 官方发布说明整理）。
> Node.js 自带 npm 版本：
> - Node 22.x → npm 10.x
> - Node 20.x → npm 10.x（20.x 早期为 9.x）
> - Node 18.x → npm 9.x（18.x 早期为 8.x）
> - Node 16.x → npm 8.x
> pnpm 兼容性：
> - pnpm 9.x → Node >=18
> - pnpm 8.x → Node >=16
> yarn 兼容性：
> - yarn 4.x → Node >=18.12
> - yarn 3.x → Node >=12

### 原 L210 · 文档注释
关联代码：`pub fn recommend(&self, node_version: &str) -> ToolchainRecommendation {`

> 针对给定的 Node.js 版本推荐 npm/pnpm/yarn 版本。

### 原 L217 · 行注释
关联代码：`match node_version {`

> 在兼容区间内返回一个合理版本

### 原 L261 · 文档注释
关联代码：`pub fn check_status(`

> 对照推荐值检查已安装的工具链版本。

### 原 L272 · 行注释
关联代码：`if let Some(actual) = npm_version {`

> 检查 npm

### 原 L290 · 行注释
关联代码：`if let Some(actual) = pnpm_version {`

> 检查 pnpm

### 原 L307 · 行注释
关联代码：`if let Some(actual) = yarn_version {`

> 检查 yarn

### 原 L337 · 行注释
关联代码：`use std::process::Stdio;`

> ── 工具链版本检测 ──

### 原 L342 · 文档注释
关联代码：`pub async fn detect_toolchain_versions() -> ToolchainStatus {`

> 通过运行 CLI 命令检测已安装的工具链版本。
> 会依次执行 `node --version`、`npm --version` 等命令；命令缺失或执行失败
> 时对应字段为 `None`，不会返回错误。

### 原 L440 · 行注释
关联代码：`Some("9.8.1"),`

> Node 22 上使用 npm 9 → 不一致

## `crates/runtime/src/toolchain/platform.rs`

### 原 L1 · 模块文档
关联代码：`use super::RuntimeType;`

> 平台标识与压缩包扩展名映射。
> 各运行时下载源使用**不同格式**的平台标识，因此这里按“格式家族”提供
> 具名函数，而不是把字符串统一成一个值：
> - Node.js 官方 dist 使用 `win-x64` / `linux-x64` / `darwin-arm64`；
> - Rust、Python、uv 使用目标三元组，如 `x86_64-pc-windows-msvc`；
> - Go 使用 `windows-amd64` 这类“系统-架构”组合；
> - Java（Adoptium）只区分操作系统名 `windows` / `linux` / `mac`；
> - Bun、Deno 使用完整的资产文件名或后缀。
> 所有函数都只在编译期由 `cfg` 决定返回值，不做运行时探测。部分函数保留
> 了安装器与版本源在 macOS x86_64 上历史行为不一致的差异，调用方应按
> 注释选择，不要跨函数替换。

### 原 L18 · 文档注释
关联代码：`pub fn node_dist_platform() -> &'static str {`

> Node.js 官方 dist 的平台标识（`win-x64` / `linux-x64` / `darwin-arm64`）。
> macOS 无论 CPU 架构都返回 `darwin-arm64`，与既有实现保持一致。

### 原 L40 · 文档注释
关联代码：`pub fn rust_triple() -> &'static str {`

> Rust 风格的目标三元组（`x86_64-pc-windows-msvc` 等）。
> Python（python-build-standalone）与 uv 的发布资产使用该格式。macOS 上
> 固定返回 `aarch64-apple-darwin`，与既有实现一致。

### 原 L63 · 文档注释
关联代码：`pub fn go_platform_os() -> &'static str {`

> Go 官方下载使用的操作系统名（`windows` / `linux` / `darwin`）。

### 原 L83 · 文档注释
关联代码：`pub fn go_platform_arch() -> &'static str {`

> Go 官方下载使用的架构名（`amd64` / `arm64`）。
> macOS 固定为 `arm64`，与既有实现一致。

### 原 L105 · 文档注释
关联代码：`pub fn java_platform_os() -> &'static str {`

> Java（Adoptium）使用的操作系统名（`windows` / `linux` / `mac`）。

### 原 L121 · 文档注释
关联代码：`pub fn bun_asset_name() -> &'static str {`

> Bun 发布资产的完整文件名（版本源使用）。
> 区分 macOS 的两种架构：`bun-darwin-arm64.zip` 与 `bun-darwin-x64.zip`。

### 原 L154 · 文档注释
关联代码：`pub fn bun_asset_name_for_installer() -> &'static str {`

> Bun 发布资产的完整文件名（安装器历史行为）。
> 与 [`bun_asset_name`] 的唯一差别：macOS x86_64 会落入回退分支，得到
> `bun-windows-x64.zip`。保留该行为是为了不改变安装器当前产出的 URL。

### 原 L181 · 文档注释
关联代码：`pub fn deno_asset_suffix() -> &'static str {`

> Deno 发布资产的文件名后缀，包含扩展名（版本源使用）。
> 区分 macOS 的两种架构：`aarch64-apple-darwin.tar.gz` 与
> `x86_64-apple-darwin.tar.gz`。

### 原 L215 · 文档注释
关联代码：`pub fn deno_asset_suffix_for_installer() -> &'static str {`

> Deno 发布资产的文件名后缀（安装器历史行为）。
> 与 [`deno_asset_suffix`] 的唯一差别：macOS x86_64 落入回退分支，得到
> `aarch64-apple-darwin.tar.gz`。保留该行为是为了不改变安装器当前产出的 URL。

### 原 L229 · 文档注释
关联代码：`pub fn archive_ext(rt: &RuntimeType) -> &'static str {`

> 运行时的压缩包扩展名（`zip` 或 `tar.gz`）。
> Windows 默认使用 `zip`；Python 的 python-build-standalone 资产在所有平台
> 都是 `tar.gz`，Bun 的发布资产在所有平台都是 `zip`，因此单独处理。

## `crates/runtime/src/toolchain/registry.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 版本注册表：版本源 trait、注册表与缓存。

### 原 L15 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 带元数据的可下载版本。

### 原 L28 · 文档注释
关联代码：`#[async_trait]`

> 每个运行时版本源都要实现的 trait。
> 每个源负责获取某一运行时的可用版本列表。

### 原 L32 · 文档注释
关联代码：`async fn fetch_versions(&self) -> Result<Vec<RuntimeVersion>>;`

> 从远端 API 获取可用版本。
> 这是网络操作；具体源可在失败时返回内置回退列表，调用方不应假设一定
> 访问了网络。

### 原 L37 · 文档注释
关联代码：`fn runtime_type(&self) -> RuntimeType;`

> 返回该源提供版本的运行时类型。

### 原 L41 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 带 TTL 记录的版本缓存。

### 原 L49 · 文档注释
关联代码：`pub struct RuntimeRegistry {`

> 管理版本源并提供缓存访问的中心注册表。

### 原 L62 · 文档注释
关联代码：`pub fn new() -> Self {`

> 创建注册表并注册所有内置版本源。

### 原 L99 · 文档注释
关联代码：`pub async fn get_versions(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {`

> 获取某个运行时的版本列表。
> 缓存未过期（在 TTL 内）时直接返回缓存副本，否则从版本源重新拉取。
> 返回的是克隆结果，调用方修改不会影响缓存。

### 原 L104 · 行注释
关联代码：`{`

> 先查缓存

### 原 L114 · 行注释
关联代码：`self.fetch_and_cache(rt).await`

> 缓存未命中或已过期 —— 重新拉取

### 原 L118 · 文档注释
关联代码：`pub async fn force_refresh(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {`

> 强制刷新：绕过缓存，直接从远端 API 拉取。

### 原 L123 · 文档注释
关联代码：`async fn fetch_and_cache(&self, rt: &RuntimeType) -> Result<Vec<RuntimeVersion>> {`

> 内部：从版本源拉取并更新缓存。

### 原 L134 · 行注释
关联代码：`{`

> 更新缓存，默认 TTL 为 1 小时

### 原 L142 · 行注释
关联代码：`ttl_secs: 3600,`

> 默认 1 小时

### 原 L150 · 文档注释
关联代码：`async fn fetch_with_retry(`

> 带重试的拉取：先试一次，等待 1 秒后再试一次。

### 原 L179 · 文档注释
关联代码：`pub fn has_source(&self, rt: &RuntimeType) -> bool {`

> 检查某个运行时是否有对应的版本源。

### 原 L184 · 文档注释
关联代码：`pub fn register_source(&mut self, source: Box<dyn VersionSource>) {`

> 注册额外的版本源（用于扩展）。

### 原 L190 · 文档注释
关联代码：`pub fn source_count(&self) -> usize {`

> 获取已注册版本源的数量。

## `crates/runtime/src/toolchain/resolver.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> 版本解析器：把版本规格解析为确切版本。

### 原 L12 · 文档注释
关联代码：`pub struct VersionResolver {`

> 把版本规格（如 "20"、">=18"、"lts"、"stable"）解析为确切版本。

### 原 L18 · 文档注释
关联代码：`pub fn new(registry: Arc<RuntimeRegistry>) -> Self {`

> 基于版本注册表创建解析器。

### 原 L23 · 文档注释
关联代码：`pub async fn resolve(&self, rt: &RuntimeType, spec: &str) -> Result<String> {`

> 把版本规格解析为确切版本。
> - 精确版本 "20.18.3" → 原样返回
> - 别名 "latest" → 拉取版本列表，返回最新的稳定版
> - 别名 "lts" → 拉取版本列表，返回最新的 LTS 版本
> - 别名 "stable" → 拉取版本列表，返回最新的稳定版
> - 范围 ">=18" / "20.x" / "^20.0.0" → 用 semver crate 匹配可用版本
> - 仅大版本 "20" → 找到最新的 20.x
> - 兜底：没有匹配项时原样返回规格字符串
> 需要版本列表时会访问注册表；注册表内部有 TTL 缓存，因此重复解析
> 通常不会重复发起网络请求。

### 原 L38 · 行注释
关联代码：`if spec.is_empty() {`

> 空规格

### 原 L43 · 行注释
关联代码：`if is_exact_version(spec) {`

> 已经是精确版本（X.Y.Z 或 X.Y）

### 原 L48 · 行注释
关联代码：`let versions = self.registry.get_versions(rt).await?;`

> 从注册表拉取可用版本

### 原 L57 · 行注释
关联代码：`match spec.to_lowercase().as_str() {`

> 处理别名

### 原 L68 · 行注释
关联代码：`return versions`

> 找到带 LTS 代号的最新版本

### 原 L87 · 行注释
关联代码：`if let Ok(major) = spec.parse::<u64>() {`

> 处理 "20"（仅大版本）—— 找到该大版本下的最新版本

### 原 L104 · 行注释
关联代码：`if let Ok(req) = VersionReq::parse(spec) {`

> 处理 semver 范围：">=18"、"20.x"、"^20.0.0"、">=18 <19" 等

### 原 L123 · 行注释
关联代码：`Ok(spec.to_string())`

> 兜底：原样返回规格

### 原 L127 · 文档注释
关联代码：`pub async fn matches(&self, rt: &RuntimeType, spec: &str, version: &str) -> Result<bool> {`

> 判断某个版本是否匹配给定规格。

### 原 L132 · 行注释
关联代码：`if spec == version {`

> 完全相等

### 原 L137 · 行注释
关联代码：`match spec.to_lowercase().as_str() {`

> 别名判断

### 原 L144 · 行注释
关联代码：`let versions = self.registry.get_versions(rt).await?;`

> 检查注册表中该版本是否带 LTS 标记

### 原 L153 · 行注释
关联代码：`if let Ok(major) = spec.parse::<u64>() {`

> 仅大版本："20" 匹配 "20.18.3"

### 原 L166 · 行注释
关联代码：`if let Ok(req) = VersionReq::parse(spec) {`

> semver 范围

### 原 L173 · 行注释
关联代码：`if version.starts_with(spec) && !spec.ends_with('.') {`

> 尝试部分版本匹配："20.18" 匹配 "20.18.3"

### 原 L184 · 文档注释
关联代码：`pub async fn suggest_upgrade(&self, rt: &RuntimeType, current: &str) -> Result<Option<String>> {`

> 建议最佳升级目标。
> 返回比当前版本更新的最新版本；已经是最新版时返回 `None`。

### 原 L202 · 行注释
关联代码：`Ok(None)`

> 已是最新

### 原 L210 · 文档注释
关联代码：`fn is_exact_version(s: &str) -> bool {`

> 判断字符串是否形如精确版本（X.Y.Z 或 X.Y）。

## `crates/runtime/src/toolchain/services.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 运行时服务：共享的组合根。
> 应用与 CLI 都通过本模块构建工具链栈，因此安装/切换/卸载语义不会在两个
> 前端之间出现分歧。本模块刻意不依赖应用的配置、数据库或 UI 状态；调用方
> 只需传入一个纯值 `RuntimeOptions`。

### 原 L20 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> 构建工具链栈所需的配置。

### 原 L23 · 文档注释
关联代码：`pub install_dir: Option<PathBuf>,`

> 自定义安装目录。默认为 `<data>/agent/runtimes`。

### 原 L25 · 文档注释
关联代码：`pub download_proxy: Option<String>,`

> 下载时可选使用的 HTTP 代理。

### 原 L27 · 文档注释
关联代码：`pub defaults: HashMap<String, String>,`

> 每个运行时的持久化默认版本，以运行时 id 为键。

### 原 L31 · 文档注释
关联代码：`#[derive(Clone)]`

> 运行时管理器、版本注册表、解析器与别名存储。

### 原 L41 · 文档注释
关联代码：`pub fn new(options: RuntimeOptions) -> Result<Self> {`

> 用纯配置构建工具链栈。

### 原 L60 · 文档注释
关联代码：`pub async fn detect(&self, rt: &RuntimeType) -> RuntimeInfo {`

> 检测单个运行时。

### 原 L65 · 文档注释
关联代码：`pub async fn detect_all(&self) -> Vec<RuntimeInfo> {`

> 检测所有运行时。

### 原 L70 · 文档注释
关联代码：`pub async fn resolve(&self, rt: &RuntimeType, spec: &str) -> Result<String> {`

> 把版本规格解析为确切版本。

### 原 L75 · 文档注释
关联代码：`pub async fn install(`

> 安装运行时版本。
> - 仅当存在激活的外部管理器（fnm/nvm/uv/pyenv/rustup）**且**指定了版本
>   时才走外部管理器，否则使用内置安装器。
> - `active_manager = Some("built-in")` 始终使用内置路径。

### 原 L115 · 文档注释
关联代码：`pub async fn switch(`

> 激活已安装版本（或委托给当前生效的外部管理器）。

### 原 L131 · 文档注释
关联代码：`pub async fn uninstall(`

> 卸载某个版本（或委托给当前生效的外部管理器）。

### 原 L147 · 文档注释
关联代码：`pub async fn check_updates(&self) -> Result<Vec<VersionUpdate>> {`

> 检查所有运行时的版本更新。

### 原 L152 · 文档注释
关联代码：`pub async fn install_dir(&self) -> std::path::PathBuf {`

> 返回当前运行时安装目录。

### 原 L157 · 文档注释
关联代码：`pub async fn defaults(&self) -> HashMap<RuntimeType, String> {`

> 返回所有运行时的默认版本。

### 原 L163 · 文档注释
关联代码：`pub fn external_manager(active_manager: Option<&str>) -> Option<&str> {`

> 返回配置的外部管理器 id（若存在）。
> `"built-in"` 不是外部管理器；它显式选择内置安装器，不能传给
> `manager_executor`。

### 原 L171 · 文档注释
关联代码：`pub fn resolve_install_dir(configured: Option<&Path>) -> PathBuf {`

> 解析配置的运行时目录，缺省为 `<data>/agent/runtimes`。

## `crates/runtime/src/toolchain/sources/bun.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Bun 版本源。
> 通过 GitHub Releases API 获取可用的 Bun 版本。Bun 没有 LTS 概念，
> 所有稳定版本都视为 Active。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> GitHub release 条目。

### 原 L25 · 文档注释
关联代码：`pub struct BunVersionSource;`

> Bun 版本源：从 GitHub Releases 拉取稳定版本。

### 原 L56 · 行注释
关联代码：`let version = tag`

> 标签形如 "bun-v1.2.0"，需要去掉 "bun-v" 前缀

### 原 L81 · 行注释
关联代码：`sort_versions_desc(&mut versions);`

> 排序：新版本在前（逐段数值比较）

### 原 L84 · 行注释
关联代码：`if versions.is_empty() {`

> API 没有返回任何版本时使用内置回退列表

## `crates/runtime/src/toolchain/sources/deno.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Deno 版本源。
> 通过 GitHub Releases API 获取可用的 Deno 版本，过滤掉预发布版本，
> 并按当前平台拼出下载地址。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> GitHub release 条目。

### 原 L29 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> GitHub release 中的单个资产。

### 原 L40 · 文档注释
关联代码：`pub struct DenoVersionSource;`

> Deno 版本源：从 GitHub Releases 拉取稳定版本。

### 原 L53 · 行注释
关联代码：`let client = get_http_client();`

> GitHub API 要求携带 User-Agent 头

### 原 L77 · 行注释
关联代码：`let url = format!(`

> 下载地址按 Deno 固定的发布命名规则拼接

### 原 L96 · 行注释
关联代码：`sort_versions_desc(&mut versions);`

> 排序：新版本在前（逐段数值比较）

### 原 L99 · 行注释
关联代码：`if versions.is_empty() {`

> API 没有返回任何版本时使用内置回退列表

## `crates/runtime/src/toolchain/sources/go.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Go 版本源。
> 通过官方 go.dev DL API 获取可用的 Go 版本，只保留稳定版本，并筛选出
> 与当前平台匹配的下载文件。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> https://go.dev/dl/?mode=json 的原始响应条目

### 原 L19 · 行注释
关联代码：`version: String,`

> "go1.22.4"

### 原 L34 · 文档注释
关联代码：`pub struct GoVersionSource;`

> Go 版本源：从官方 DL API 拉取稳定版本。

### 原 L38 · 文档注释
关联代码：`fn strip_go_prefix(version: &str) -> String {`

> 去掉版本号里的 "go" 前缀。
> "go1.22.4" -> "1.22.4"

### 原 L73 · 行注释
关联代码：`let matching_file = e`

> 找到与当前平台匹配的下载文件

### 原 L79 · 行注释
关联代码：`let url = format!("https://dl.google.com/go/{}", matching_file.filename);`

> 用文件名拼接下载地址

### 原 L95 · 行注释
关联代码：`sort_versions_desc(&mut versions);`

> 排序：新版本在前（逐段数值比较）

## `crates/runtime/src/toolchain/sources/java.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Java 版本源。
> 通过 Adoptium API 获取可用的 JDK 版本，覆盖主要版本 8、11、17、21、23。
> API 调用失败时回退到内置的版本列表。

### 原 L16 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> Adoptium API 的顶层响应。

### 原 L24 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> Adoptium API 返回的单个资产条目。

### 原 L35 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> Adoptium 返回的版本元数据。

### 原 L49 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> Adoptium 返回的二进制信息。

### 原 L57 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> 下载包信息。

### 原 L65 · 文档注释
关联代码：`pub struct JavaVersionSource;`

> Java（JDK）版本源：从 Adoptium API 拉取版本。

### 原 L69 · 文档注释
关联代码：`fn feature_versions() -> &'static [i64] {`

> 需要查询的 feature 版本。

### 原 L84 · 行注释
关联代码：`let mut versions = Vec::new();`

> 逐个 feature 版本尝试从 API 获取

### 原 L90 · 行注释
关联代码：`Ok(None) => {}`

> 没有匹配的二进制，跳过

### 原 L92 · 行注释
关联代码：`}`

> 单个 feature 版本请求失败时继续下一个

### 原 L97 · 行注释
关联代码：`if versions.is_empty() {`

> API 完全没有结果时使用回退列表

### 原 L102 · 行注释
关联代码：`sort_versions_desc(&mut versions);`

> 排序：新版本在前（逐段数值比较）

### 原 L110 · 文档注释
关联代码：`async fn fetch_feature_version(`

> 从 Adoptium API 获取单个 feature 版本。

### 原 L138 · 行注释
关联代码：`for asset in assets {`

> 找到第一个匹配当前平台与架构的资产

### 原 L150 · 行注释
关联代码：`let matching_binary = binaries`

> 找到匹配当前操作系统与架构的二进制

### 原 L162 · 行注释
关联代码：`let display_name = match feature_ver {`

> 生成形如 "JDK 21.0.7 (LTS)" 的展示名

### 原 L187 · 文档注释
关联代码：`fn fallback_versions() -> Vec<RuntimeVersion> {`

> API 不可用时使用的内置版本列表。

## `crates/runtime/src/toolchain/sources/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod bun;`

> 版本源：动态发现各运行时的可下载版本。

## `crates/runtime/src/toolchain/sources/node.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Node.js 版本源。
> 从官方 nodejs.org dist 索引获取可用 Node.js 版本，支持三种发现策略：
>   1. Standalone：直接从 nodejs.org 下载（原始行为）
>   2. WrapExisting：委托给 fnm / volta / nvm
>   3. Hybrid：外部管理器与内置下载合并去重
> 另外支持：
>   - 镜像下载源（例如国内使用的 npmmirror.com）
>   - SHASUMS256.txt 校验和验证
>   - Windows 上基于 junction 的激活回退方案

### 原 L26 · 行注释
关联代码：`#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]`

> ── 下载镜像 ──

### 原 L28 · 文档注释
关联代码：`#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]`

> Node.js 下载镜像源。

### 原 L31 · 文档注释
关联代码：`#[default]`

> 官方 nodejs.org（默认）

### 原 L34 · 文档注释
关联代码：`NpmMirror,`

> NPMMirror（国内镜像，原淘宝源）

### 原 L36 · 文档注释
关联代码：`Custom {`

> 自定义镜像

### 原 L44 · 文档注释
关联代码：`pub fn index_url(&self) -> &str {`

> 版本索引 URL。

### 原 L53 · 文档注释
关联代码：`pub fn download_url(&self, version: &str, platform: &str, ext: &str) -> String {`

> 按镜像地址拼接某个版本的下载 URL。

### 原 L63 · 文档注释
关联代码：`pub fn shasums_url(&self, version: &str) -> String {`

> 按镜像地址拼接 SHASUMS256.txt 的 URL。

### 原 L74 · 行注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> ── Windows 激活策略 ──

### 原 L76 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 在 Windows 上让某个 Node.js 版本生效的策略。

### 原 L79 · 文档注释
关联代码：`Symlink,`

> 符号链接（需要管理员权限或开发者模式）

### 原 L81 · 文档注释
关联代码：`PathJunction,`

> 目录 junction + PATH 注入（推荐，无需管理员权限）

### 原 L83 · 文档注释
关联代码：`ProcessPath,`

> 临时修改 PATH（回退方案，仅进程内有效）

### 原 L87 · 行注释
关联代码：`#[derive(Debug, Deserialize)]`

> ── 原始 API 类型 ──

### 原 L89 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> https://nodejs.org/dist/index.json 的原始响应条目

### 原 L92 · 行注释
关联代码：`version: String,`

> "v20.18.3"

### 原 L93 · 行注释
关联代码：`lts: serde_json::Value,`

> false 或类似 "Jod" 的字符串

### 原 L94 · 行注释
关联代码：`date: String,`

> "2025-01-15"

### 原 L95 · 行注释
关联代码：`files: Vec<String>,`

> ["win-x64.zip", "linux-x64.tar.gz", ...]

### 原 L98 · 行注释
关联代码：`pub struct NodeVersionSource {`

> ── NodeVersionSource（Node.js 版本来源） ──

### 原 L100 · 文档注释
关联代码：`pub struct NodeVersionSource {`

> Node.js 版本源，按配置的集成策略、镜像与校验选项工作。

### 原 L102 · 文档注释
关联代码：`pub strategy: NodeIntegrationStrategy,`

> 集成策略：standalone / wrap-existing / hybrid

### 原 L104 · 文档注释
关联代码：`pub mirror: NodeMirror,`

> 下载镜像（用于按地区优化下载）

### 原 L106 · 文档注释
关联代码：`pub verify_checksum: bool,`

> 是否校验 SHASUMS256.txt

### 原 L108 · 文档注释
关联代码：`#[cfg(target_os = "windows")]`

> Windows 激活策略

### 原 L114 · 文档注释
关联代码：`pub fn new() -> Self {`

> 使用默认配置创建版本源：Hybrid 策略、官方镜像、开启校验。

### 原 L125 · 文档注释
关联代码：`async fn fetch_from_nodejs_org(&self) -> Result<Vec<RuntimeVersion>> {`

> 从官方 Node.js dist 索引获取版本。

### 原 L175 · 行注释
关联代码：`sort_versions_desc(&mut versions);`

> 排序：新版本在前（逐段数值比较）

### 原 L181 · 文档注释
关联代码：`async fn fetch_from_external_manager(&self) -> Result<Vec<RuntimeVersion>> {`

> 从可用的外部版本管理器中获取版本。

### 原 L219 · 行注释
关联代码：`combined.sort_by(|a, b| a.version.cmp(&b.version));`

> 按版本号去重（保留首次出现，即外部管理器优先级更高）

### 原 L232 · 文档注释
关联代码：`pub async fn verify_download(&self, version: &str, binary: &[u8]) -> Result<bool> {`

> 用官方 SHASUMS256.txt 校验下载的二进制。

### 原 L260 · 行注释
关联代码：`let expected_hash = text`

> 找到本文件对应的期望哈希

### 原 L272 · 行注释
关联代码：`let actual_hash = {`

> 计算实际的 SHA256

### 原 L292 · 文档注释
关联代码：`#[cfg(target_os = "windows")]`

> 检查 Windows 上是否支持创建符号链接（管理员权限或开发者模式）。

### 原 L323 · 行注释
关联代码：`let external_result = self.fetch_from_external_manager().await;`

> 优先使用外部管理器，失败时回退到内置下载

### 原 L328 · 行注释
关联代码：`if let Ok(standalone) = self.fetch_from_nodejs_org().await {`

> 用内置版本补充（去重）

### 原 L338 · 行注释
关联代码：`sort_versions_desc(&mut ext_versions);`

> 重新排序

### 原 L343 · 行注释
关联代码：`self.fetch_from_nodejs_org().await`

> 没有可用的外部管理器，使用内置下载

## `crates/runtime/src/toolchain/sources/python.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Python 版本源。
> 从 python-build-standalone 的 GitHub Releases 获取可用版本；API 失败时
> 回退到一份人工维护的版本列表。

### 原 L15 · 文档注释
关联代码：`#[derive(Debug, Deserialize)]`

> GitHub release API 响应条目。

### 原 L25 · 文档注释
关联代码：`const FALLBACK_VERSIONS: &[&str] = &["3.13.3", "3.12.10", "3.11.12", "3.10.20"];`

> GitHub API 不可用时的已知版本回退列表。

### 原 L28 · 文档注释
关联代码：`pub struct PythonVersionSource;`

> Python 版本源：从 python-build-standalone 拉取版本。

### 原 L32 · 文档注释
关联代码：`fn build_download_url(&self, version: &str, tag: &str) -> String {`

> 拼接某个 Python 版本的下载地址（python-build-standalone 命名规则）。

### 原 L47 · 文档注释
关联代码：`fn parse_versions_from_release(&self, release: &GitHubRelease) -> Vec<(String, String)> {`

> 从 release 标签解析版本号。
> python-build-standalone 的 tag 只表示构建日期（如 "20250115"），不直接
> 编码 Python 版本，因此这里沿用回退列表，并把该 tag 作为下载路径的一部分。

### 原 L53 · 行注释
关联代码：`FALLBACK_VERSIONS`

> python-build-standalone 的 tag 不直接编码 Python 版本。
> 若要完整实现，应解析 release body 或使用 manifest。
> 当前实现返回回退列表，并复用本次 release 的 tag。

### 原 L62 · 文档注释
关联代码：`fn build_versions(&self, version_tag_pairs: Vec<(String, String)>) -> Vec<RuntimeVersion> {`

> 把「版本号 + tag」组合转换成 `RuntimeVersion` 列表。

### 原 L90 · 行注释
关联代码：`let client = get_http_client();`

> 优先尝试 GitHub API

### 原 L105 · 行注释
关联代码：`}`

> 继续走回退逻辑

### 原 L107 · 块注释
关联代码：`Err(_) => {`

>  继续走回退逻辑

### 原 L111 · 行注释
关联代码：`log::warn!(`

> 被限流或其它错误 —— 使用回退列表

### 原 L122 · 行注释
关联代码：`let default_tag = "20260510";`

> 回退：使用已知版本列表和默认 tag

## `crates/runtime/src/toolchain/sources/ruby.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Ruby 版本源。
> Ruby 没有便于解析的下载版本 JSON API，因此使用一份人工维护的稳定版本
> 列表，下载地址来自 ruby-lang.org。
> 后续改进：可以解析 https://www.ruby-lang.org/en/downloads/releases/ 。

### 原 L14 · 文档注释
关联代码：`pub struct RubyVersionSource;`

> Ruby 版本源：返回人工维护的稳定版本列表。

### 原 L29 · 文档注释
关联代码：`fn curated_versions() -> Vec<RuntimeVersion> {`

> 返回已知的稳定 Ruby 版本列表，源码包来自 ruby-lang.org。

## `crates/runtime/src/toolchain/sources/rust.rs`

### 原 L1 · 模块文档
关联代码：`use async_trait::async_trait;`

> Rust 版本源。
> Rust 版本由 rustup 管理，因此这里提供一份稳定版 / nightly 工具链列表，
> 并在可用时从官方静态归档读取最新的 channel 元数据。

### 原 L13 · 文档注释
关联代码：`pub struct RustupVersionSource;`

> Rust 版本源：返回 rustup 可安装的工具链列表。

### 原 L23 · 行注释
关联代码：`let channel_versions = self.fetch_channel_versions().await;`

> 尝试从 Rust channel manifest 获取最新稳定版本

### 原 L28 · 行注释
关联代码：`versions.push(RuntimeVersion {`

> 先加入 channel 条目（stable 与 nightly）

### 原 L51 · 行注释
关联代码：`let numbered = if let Ok(fetched) = channel_versions {`

> 若成功获取到具体版本就使用它们，否则使用回退列表

### 原 L55 · 行注释
关联代码：`vec![`

> 回退：已知的近期稳定版本

### 原 L83 · 文档注释
关联代码：`async fn fetch_channel_versions(&self) -> Result<Vec<String>> {`

> 尝试从官方 channel manifest 解析最新的稳定 Rust 版本。

### 原 L98 · 行注释
关联代码：`let mut versions = Vec::new();`

> 解析 TOML 中的 "pkg.rust.version"
> 格式形如：
> [pkg.rust]
> version = "1.85.0"

### 原 L109 · 行注释
关联代码：`break;`

> 只需要第一个版本号

## `crates/runtime/src/toolchain/upgrade.rs`

### 原 L1 · 模块文档
关联代码：`use crate::toolchain::lifecycle;`

> 升级检查：发现过期的运行时版本并给出升级建议。

### 原 L9 · 文档注释
关联代码：`#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]`

> 单个运行时版本更新检查的结果。

### 原 L18 · 文档注释
关联代码：`pub async fn check_updates(`

> 检查所有运行时的版本更新。
> 逐个运行时检测当前版本，并与注册表中的最新可用版本比较。仅当当前版本
> 已 EOL 或处于维护期、且存在更新版本时才产生一条 `VersionUpdate`。
> 该函数会访问网络（通过注册表），但注册表带有 TTL 缓存。

### 原 L33 · 行注释
关联代码：`let lc = lifecycle::for_runtime(rt, current, None);`

> 获取当前版本的生命周期信息

### 原 L36 · 行注释
关联代码：`if !matches!(`

> 仅当当前版本已 EOL 或处于维护期时才建议升级

### 原 L45 · 行注释
关联代码：`let versions = registry.get_versions(rt).await;`

> 拉取可用版本

### 原 L49 · 行注释
关联代码：`Err(_) => continue,`

> 拉取失败则跳过该运行时

### 原 L52 · 行注释
关联代码：`let newest = versions`

> 找到最新的稳定版本

## `crates/runtime/src/toolchain/version.rs`

### 原 L1 · 模块文档
关联代码：`use std::cmp::Ordering;`

> 版本号比较与排序工具。
> 这里集中了工具链模块中所有版本号比较逻辑，避免同一算法散落在各个
> 版本源里。两套语义必须严格区分：
> - [`compare_version_desc`] / [`sort_versions_desc`]：逐段按数值比较，
>   用于把版本列表排成“从新到旧”。它不理解预发布标签，`20.18.3` 与
>   `20.9.0` 会按数值正确排序，这是 `semver` crate 做不到的（后者要求
>   完整的三段式版本号）。
> - [`compare_versions`]：优先使用 `semver` crate，解析失败时退化为
>   字符串比较，用于判断“当前版本 vs 最新版本”这类宽松场景。

### 原 L19 · 文档注释
关联代码：`pub fn compare_version_desc(a: &str, b: &str) -> Ordering {`

> 按“逐段数值”语义比较两个版本号，返回降序排序所需的顺序。
> 规则与历史实现完全一致：按 `.` 切分，只保留能解析为 `u64` 的段，
> 逐段比较；第一个不相等的段决定结果，且数值大的排在前面。所有公共段
> 都相等时，段数多的版本排在前面（例如 `20.18.0` 先于 `20.18`）。
> 非数字段会被直接丢弃（例如 `1.2.0-beta` 等价于 `1.2`），因此该函数
> 只适合做展示排序，不用于精确的语义化版本判定。

### 原 L38 · 文档注释
关联代码：`pub fn sort_versions_desc(versions: &mut [RuntimeVersion]) {`

> 就地把版本列表按版本号从新到旧排序。
> 使用 [`compare_version_desc`] 的逐段数值语义，排序结果与各版本源原先
> 内联的排序代码逐字节一致。`sort_by` 是稳定排序：比较结果相等的版本
> 会保持输入顺序。

### 原 L47 · 文档注释
关联代码：`pub fn compare_versions(a: &str, b: &str) -> Ordering {`

> 比较两个版本字符串：优先按 `semver` 解析，失败时退化为字符串比较。
> 该函数只用于“谁更新”这类宽松判断，不保证对 `20.18.3` 之外的非常规
> 版本号（如 `stable`、`nightly`、`3.12.x`）有语义，此时两侧都会解析
> 失败并走字符串比较。

### 原 L90 · 行注释
关联代码：`assert_eq!(ordered, vec!["20.18.0", "20.18", "20.9"]);`

> 公共段相同时，段数更多的版本排在前面。

### 原 L99 · 行注释
关联代码：`assert_eq!(ordered, vec!["1.2.1", "1.2.0-beta"]);`

> "1.2.0-beta" 的末段不是数字，被丢弃后等价于 "1.2"。

### 原 L106 · 行注释
关联代码：`assert_eq!(compare_versions("nightly", "stable"), Ordering::Less);`

> 非 semver 版本退化为字符串比较："nightly" < "stable"。
