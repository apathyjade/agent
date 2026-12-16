# 实施计划：项目概况（分层事实 + AI 语义 + 指纹判脏懒刷新）

- 日期：2026-12-17
- 设计：`docs/design/2026-12-17-project-overview-design.md`
- 关联设计：`docs/design/2026-12-17-forced-git-workflow-design.md`（快照按分支提升 / 合并事件）
- PRD：`docs/prd/project-overview.md`（任务 0 创建）
- OpenSpec change：`openspec/changes/project-overview/`（任务 0 创建）
- 任务卡：`docs/tasks/items/project-overview.md`

> 读者假设：会写 Rust/React、但没读过本仓库。所有文件/符号/签名都写死；
> 计划没写死的地方按仓库既有风格合理选择（`cargo make` 为唯一命令入口，注释简体中文）。

## 0. 执行约定

- 每个任务 TDD：先写失败测试 → `cargo make rust-test-one <name>` 确认失败 → 最小实现 → 测试通过 → 提交。
- 分层红线：`crates/agent` 不能依赖 `features`；工具只依赖 trait，实现在 `api`，纯逻辑在 `features`。
- 注释简体中文；标识符 / 日志 / 错误 Display 英文；禁 `unwrap`/`expect`（`crates/desktop/clippy.toml`）。
- 提示词正文只能放 `crates/core/src/prompts/builtin/**`（`scripts/check-prompt-literals.mjs` 守卫）。
- 存储只写应用数据目录（`AppState.paths.data_dir`），绝不写用户仓库。
- 每阶段跑一次 `cargo make rust-test`；全部完成后跑 `cargo make ci`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`。
- 提交用本地 `commit`，**禁止 `git push`**。

## 1. 文件结构

```
crates/core/src/prompts/
  ids.rs                         修改：+ OVERVIEW_GENERATE / OVERVIEW_UPDATE
  mod.rs                         修改：BUILTIN_SOURCES 加入两个新 md
  builtin/overview/generate.md   新建
  builtin/overview/update.md     新建
crates/features/src/workspace/
  search.rs                      修改：开放忽略目录判断
  watcher.rs                     修改：删除私有 EXCLUDED_DIRS，改用统一判断
crates/features/src/overview/    新建模块（lib.rs 登记 `pub mod overview;`）
  mod.rs
  fingerprint.rs                 指纹（paths/manifests/docs）
  facts.rs                       L1 事实扫描
  store.rs                       应用数据 JSON 快照存储（按 root + branch）
  prompt.rs                      提示词组装 + 分节解析
crates/agent/src/
  lib.rs                         修改：`pub mod overview;`
  overview.rs                    新建：ProjectOverviewProvider trait 与请求/返回类型
  tools/project_overview.rs      新建：内置工具 `project_overview`
  tools/registry.rs              修改：注入 + bind_entry + category_of
  tools/base.rs                  修改：category_of 映射
crates/api/src/
  overview.rs                    新建：OverviewService（审批/单飞/退避/模型调用/合并事件）
  state.rs                       修改：构造并注入 OverviewService
  config.rs                      修改：默认启用 + schema_version 迁移到 5
crates/agent/Cargo.toml          修改：+ `async-trait`（若尚未直接依赖，参照 workspace 版本）
crates/features/Cargo.toml       修改：+ `sha2 = "0.10"`
```

## 2. 任务

### 任务 0：流程产物（PRD / OpenSpec / 任务卡）

- 新建 `docs/prd/project-overview.md`：frontmatter `status: approved`、`date: 2026-12-17`，正文摘要设计目标与已定决定，引用设计文档路径。
- 新建 `openspec/changes/project-overview/`：
  - `proposal.md`：frontmatter `grade: large`，说明变更与关联设计。
  - `design.md`：摘录设计关键决定（≥10 行，满足 `flow-check`）。
  - `tasks.md`：与本计划任务对应的 `- [ ]` 勾选项。
  - `specs/project-overview/spec.md`：工具参数/返回、指纹判脏、懒刷新、审批、存储、分支快照提升。
- 新建 `docs/tasks/items/project-overview.md`：frontmatter `type: task`、`status: 进行中`、`req: "[[prd/project-overview]]"`、`change: project-overview`、`progress: 0/N`、`id: project-overview#1`。
- 校验：`cargo make board-check` 与 `cargo make flow-check` 通过。

### 任务 1：忽略目录统一

- 文件：`crates/features/src/workspace/search.rs`、`crates/features/src/workspace/watcher.rs`。
- `search.rs`：把 `EXCLUDED_DIRS` 提升为 `pub const`（若已是 `pub(crate)` 改 `pub`），新增：
  ```rust
  pub fn is_excluded_dir(name: &str) -> bool
  ```
  （按 `EXCLUDED_DIRS` 精确匹配，另过滤 `.git`）。
- `watcher.rs:15` 删除私有 `EXCLUDED_DIRS`，遍历判断改用 `crate::workspace::search::is_excluded_dir`。行为不变。
- 测试（`search.rs` 内 `#[cfg(test)]`）：`.git`/`node_modules`/`target` 返回 true，`src`/`docs` 返回 false。
- 验证：`cargo make rust-test-one is_excluded_dir`。

### 任务 2：指纹计算（`features::overview::fingerprint`）

- 依赖：`crates/features/Cargo.toml` 加 `sha2 = "0.10"`。
- 新建 `crates/features/src/overview/mod.rs`（声明子模块）并在 `crates/features/src/lib.rs` 登记 `pub mod overview;`。
- 文件 `crates/features/src/overview/fingerprint.rs`：
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
  pub struct FileDigest {
      pub path: String,   // 相对 root 的正斜杠路径
      pub sha256: String, // 小写 hex；超大文件为 "size:<n>:mtime:<secs>"
  }

  #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
  pub struct Fingerprints {
      pub paths: String,              // 排序后全部相对路径（不含忽略目录）拼接的 sha256
      pub manifests: Vec<FileDigest>, // 递归匹配的清单/锁文件
      pub docs: Vec<FileDigest>,      // 根 AGENTS.md / README* / docs/** 文本文件
  }

  impl Fingerprints {
      /// 整份指纹的稳定摘要，用于 last_failed_fingerprint 与变更比较。
      pub fn overall(&self) -> String;
      /// 与旧指纹相比的人类可读变化信号（新增/删除路径、变动的 manifest/doc）。
      pub fn diff_summary(&self, previous: &Self) -> Vec<String>;
  }

  /// 递归扫描 root 计算指纹；不依赖 mtime（仅超大 docs 文件退化使用）。
  pub fn compute(root: &Path) -> Result<Fingerprints, AppError>;
  ```
- 规则：
  - 遍历用 `std::fs::read_dir` 递归，目录名命中 `is_excluded_dir` 跳过；不跟随符号链接。
  - `paths`：全部文件相对路径排序（`/` 分隔）后逐行拼接再 sha256；空仓库也得稳定摘要。
  - `manifests`：文件名命中常量 `MANIFEST_NAMES = ["Cargo.toml","Cargo.lock","package.json","pnpm-lock.yaml","package-lock.json","yarn.lock","pyproject.toml","requirements.txt","go.mod","go.sum","pom.xml","build.gradle","Gemfile","composer.json"]`，递归收集，逐个内容 sha256。
  - `docs`：根 `AGENTS.md`、根 `README*`、`docs/**` 下的文件（跳过忽略目录）；单个 > 512 KiB 用 `size:<n>:mtime:<secs>`，否则内容 sha256。
  - 内部 helper：`fn sha256_hex(bytes: &[u8]) -> String`、`fn sha256_file(path: &Path) -> std::io::Result<String>`。
  - 错误统一 `AppError::Io` / `AppError::Workspace`。
- 测试（`#[cfg(test)]`，临时目录自己建，不新增 dev 依赖；可用 `std::env::temp_dir().join(uuid)` 并清理）：
  1. 相同内容两次 `compute` 结果相等；
  2. 新增 `src/lib.rs` → `paths` 变化；
  3. 修改 `Cargo.toml` 内容 → `manifests` 变化而 `paths` 不变；
  4. 修改 `docs/a.md` 或根 `README.md` → `docs` 变化；
  5. `node_modules/x.js` 变化 → `Fingerprints` 完全不变；
  6. `diff_summary` 能报出变动文件名；`overall()` 对相同结构稳定。
- 验证：`cargo make rust-test-one fingerprint`。

### 任务 3：L1 事实扫描（`features::overview::facts`）

- 文件：`crates/features/src/overview/facts.rs`。
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct Facts {
      pub index: crate::workspace::indexer::CodebaseIndex,
      pub tree: String,
      pub docs: Vec<String>, // 关键文档相对路径，最多 100 条，排序
  }

  /// 实时扫描 root：CodebaseIndexer::index + build_tree(root, Some(max_depth)) + 关键文档清单。
  pub fn collect(root: &Path, max_depth: usize) -> Result<Facts, AppError>;
  /// 读取关键文档开头（每个最多 4000 字符，总上限 24000 字符），供 L2 生成。
  pub fn read_docs_excerpt(root: &Path, docs: &[String]) -> String;
  ```
- 复用：`CodebaseIndexer::index`（`workspace/indexer.rs:30` 附近，若需要 `CodebaseIndexer::new(root).index()` 按现有 API 对齐）、`build_tree(root, Some(max_depth))`（`workspace/tree.rs:63`），忽略目录用任务 1 的 `is_excluded_dir`。
- 文档筛选规则与任务 2 的 `docs` 一致（`AGENTS.md`、`README*`、`docs/**`），路径排序、截断 100。
- 截断必须按字符边界（用 `agent_core::util::truncate_chars`，禁字节切片）。
- 测试：临时目录放 `Cargo.toml`、`src/main.rs`、`README.md`、`docs/guide.md`；断言 `tree` 含 `src`、`docs` 含 `README.md` 与 `docs/guide.md`、`read_docs_excerpt` 含 README 内容且超长被字符截断。
- 验证：`cargo make rust-test-one facts`.

### 任务 4：快照存储（`features::overview::store`）

- 文件：`crates/features/src/overview/store.rs`。
- 常量：`pub const SECTION_NAMES: [&str; 5] = ["overview", "structure", "entrypoints", "conventions", "docs"];`
- 类型：
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, Default)]
  pub struct OverviewProfile {
      pub schema_version: u32,                 // 固定 1
      pub generated_at: String,                // RFC3339
      pub trigger: String,                     // "initial" | "refresh" | "promoted"
      pub generated_from_branch: Option<String>,
      pub generated_from_commit: Option<String>,
      pub fingerprints: Fingerprints,
      pub inputs_digest: String,               // L1/docs 输入摘要 sha256
      pub sections: std::collections::BTreeMap<String, String>, // 5 个固定节
      #[serde(default)] pub stale_marked: bool, // 合并事件标记
      #[serde(default)] pub change_signal: Option<String>, // 合并带回来的变更信号
      #[serde(default)] pub last_failed_fingerprint: Option<String>,
      #[serde(default)] pub failed_at: Option<String>,
      #[serde(default)] pub failed_attempts: u32,
  }

  #[derive(Debug, Clone, Serialize, Deserialize, Default)]
  pub struct BranchProfiles {
      pub schema_version: u32,
      pub root: String,
      pub branches: std::collections::BTreeMap<String, OverviewProfile>, // key = 分支名或 "*"
  }

  #[derive(Debug, Clone)]
  pub struct OverviewStore { base_dir: std::path::PathBuf }

  impl OverviewStore {
      /// `<data_dir>/project-overviews`；目录不存在时按需创建。
      pub fn new(data_dir: &Path) -> Self;
      pub fn load(&self, root: &Path) -> Result<BranchProfiles, AppError>;
      pub fn save(&self, root: &Path, profiles: &BranchProfiles) -> Result<(), AppError>;
      pub fn get(&self, root: &Path, branch: &str) -> Result<Option<OverviewProfile>, AppError>;
      /// 读-改-写整份文件（由调用方串行化，见 API 服务层锁）。
      pub fn put(&self, root: &Path, branch: &str, profile: &OverviewProfile) -> Result<(), AppError>;
      /// 会话快照指纹与当前树一致时，把 `from_branch` 提升为 `to_branch`；返回是否提升。
      /// 不一致或不存在时把 `to_branch` 标 stale_marked 并写入 change_signal，返回 false。
      pub fn on_merge(&self, root: &Path, from_branch: &str, to_branch: &str, change_signal: Option<String>) -> Result<bool, AppError>;
  }
  ```
- 文件路径：`<base_dir>/<sha256(正斜杠规范化的 root 绝对路径)>.json`；写入用同目录临时文件 + `std::fs::rename` 原子替换，失败清理临时文件。
- 分支 key：无分支用 `"*"`；`load` 遇损坏 JSON 返回 `AppError::Workspace`（不静默吞掉）。
- 测试：put/get 往返；不同 root 隔离；`on_merge` 指纹一致时提升（校验 trigger 改为 `"promoted"`、`to_branch` 指纹与 sections 来自会话）且删除源条目；指纹不一致时 `to_branch.stale_marked == true`、`change_signal` 保留、源条目保留（或按实现删除源，但不得污染目标 sections）；损坏文件报错。
- 验证：`cargo make rust-test-one overview_store`。

### 任务 5：提示词与分节解析

- `crates/core/src/prompts/ids.rs`：加 `pub const OVERVIEW_GENERATE: &str = "overview.generate";`、`pub const OVERVIEW_UPDATE: &str = "overview.update";` 并加入 `ALL` 常量数组（`ids.rs:59` 的列表末尾）。
- `crates/core/src/prompts/mod.rs`：`BUILTIN_SOURCES`（:13-41）追加
  `include_str!("builtin/overview/generate.md")` 与 `include_str!("builtin/overview/update.md")`。
- 新建 `crates/core/src/prompts/builtin/overview/generate.md`：
  frontmatter `id: overview.generate` / `title` / `category: tool` / `description`；正文要求模型只输出 5 个 Markdown 二级标题分节：`## overview`、`## structure`、`## entrypoints`、`## conventions`、`## docs`，每节简洁、不编造、看不到的信息写“未知”。
- 新建 `crates/core/src/prompts/builtin/overview/update.md`：frontmatter `id: overview.update` / `category: tool`；正文要求基于旧分节与变更信号**增量修订**，未涉及的小节原样保留，仍只输出 5 个 `##` 分节。
- 文件 `crates/features/src/overview/prompt.rs`：
  ```rust
  /// 按固定 `## <section>` 标题切分；未知标题忽略，缺失节补空串（只保留 SECTION_NAMES 中存在的节）。
  pub fn parse_sections(markdown: &str) -> std::collections::BTreeMap<String, String>;
  /// 首次生成 user prompt：L1 事实 JSON + 关键文档摘录。
  pub fn build_initial_user_prompt(facts: &Facts, docs_excerpt: &str) -> String;
  /// 增量修订 user prompt：新 L1 事实 + 旧 L2 分节 + 变更信号（含合并 changed_paths）+ 文档摘录。
  pub fn build_update_user_prompt(
      facts: &Facts,
      old_sections: &std::collections::BTreeMap<String, String>,
      change_signal: &str,
      docs_excerpt: &str,
  ) -> String;
  /// 输入摘要：facts JSON + docs_excerpt 的 sha256（写 inputs_digest）。
  pub fn inputs_digest(facts: &Facts, docs_excerpt: &str) -> String;
  ```
  （`input_digest` 可用 `fingerprint` 里的 `sha256_hex`，把它提为 `pub(crate)` 复用，避免重复实现。）
- 测试：`parse_sections` 正确切 5 节、容忍前后杂项与大小写；`build_update_user_prompt` 同时含旧节内容、变更信号与新 facts。
- 验证：`cargo make rust-test-one overview_prompt`（提示词测试放 `crates/core/src/prompts` 内测试 prompt 加载包含两个新 id 更好）。

### 任务 6：trait 与内置工具（`crates/agent`）

- 文件 `crates/agent/src/overview.rs`（`lib.rs` 加 `pub mod overview;`）：
  ```rust
  #[derive(Debug, Clone, Default, Serialize, Deserialize)]
  #[serde(deny_unknown_fields)]
  pub struct OverviewRequest {
      #[serde(default)]
      pub section: Option<String>,
      #[serde(default)]
      pub refresh: bool,
  }

  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct OverviewResponse {
      pub stale: bool,
      /// 返回的投影分节：`section=Some` 时只有该节文本，否则全部节。
      pub sections: std::collections::BTreeMap<String, String>,
      /// L1 事实（features 的 Facts 序列化后的 JSON）。
      pub facts: serde_json::Value,
      pub generated_at: Option<String>,
      pub generated_from_branch: Option<String>,
      pub generated_from_commit: Option<String>,
      /// 给调用方的提示（审批被拒、冷却中、首次生成失败等）。
      pub notice: Option<String>,
  }

  #[async_trait::async_trait]
  pub trait ProjectOverviewProvider: Send + Sync {
      /// 查询 / 刷新一个工作区分支的概况快照。
      /// — `workspace_root`：会话 worktree 或项目根（由注册表绑定）。
      /// — `trigger_session_id`：触发会话，仅用于审批归属与会话分支解析。
      /// — `gate`：审批通道；`None` 表示无法确认（按未确认处理）。
      async fn overview(
          &self,
          workspace_root: std::path::PathBuf,
          trigger_session_id: Option<String>,
          gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
          request: OverviewRequest,
      ) -> Result<OverviewResponse, String>;
  }
  ```
  （确认 `agent_llm::provider::ApprovalGate` 在 `crates/llm` 已 pub 可 import；`crates/agent/Cargo.toml` 已依赖 `agent-llm` 与 `async-trait`，若缺则补 workspace 版本。）
- 文件 `crates/agent/src/tools/project_overview.rs`：
  ```rust
  #[derive(Clone, Debug, Deserialize, JsonSchema)]
  #[serde(deny_unknown_fields)]
  pub struct ProjectOverviewArgs {
      pub section: Option<String>,
      #[serde(default)]
      pub refresh: bool,
  }

  #[derive(Clone)]
  pub struct ProjectOverview {
      pub provider: Option<Arc<dyn crate::overview::ProjectOverviewProvider>>,
      pub workspace_root: Option<std::path::PathBuf>,
      pub session_id: Option<String>,
      pub gate: Option<Arc<dyn agent_llm::provider::ApprovalGate>>,
  }
  ```
  - `impl Tool for ProjectOverview`：`NAME = "project_overview"`，`Output = String`，`Error = ToolExecutionError`。
  - `description()`：说明返回项目事实与 AI 语义概况，可用 `section` 取指定节、`refresh=true` 强制同步刷新，刷新可能请求人工确认。
  - `annotations()`：`ToolAnnotations::default().with_title("Project Overview").with_read_only(true).with_destructive(false).with_open_world(false)`（模型调用前的确认由 provider 内部显式发起，避免注册表重复弹窗）。
  - `call()`：
    1. `provided` 的 `section` 必须是 `["overview","structure","entrypoints","conventions","docs"]` 之一，否则 `ToolExecutionError::invalid_args(...)`；
    2. `provider` / `workspace_root` 缺失返回 `ToolExecutionError::other("project_overview requires a bound project workspace")`；
    3. 调 `provider.overview(root, session_id, gate, OverviewRequest { section, refresh }).await`，错误转 `ToolExecutionError::other`；
    4. `serde_json::to_string_pretty(&response)` 返回。
  - 测试（工具模块内）：用 `FakeProvider`（记录收到的参数并返回固定 `OverviewResponse`）验证透传 `section/refresh`、非法 section 报错、无 workspace 报错、输出含 `"stale"`。
- 验证：`cargo make rust-test-one project_overview`.

### 任务 7：注册表、分类与配置接线

- `crates/agent/src/tools/registry.rs`：
  - `ToolRegistry` 新增字段 `project_overview: Option<Arc<dyn crate::overview::ProjectOverviewProvider>>`，`new()` 初始化为 `None`，并注册占位工具：
    `registry.register("project_overview", into_dynamic(crate::tools::project_overview::ProjectOverview::unbound()), true);`
  - 新增 `pub fn set_project_overview_provider(&mut self, provider: Arc<dyn crate::overview::ProjectOverviewProvider>)`。
  - `bind_entry`（:427-454）`match name.as_str()` 加分支：
    ```rust
    "project_overview" => into_dynamic(crate::tools::project_overview::ProjectOverview {
        provider: self.project_overview.clone(),
        workspace_root: base.map(Path::to_path_buf),
        session_id: session_id.map(str::to_string),
        gate: self.session_gate(session_id),
    }),
    ```
    该分支在 `_ => match base` 之前，保证 `base=None` 时也能构造（工具自身返回明确错误）。
  - `ProjectOverview::unbound()` 构造全 `None` 的实例用于注册表占位目录展示。
- `crates/agent/src/tools/base.rs:34` `category_of`：加 `"project_overview" => "other"`（不改前端分类枚举，保持 `ToolManagerPage` 的 `CATEGORY_ORDER` 兼容）。
- `crates/api/src/config.rs`：
  - 默认 `enabled_tools`（:438 起的 `Vec`）追加 `"project_overview"`。
  - 迁移（:643-651 的 `schema_version` 模式）：新增
    ```rust
    if self.schema_version < 5 {
        if !self.enabled_tools.iter().any(|item| item == "project_overview") {
            self.enabled_tools.push("project_overview".to_string());
        }
        self.schema_version = 5;
    }
    ```
    放在已有 `< 4` 迁移之后、`load`/迁移调用链同一处；默认构造 `schema_version` 同步为 5（参照 :450）。
- 测试：`registry.rs` 测试用 fake provider + `tool_runtime_in(Some(&[]), Some(dir))` 断言生成运行时含 `project_overview`；`bind_entry` 绑定后 `workspace_root` 与 `session_id` 正确（可经 fake provider 记录验证，通过 `execute_in_workspace_with_session` 调用）；`category_of("project_overview") == "other"`；config 迁移测试旧 `schema_version: 4` 且已禁用 `project_overview` 不重复追加、旧配置缺失时补齐并置 5。
- 验证：`cargo make rust-test-one registry`。

### 任务 8：API 服务层 `OverviewService`（审批 / 单飞 / 退避 / 模型 / 合并事件）

- 文件 `crates/api/src/overview.rs`：
  ```rust
  /// 模型调用抽象：生产走默认模型，测试注入假实现。
  #[async_trait::async_trait]
  pub trait OverviewModel: Send + Sync {
      async fn complete(&self, prompt_id: &str, user_prompt: String) -> Result<String, String>;
  }

  pub struct DefaultOverviewModel {
      providers: Arc<Mutex<ProviderRegistry>>,
      prompts: agent_core::prompts::PromptStore,
  }

  pub struct OverviewService {
      store: agent_features::overview::store::OverviewStore,
      model: Arc<dyn OverviewModel>,
      db: Arc<Mutex<agent_core::db::Database>>,
      inflight: Mutex<HashSet<String>>,        // 单飞 key：规范化 workspace root
      store_lock: Mutex<()>,                   // 串行化 store 读改写
  }

  impl OverviewService {
      pub fn new(
          data_dir: &Path,
          providers: Arc<Mutex<ProviderRegistry>>,
          prompts: agent_core::prompts::PromptStore,
          db: Arc<Mutex<agent_core::db::Database>>,
      ) -> Arc<Self>;
      /// 测试/依赖注入构造（模型可替换）。
      pub fn with_model(...);
      /// 归档合并成功后调用：优先提升会话快照，否则把基线快照标 stale 并写入变更信号。
      pub fn on_branch_merged(
          &self,
          root: &Path,
          target_branch: &str,
          source_branch: &str,
          change_signal: Option<String>,
      ) -> Result<bool, AppError>;
  }
  ```
- 常量：`const RETRY_COOLDOWN_SECS: i64 = 600;`（失败冷却 10 分钟）；`const DEFAULT_MODEL_TIMEOUT_SECS: u64 = 180;`。
- `DefaultOverviewModel::complete`：按 `crates/api/src/workflow.rs:163-190` 模式，锁 `providers` → `default_model_id()`（空则 Err `"No default model configured"`）→ `get(mid)` → `agent_core::prompts::snapshot(&self.prompts).get(prompt_id).to_string()` → `provider.prompt(&system, &user_prompt).await`（加 `tokio::time::timeout` 超时）→ 字符串结果。
- 分支解析 `resolve_branch_key(&self, root, session_id) -> String`：
  1. `session_id` → db `get_session` → `Session.branch` 为 `Some` 用之（强制 Git 上线后新会话有 `branch`）；
  2. 否则 `agent_features::workspace::git::GitIntegration::open(root).current_branch()` 有值用之；
  3. 否则 `"*"`。
  （`Session.branch` 字段由 forced-git 计划添加；若该计划尚未合入，先以 `git.current_branch()` 为准，字段读取用条件注释标注依赖，二者按顺序合入实施。）
- `overview()` 流程（`impl ProjectOverviewProvider`）：
  1. `facts = facts::collect(&root, 2)`，`current = fingerprint::compute(&root)`；读 `old = store.get(root, branch)?`。
  2. **无 profile**：`try_approve(gate, "initial", &root, &branch).await`；未批准 → 返回 `stale: true`、L1 facts、空 sections、`notice: Some("首次生成项目概况需要确认，已跳过模型调用")`。批准 → 同步 `generate_and_store(initial)`；成功返回新 profile（`stale: false`）；失败返回 L1 + 空 sections + `stale: true` + notice。
  3. **有 profile**：
     - `is_stale = old.fingerprints != current || old.stale_marked || old.change_signal.is_some()`；
     - 不 stale 且 `!request.refresh` → 直接投影返回（`stale: false`）。
     - stale 且 `!request.refresh`：
       - 若命中冷却（`old.last_failed_fingerprint == Some(current.overall())` 且 `failed_at` 距今 < 600s）→ 返回 L1 + old sections + `stale: true` + notice `"上次刷新失败，冷却中"`，不审批不触发；
       - 否则 `try_approve(gate, "refresh", ...)`；未批准 → 返回 L1 + old sections + `stale: true` + notice；批准 → 尝试获取单飞（`inflight.insert(key)` 成功才 spawn，失败说明已有刷新在进行，不重复 spawn）→ `tokio::spawn` 后台执行 `refresh_task(root, branch, current, old)`（独立于触发会话，使用默认模型；完成后释放单飞）；本次立即返回 L1 + old sections + `stale: true` + `notice: Some("检测到项目变化，已开始后台刷新；本次返回旧语义概况")`。
     - `request.refresh == true`（或首次 + refresh）：必须批准后同步 `generate_and_store`（`refresh` 触发器；即使指纹未变也强制重生成），返回结果；失败则更新失败字段并返回 L1 + old sections + `stale: true` + notice。
  4. `section` 过滤：只投影返回的 `sections`：`Some(s)` 时 `BTreeMap::from([(s, sections.get(s).cloned().unwrap_or_default())])`；全量返回全部 5 节。
- `try_approve`：
  ```rust
  async fn try_approve(&self, gate: Option<Arc<dyn ApprovalGate>>, kind: &str, root: &Path, branch: &str) -> bool
  ```
  `gate` 为 `None` → `false`；否则 `gate.request(&format!("project-overview-{}", uuid::Uuid::new_v4()), "project_overview", &json!({"kind": kind, "workspace": root, "branch": branch}), "生成或刷新项目概况需要调用模型，请确认").await`。
- `generate_and_store(root, branch, current, old, trigger, signal)`：
  - `facts::collect` + `read_docs_excerpt` + 选择 prompt id：`old.is_some()` 用 `OVERVIEW_UPDATE` 与 `build_update_user_prompt(facts, &old.sections, &signal, &excerpt)`，否则 `OVERVIEW_GENERATE` 与 `build_initial_user_prompt`；
  - 调 `self.model.complete(prompt_id, user_prompt).await`；
  - `parse_sections(&output)`，`overview` 节为空则视为失败；
  - 构造新 `OverviewProfile`（`schema_version: 1`、`generated_at: now`、`trigger`、`generated_from_branch: Some(branch)`、`generated_from_commit: git head`（无则 None）、`fingerprints: current`、`inputs_digest`、`sections`、失败字段清空、`stale_marked: false`、`change_signal: None`）；
  - 加 `store_lock` 后 `store.put`；失败路径：若 old 存在，更新 `last_failed_fingerprint = Some(current.overall())`、`failed_at = now`、`failed_attempts += 1` 并 `put` 保留旧 sections。
- `on_branch_merged`：加 `store_lock` 调 `store.on_merge(root, source_branch, target_branch, signal)`；返回是否提升（用于日志）。
- `crates/api/src/state.rs`：
  - `AppState` 加 `pub overview: Arc<OverviewService>`。
  - 构造顺序：`db_arc` 建好后、`tools_arc` 之前需要 overview → 把 `db_arc` 构造提前（当前 :190 在 registry 之后，移到 registry 之前即可，无循环）；`let overview = crate::overview::OverviewService::new(&paths.data_dir, providers_arc.clone(), prompts.clone(), db_arc.clone());`；registry 加 `registry.set_project_overview_provider(overview.clone());`；结构体初始化填 `overview`。
  - `crates/api/src/lib.rs`（或 `main` 模块表）登记 `pub mod overview;`。
  - `OverviewService::on_branch_merged` 留给 forced-git 归档流程调用。
- 测试（`crates/api/src/overview.rs` 内或 `crates/api/tests/overview.rs`）：用 `FakeModel`（返回固定 5 节 / 可配置失败）+ `FakeGate`（可配置批准/拒绝）+ 临时 `data_dir` 与 `workspace root`：
  1. 首次拒绝审批 → 无 profile 文件、响应 `stale: true`、sections 空、notice 非空；
  2. 首次批准 → 同步生成、sections 5 节、文件落 `<data_dir>/project-overviews/`；
  3. 改一个源码路径后再查 → `stale: true` 且返回旧 sections；等待后台任务（用 `tokio::sync::Notify` 或轮询 store 至多 2s）后再次查询 → `stale: false` 且 `FakeModel` 收到 `overview.update`；
  4. 后台刷新期间再次调用 → `FakeModel` 只被调用一次（单飞）；
  5. 失败重试：`FakeModel` 失败 → 写入失败字段；同指纹再次调用不审批不重试；改指纹后再调用会重试；
  6. `refresh: true` 且指纹未变 → 审批后同步生成且 `FakeModel` 收到 `overview.generate` 或 `update`（按存在旧 profile 走 update）；
  7. `section: Some("structure")` → 只含 `structure`；
  8. `on_branch_merged`：会话分支快照指纹 == 合并后当前树 → 基线提升（`trigger == "promoted"`），否则基线 `stale_marked` 且 `change_signal` 带传入信号；
  9. 无 workspace root（工具层）已由任务 6 覆盖。
- 验证：`cargo make rust-test-one overview_service` + `cargo make rust-test-one-pkg api overview`。

### 任务 9：集成验证与文档收尾

- `cargo make rust-test` 全量通过；`cargo make rust-clippy` 无警告。
- `cargo make docs-check`（中文注释、IPC 文档）；`cargo make board-check`、`cargo make flow-check` 通过。
- 勾选 `openspec/changes/project-overview/tasks.md`；任务卡 `progress` 更新为 `N/N`、`status: 待验收`、`verified: <本地提交 sha>`（`cargo make board-check` 校验）。
- 更新 `docs/tasks/items/project-overview.md` 说明实现落点与验证命令结果。

## 3. Review Focus

- 指纹不读全仓内容、不依赖 mtime（超大 docs 文件除外），忽略目录与 watcher 共用一份常量。
- 所有 L2 模型调用前必过审批；拒绝 / 未确认只返回 L1 + `stale: true` + notice，不调模型。
- 后台刷新任务不拿触发会话的资源；单飞按 workspace root；失败冷却只对同一指纹生效，指纹再变立即重试。
- 存储只写 `data_dir`；按 root + branch 分区；提升/标 stale 不丢失基线旧 sections。
- `crates/agent` 不出现对 `features` 的依赖；无 workspace 绑定时工具返回明确错误。
- 提示词正文全部在 `crates/core/src/prompts/builtin/overview/`，代码只用 ids 常量。
