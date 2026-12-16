# 实施计划：强制 Git 版本管理与会话分支工作流

- 日期：2026-12-17
- 设计：`docs/design/2026-12-17-forced-git-workflow-design.md`
- 关联设计：`docs/design/2026-12-17-project-overview-design.md`（合并事件 → 概况快照）
- PRD：`docs/prd/forced-git-workflow.md`（任务 0 创建）
- OpenSpec change：`openspec/changes/forced-git-workflow/`（任务 0 创建）
- 任务卡：`docs/tasks/items/forced-git-workflow.md`

> 读者假设：会写 Rust/React、但没读过本仓库。所有文件/符号/签名都写死；
> 计划没写死的地方按仓库既有风格合理选择（`cargo make` 为唯一命令入口，注释简体中文）。

## 0. 执行约定

- 每个任务 TDD：先写失败测试 → `cargo make rust-test-one <name>`（或 `rust-test-one-pkg` / `server-test` / `ui-test-one`）确认失败 → 最小实现 → 测试通过 → 本地提交。
- 依赖顺序：本计划可独立于 `project-overview` 计划实施；若 `project-overview` 已合入，归档成功须调用 `state.overview.on_branch_merged(...)` 并发出 `branch_merged` 事件；若未合入，`branch_merged` 事件仍必须发出，概况衔接以事件/预留调用点为先（`state.overview` 字段存在时调用）。
- 注释简体中文；标识符 / 日志 / 错误 Display 英文；禁 `unwrap`/`expect`。
- 分层红线：`crates/agent` 不依赖 `features`；`crates/features` 不依赖 `api`。
- **AI 禁止主动 `git push`**：`project.git_push` 只由用户点击触发；测试中不执行真实远端推送（用本地 bare 仓库夹具或 mock 命令）。
- 每阶段跑 `cargo make rust-test`；全部完成后 `cargo make ci`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`。

## 1. 文件结构

```
crates/core/src/db/
  models.rs                     修改：Session 加 base_branch/base_commit/branch/worktree_path
  session_repo.rs               修改：SQL 列、create_session、set_git_binding、子会话继承
  repository.rs                 修改：migrate_tables 加 4 列
crates/features/src/workspace/
  git.rs                        修改：写操作（git2 读/提交 + git CLI worktree/merge/pull/push）
crates/api/src/
  session.rs                    修改：resolve_workspace、创建绑定项目+worktree、归档合并、删除守卫、归档只读
  project.rs                    修改：项目/会话 Git 接口
  lib.rs                        修改：如需要，登记新模块（无新模块则不动）
crates/protocol/src/
  methods.rs                    修改：新增 RPC 方法常量
  events.rs                     修改：新增 BRANCH_MERGED 常量
crates/server/src/
  methods/project.rs            修改：Git RPC handler
  methods/session.rs            修改：create/archive/delete/preflight 参数与返回
  dispatch.rs                   修改：路由新常量
crates/desktop/frontend/src/
  types/index.ts                修改：Session Git 字段与 Git 类型
  api/management.ts             修改：项目 Git 包装
  api/session.ts                修改：会话 Git / 归档 / 删除包装
  store/gitSlice.ts             新建：Git 状态与操作
  store/lifecycleSlice.ts       修改：归档返回合并结果，移除/禁用 unarchive
  store/index.ts                修改：组合 gitSlice
  components/management/ProjectGitBar.tsx      新建
  components/management/ProjectDetailPanel.tsx 修改：挂载 Git 状态条
  components/chat/SessionGitBadge.tsx          新建
  components/ChatArea.tsx       修改：工具栏挂载分支徽标与归档/放弃按钮
  components/Sidebar.tsx        修改：归档走合并流程、删除走强确认
  components/management/__tests__/ProjectGitBar.test.tsx  新建
  components/chat/__tests__/SessionGitBadge.test.tsx      新建
```

## 2. 任务

### 任务 0：流程产物（PRD / OpenSpec / 任务卡）

- 新建 `docs/prd/forced-git-workflow.md`：frontmatter `status: approved`、`date: 2026-12-17`，摘要强制 Git、worktree、归档合并、删除守卫、页面按钮与 AI 不 push 约束，引用设计文档。
- 新建 `openspec/changes/forced-git-workflow/`：`proposal.md`（`grade: large`）、`design.md`（≥10 行）、`tasks.md`（可勾项对应本计划）、`specs/forced-git-workflow/spec.md`。
- 新建 `docs/tasks/items/forced-git-workflow.md`：frontmatter `type: task`、`status: 进行中`、`req: "[[prd/forced-git-workflow]]"`、`change: forced-git-workflow`、`progress: 0/N`、`id: forced-git-workflow#1`。
- 校验：`cargo make board-check`、`cargo make flow-check` 通过。

### 任务 1：会话表 Git 字段与迁移

- `crates/core/src/db/models.rs`（`Session` 结构，摘要位于 `crates/core/src/db/models.rs:65-106` 附近）：新增 4 个字段（`#[serde(default)]` 便于旧前端/旧数据）：
  ```rust
  #[serde(default)]
  pub base_branch: Option<String>,
  #[serde(default)]
  pub base_commit: Option<String>,
  #[serde(default)]
  pub branch: Option<String>,
  #[serde(default)]
  pub worktree_path: Option<String>,
  ```
- `crates/core/src/db/repository.rs`：`migrate_tables` 按既有 aid 模式（:769-784）为旧库追加 4 列：
  `ALTER TABLE sessions ADD COLUMN base_branch TEXT`、`base_commit TEXT`、`branch TEXT`、`worktree_path TEXT`；列已存在则跳过（复用现有列检测 helper）。
- `crates/core/src/db/session_repo.rs`：
  - `create_session`（:20-27）：列清单与 `params!` 增加 4 列，下标顺延；所有 `SELECT ... FROM sessions`（包括 `get_session`、`list_sessions`、`child_sessions` :84、`list_archived_sessions` 等）补齐列并映射到 `Session` 新字段；
  - `create_subagent_session`（:34-79）：子会话继承父会话的 `base_branch`、`base_commit`、`branch`、`worktree_path`（共享父 worktree，不另建分支）；
  - 新增 `pub fn set_session_git_binding(&self, id: &str, branch: Option<&str>, base_branch: Option<&str>, base_commit: Option<&str>, worktree_path: Option<&str>) -> Result<()>`（UPDATE 4 列 + `updated_at`）。
- 全仓 `Session { ... }` 字面量补齐新字段（编译器定位：`crates/api/src/session.rs`、`crates/api/src/intent_plan.rs:1697`、`crates/api/tests/**`、`crates/core/src/db/**` 测试夹具）。
- 测试（`crates/core/src/db` 内）：
  1. 新库创建会话后读写 4 字段往返一致；
  2. 旧库（建表后手动 `ALTER TABLE sessions DROP COLUMN` 不可靠，改为直接创建不含 4 列的旧表 schema）启动迁移后列存在且旧行字段为 `None`；
  3. `create_subagent_session` 继承父会话 4 字段；`project_id` 仍继承。
- 验证：`cargo make rust-test-one-pkg core session_repo`（或对应测试名）。

### 任务 2：`features` Git 写操作

- 文件：`crates/features/src/workspace/git.rs`。选型：**读状态/日志/diff 与提交用 git2；worktree / merge / pull / push / 分支切换用系统 `git` CLI 封装**（保证 merge 冲突与 abort、credential helper 可靠）。
- 新增类型（`Serialize, Deserialize`）：
  ```rust
  #[derive(Debug, Clone, Serialize, Deserialize, Default)]
  pub struct GitStatusInfo {
      pub initialized: bool,
      pub branch: Option<String>,
      pub head: Option<String>,
      pub dirty_count: usize,
      pub has_remote: bool,
      pub ahead: usize,
      pub behind: usize,
  }

  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub struct BranchInfo {
      pub name: String,
      pub is_current: bool,
      pub is_remote: bool,
  }

  #[derive(Debug, Clone, Serialize, Deserialize)]
  pub enum MergeOutcome {
      MergeCommit { merge_commit: String },
      FastForward { merge_commit: String },
      UpToDate { head: String },
      Conflict { paths: Vec<String> },
  }
  ```
- `impl GitIntegration`（现有 `open` :56、`is_repo` :64 等保留）：
  - 字段增加 `root: Option<PathBuf>`：`open(path)` 时从 `repo.workdir()`（或 `.git` 的 parent）记录 CLI 工作目录；非仓库为 `None`。
  - 只读（git2）：`Status` 汇总 `pub fn status_summary(&self) -> Result<GitStatusInfo>`（遍历 `status()` 计 `dirty_count`；`current_branch()`；`head()`；`has_remote` 看 `repo.remotes()?.len() > 0`；`ahead/behind` 用当前分支 upstream 的 `graph_ahead_behind`，无 upstream 为 0 或 `graph_ahead_behind` 失败时 0）；`List` `pub fn list_branches(&self) -> Result<Vec<BranchInfo>>`（`repo.branches(None)` 排除 `refs/remotes/*` 之外标 `is_remote`，当前分支标 `is_current`）。
  - `pub fn is_dirty(&self) -> Result<bool>`、`pub fn dirty_files(&self) -> Result<Vec<String>>`（复用 `status()` 的 path 列表）。
  - `pub fn commit_all(&self, message: &str) -> Result<Option<String>>`：`git2` index `add_all(["*"])`；若与 HEAD 树无变化返回 `Ok(None)`；用 `repo.signature()`（缺 `user.name`/`user.email` 时返回 `AppError::Workspace("git identity not configured: ...")`）；`repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&head_commit])`；返回 `Some(oid.to_string())`。
  - 新增顶层 `pub fn init_repo(root: &Path, initial_message: &str) -> Result<String>`：`git2::Repository::init_opts(root, RepositoryInitOptions::new().initial_head("main"))`（已初始化则直接返回当前 HEAD）；`commit_all(initial_message)` 必须产生提交（空目录时可创建空树提交：`repo.treebuilder(None)?.write()?` + 无父提交），返回提交 sha。等价 CLI 效果：`git init -b main` + `git add -A` + 首次提交，不改任何已有文件内容。
  - CLI helper（私有）：
    ```rust
    fn run_git(&self, args: &[&str]) -> Result<GitCommandOutput> // Command::new("git").arg("-C").arg(root).args(args)，禁止拼 shell 字符串
    ```
    `GitCommandOutput { pub success: bool, pub stdout: String, pub stderr: String }`。
  - `pub fn create_worktree(&self, path: &Path, branch: &str, base_commit: &str) -> Result<()>`：`run_git(&["worktree","add","-b",branch,path_str,base_commit])`，失败返回 `AppError::Workspace(stderr)`；`path` 父目录先 `create_dir_all`。
  - `pub fn remove_worktree(&self, path: &Path) -> Result<()>`：`["worktree","remove","--force",path_str]`，随后 `["worktree","prune"]`；目录不存在视为成功。
  - `pub fn delete_branch(&self, branch: &str) -> Result<()>`：`["branch","-D",branch]`；分支不存在（stderr 含 "not found"）视为成功。
  - `pub fn merge_branch(&self, branch: &str) -> Result<MergeOutcome>`：
    1. `["merge","--no-edit",branch]`；
    2. 成功且 stdout 含 "Already up to date" → `UpToDate { head: current_head }`；stdout 含 "Fast-forward" → `FastForward { merge_commit: head }`；否则 `MergeCommit { merge_commit: head }`（`head` 用 git2 取 `HEAD`）；
    3. 失败：用 `["diff","--name-only","--diff-filter=U"]` 取冲突路径（失败则空），执行 `["merge","--abort"]` 回滚，返回 `Ok(MergeOutcome::Conflict { paths })`；其他失败返回 `Err(Workspace(stderr))`。
  - `pub fn create_branch(&self, name: &str) -> Result<()>`（`["branch", name]`）、`pub fn switch_branch(&self, name: &str) -> Result<()>`（`["checkout", name]`）、`pub fn pull(&self) -> Result<String>`（`["pull","--ff-only"]`）、`pub fn push(&self) -> Result<String>`（`["push"]`）——均返回 stdout 或错误 stderr。
  - `pub fn changed_paths_between(&self, from: &str, to: &str) -> Result<Vec<String>>`：`repo.diff_tree_to_tree(from_tree, to_tree, None)` 收集 delta 新/旧路径并去重排序。
- 测试（`crates/features/tests/` 或模块内，临时目录 + `git2::Repository::init` 夹具；测试夹具需 `config().set_str("user.name","Test")` / `user.email`）：
  1. `init_repo` 对空目录产生 `main` 分支与首次提交；对已有文件目录提交全部文件且内容不变；重复调用幂等；
  2. 有未提交文件 → `is_dirty == true`、`dirty_files` 含该文件；`commit_all` 后返回 `Some(sha)`，再次 `commit_all("x")` 返回 `None`；
  3. `create_worktree` 后 worktree 目录存在且 `branch == branch`、`head == base_commit`；主仓库 `list_branches` 含新分支；
  4. 在 worktree 提交后主仓库 `merge_branch` 返回 `FastForward` 或 `MergeCommit`，主工作区文件出现改动；`remove_worktree` + `delete_branch` 清理干净；
  5. 冲突夹具（同一文件两边修改）→ `merge_branch` 返回 `Conflict { paths }` 且主仓库 `status_summary().dirty_count == 0`（已 abort，无 MERGE_HEAD）；
  6. `changed_paths_between` 返回改动路径。
- 验证：`cargo make rust-test-one git_`（按实际测试名）。

### 任务 3：工作区根按会话 worktree 解析

- `crates/api/src/session.rs`：
  - `resolve_workspace`（:2591-2635）：在查项目路径之前，若 `inputs.session.worktree_path` 为 `Some(p)` 且 `Path::new(p).is_dir()` 直接返回 `Some(p)`；否则保持现有优先级（项目路径 → `default_workspace` → 兜底）。子会话已复制父会话 `worktree_path`，无需额外分支。旧会话字段为 `None` 走原逻辑。
  - `decompose_with_session_traced`（:2162-2169）的 `project_root`：优先 `session.worktree_path`（存在且目录存在），否则项目路径。
  - 工具运行时已用 `turn.workspace`（`session.rs:3033,3081`）注入 `ToolRegistry` base，因此文件工具 / shell / `project_overview` 自动落在 worktree，无需改 registry。
  - shell 审批路径信任根沿用 `base.or(self.root)`（`registry.rs:744`），自动跟随 worktree。
- 测试（`crates/api/tests/` 或 `session.rs` 内）：临时项目根 + 临时 worktree 目录，构造含 `worktree_path` 的会话，断言解析结果等于 worktree 而非项目根；无 `worktree_path` 时等于项目根；`worktree_path` 目录不存在时回退项目根。
- 验证：`cargo make rust-test-one workspaces_follow_session_worktree`。

### 任务 4：会话创建强制绑定项目 + 初始化 worktree/分支

- `crates/api/src/session.rs` `create_session`（:274-318）：
  - 参数 `project_id: Option<String>` 保留签名兼容测试，但函数入口强制校验：`let project_id = project_id.ok_or_else(|| AppError::InvalidInput("session must bind a project".into()))?;`
  - 在锁 db 之前完成 Git 准备：
    1. 查项目：`db.get_project(&project_id)`（锁 db 短临界区）不存在 → `AppError::NotFound`；
    2. `let project_path = PathBuf::from(&project.path)`；`let git = GitIntegration::open(&project_path)?;` 若 `!git.is_repo()` → `Err(AppError::Workspace("project git not initialized; run project.git_init first".into()))`；
    3. `let base_branch = git.current_branch()?.ok_or_else(|| AppError::Workspace("cannot resolve current branch".into()))?;`；`let base_commit = git.head()?.ok_or_else(|| AppError::Workspace("repository has no commits".into()))?;`；
    4. 生成会话 id 后 `let branch = format!("ai/{id}");`、`let worktree_path = state.paths.data_dir.join("worktrees").join(&project_id).join(&id);`；
    5. `git.create_worktree(&worktree_path, &branch, &base_commit)?;`；
    6. 落库：`Session { base_branch: Some(base_branch), base_commit: Some(base_commit), branch: Some(branch), worktree_path: Some(worktree_path.to_string_lossy().into_owned()), ... }`；落库失败则 best-effort `git.remove_worktree` + `delete_branch` 后返回错误；
  - 子代理会话创建走 `create_subagent_session`，不经过本函数，已在任务 1 继承字段。
- `crates/server/src/methods/session.rs:12` `create_session` handler：`project_id` 必填（`required_str(params, "project_id")?`）并传给 api 函数；错误按现有 `RpcError` 映射。
- 前端新会话入口：找到 `api/session.ts` 的 `createSession` 调用方（侧栏/新会话组件），若 `activeProjectId` 为空则不发请求并提示选择或创建项目；调用前若项目未初始化 Git，弹确认框并调 `project.gitInit` 后再创建（见任务 5/8）。
- 测试（`crates/server/tests/` 或 `crates/api/tests/`）：
  1. `project_id = None` → 返回 `InvalidInput`，不落库；
  2. 项目目录非 Git 仓库 → 返回 `Workspace("project git not initialized ...")`，不落库；
  3. 已初始化项目 → 创建成功，`session.branch == format!("ai/{}", id)`、`base_branch`/`base_commit` 等于项目当前值、`worktree_path` 下存在目录且该 worktree 当前分支为会话分支；
  4. 子代理会话（`create_subagent_session`）与父会话 `branch`/`worktree_path` 相同。
- 验证：`cargo make rust-test-one-pkg api create_session` + `cargo make server-test`。

### 任务 5：项目 Git 接口与初始化确认

- `crates/api/src/project.rs` 新增：
  ```rust
  pub struct SessionGitStatus {
      pub branch: Option<String>,
      pub base_branch: Option<String>,
      pub base_commit: Option<String>,
      pub worktree_path: Option<String>,
      pub dirty_files: Vec<String>,
      pub unmerged_commits: usize, // base_commit..HEAD 的提交数（无 worktree 时为 0）
      pub archived: bool,
  }

  pub async fn project_git_status(state: &AppState, project_id: &str) -> Result<GitStatusInfo>;
  pub async fn init_project_git(state: &AppState, project_id: &str) -> Result<GitStatusInfo>;
  pub async fn project_git_branches(state: &AppState, project_id: &str) -> Result<Vec<BranchInfo>>;
  pub async fn project_git_log(state: &AppState, project_id: &str, limit: Option<usize>) -> Result<Vec<CommitInfo>>;
  pub async fn project_git_commit(state: &AppState, project_id: &str, message: String) -> Result<Option<String>>;
  pub async fn project_git_create_branch(state: &AppState, project_id: &str, name: String) -> Result<()>;
  pub async fn project_git_switch_branch(state: &AppState, project_id: &str, name: String) -> Result<()>;
  pub async fn project_git_delete_branch(state: &AppState, project_id: &str, name: String) -> Result<()>;
  pub async fn project_git_pull(state: &AppState, project_id: &str) -> Result<String>;
  pub async fn project_git_push(state: &AppState, project_id: &str) -> Result<String>;
  pub async fn session_git_status(state: &AppState, session_id: &str) -> Result<SessionGitStatus>;
  ```
- 行为要点：
  - `project_git_status`：`GitIntegration::open(project.path)` 调 `status_summary()`；非仓库返回 `GitStatusInfo { initialized: false, ..Default }`。
  - `init_project_git`：`init_repo(&project.path, "chore: initial commit")`；已初始化幂等返回状态；失败不吞错误。`project_git_commit` 空消息返回 `InvalidInput`。
  - `project_git_switch_branch`：主工作区 dirty 且目标分支不同 → `Err(AppError::Workspace("working tree has uncommitted changes; commit or stash them manually first"))`（不自动 stash）。
  - `project_git_push`：只由用户点击触发，API 不做任何自动调用；前端点击前二次确认。
  - `session_git_status`：读会话；若 `worktree_path` 存在且目录存在，用 `GitIntegration::open(worktree)` 读 `dirty_files`、`unmerged_commits`（git2 `revwalk` 统计 `base_commit..branch` 的提交数，或 `["rev-list","--count", format!("{base}..HEAD")]`）；否则返回字段 `None`/空。
- 测试：临时项目目录：
  1. 未初始化 → `project_git_status.initialized == false`；`init_project_git` 后 `initialized == true`、`branch == Some("main")`、`head.is_some()`；已有文件仍存在；
  2. 提交接口：写入文件 → `project_git_commit("msg")` 返回 `Some(sha)` 且 `dirty_count == 0`；空消息报错；
  3. 分支：创建 / 切换 / 删除；dirty 时切换被拒；
  4. `session_git_status` 对带 worktree 的会话返回分支与基线，未提交改动可见。
- 验证：`cargo make rust-test-one-pkg api project_git`。

### 任务 6：归档并合并流程与会话终态

- `crates/api/src/session.rs`：
  - 新增结果类型（`Serialize, Deserialize`）：
    ```rust
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(tag = "status", rename_all = "snake_case")]
    pub enum ArchiveOutcome {
        Merged { target_branch: String, base_commit: String, merge_commit: String, changed_paths: Vec<String> },
        FastForwarded { target_branch: String, base_commit: String, merge_commit: String, changed_paths: Vec<String> },
        NothingToMerge { target_branch: String },
        Conflict { paths: Vec<String>, message: String },
        Legacy { archived: bool },
    }
    ```
  - `pub async fn archive_session(state: &AppState, id: String, commit_message: Option<String>) -> Result<ArchiveOutcome>`（替换 :385 旧实现）：
    1. 读会话；不存在 → `NotFound`；`archived == true` → `Err(AppError::InvalidInput("session already archived".into()))`；
    2. 无 `worktree_path` / `branch`（旧会话）→ `db.set_session_archived(&id, true)?`，返回 `Legacy`；
    3. 读项目路径；worktree 目录存在且有未提交改动：`let msg = commit_message.filter(|m| !m.trim().is_empty()).unwrap_or_else(|| format!("session: {} ({})", session.title, session.id));` 调 worktree `git.commit_all(&msg)?`；
    4. **预检主工作区**（在 merge 前）：主仓库 `git.current_branch()? != Some(base_branch.clone())` → `Err(AppError::Workspace("main workspace is not on base branch ...; switch back before archiving"))`；`git.is_dirty()? == true` → `Err(AppError::Workspace("main workspace has uncommitted changes; commit or stash them manually before archiving"))`；
    5. 在 worktree 上判断是否有提交：`changed_paths_between(base_commit, HEAD)` 为空且主仓库 HEAD 仍等于 `base_commit` 且分支头未前进 → `NothingToMerge`：清理 worktree + 删分支 + `set_session_archived(true)` 返回；
    6. 主仓库 `git.merge_branch(&branch)?`：
       - `Conflict { paths }` → **不删分支/worktree、不标归档**，返回 `ArchiveOutcome::Conflict { paths, message: "合并冲突，已回滚主工作区；会话分支与 worktree 保留，请手动解决后重试" }`；
       - `UpToDate` → 视为 `NothingToMerge` 之外的空合并：按 `Merged`/`NothingToMerge` 处理（若有 changed_paths 按成功）；
       - `MergeCommit` / `FastForward` → 取 `merge_commit`、`changed_paths = changed_paths_between(base_commit, merge_commit)`；
    7. 事件：通过 `state.events` 发 `agent_protocol::events::BRANCH_MERGED`（名称 `"branch_merged"`），payload：
       `{ "target_branch": target, "source_branch": branch, "base_commit": base_commit, "merge_commit": merge_commit, "changed_paths": changed_paths }`（`agent_core::events::emit_serde`，session 归属为空）。
    8. 概况衔接：若 `state` 有 `overview` 服务（`project-overview` 已合入），调用 `state.overview.on_branch_merged(project_root, &target_branch, &branch, Some(signal))`，`signal` 为 `format!("merged {} into {} ({}): {}", branch, target, short_sha, changed_paths.join(", "))` 的截断文本；
    9. 清理：`git.remove_worktree(&worktree_path)?`（失败仅 log::warn，不阻断归档）、`git.delete_branch(&branch)?`；`db.set_session_archived(&id, true)?`；
    10. 返回 `FastForwarded` 或 `Merged`。
  - `unarchive_session`（:391-394）：一律返回 `Err(AppError::InvalidInput("archived sessions are read-only; start a new session from the current base branch".into()))`；归档即终态。
  - 归档只读：在发送消息入口（`send_message` / 回合启动处，`crates/api/src/session.rs` 中创建 turn 前）加检查：`if session.archived { return Err(AppError::InvalidInput("session is archived and read-only".into())); }`。
- `crates/server/src/methods/session.rs`：
  - `archive_session` handler：接收可选 `commit_message`（`params.get("commit_message").and_then(Value::as_str)`），返回 `ArchiveOutcome` 的 JSON；
  - `unarchive_session` 保持路由但透传错误；`send_message` 透传只读错误。
- `crates/protocol/src/events.rs`：新增 `pub const BRANCH_MERGED: &str = "branch_merged";`（按该文件现有命名/注释风格）。
- 测试（`crates/api/tests/` 或 `session.rs` 模块测试，临时仓库夹具）：
  1. 正常路径：会话 worktree 改文件 → 归档（带 message）→ worktree 提交含 message，主分支前进、文件出现、合并后主工作区 clean；返回 `Merged`/`FastForwarded` 含 `merge_commit` 与 `changed_paths`；worktree 目录移除、`ai/<id>` 分支删除、会话 `archived == true`；发出 `branch_merged` 事件（用记录型 `EventSink` 断言 payload 字段）；
  2. 无改动会话归档 → `NothingToMerge`，会话归档，无新提交；
  3. 主工作区不在 `base_branch` → 报错，worktree/分支/会话状态不变；
  4. 主工作区 dirty → 报错，不自动 stash，状态不变；
  5. 冲突：另开会话制造与基线冲突的修改 → 返回 `Conflict { paths }`，主工作区仍然 clean 且停原分支，会话未归档、worktree 与分支保留；
  6. `unarchive_session` 返回错误；已归档会话 `send_message` 返回只读错误；
  7. 旧会话（无 worktree 字段）归档 → `Legacy`，只标 archived。
- 验证：`cargo make rust-test-one-pkg api archive` + `cargo make server-test`。

### 任务 7：删除 / 放弃会话强确认守卫

- `crates/api/src/session.rs`：
  - 新增 `pub async fn session_delete_risk(state: &AppState, id: &str) -> Result<SessionDeleteRisk>`：
    ```rust
    #[derive(Debug, Clone, Serialize, Deserialize, Default)]
    pub struct SessionDeleteRisk {
        pub dirty_files: Vec<String>,
        pub unmerged_commits: usize,
        pub has_worktree: bool,
    }
    ```
    复用任务 5 的会话 worktree 检查（dirty 文件列表 + `base_commit..HEAD` 提交数；无 worktree 或目录不存在则全空）。
  - `delete_session(state, id, force: bool)`（修改 :413 签名）：先取 risk；若 `(dirty_files 非空 || unmerged_commits > 0) && !force` → `Err(AppError::InvalidInput("session has uncommitted changes or unmerged commits; confirmation required".into()))`；
  - force 或无需确认时：若 worktree 存在：`remove_worktree`（失败 log::warn 后 `fs::remove_dir_all` 兜底）、`delete_branch`；再执行原 db 删除（`db.delete_session` 及其消息清理保持现状）；返回 `()`。
- `crates/server/src/methods/session.rs`：`delete_session` 读取 `force`（默认 `false`）传给 api；新增 `SESSION_DELETE_PREFLIGHT` handler 返回 `SessionDeleteRisk`。
- 测试：
  1. worktree 有未提交改动、`force=false` → 返回 `InvalidInput`，会话与目录、分支均未删除；`force=true` → 删除成功，worktree 目录与分支不存在；
  2. 有未合并提交（已提交未归档）、`force=false` → 拒绝；`force=true` → 删除；
  3. 干净且无提交 → `force=false` 直接删除；
  4. `session_delete_risk` 返回正确 dirty_files 与 unmerged_commits。
- 验证：`cargo make rust-test-one-pkg api delete_session`。

### 任务 8：Server RPC 协议与路由

- `crates/protocol/src/methods.rs`：新增常量（命名跟随现有 `PROJECT_CHANGES` 风格）：
  `PROJECT_GIT_STATUS = "project.git_status"`、`PROJECT_GIT_INIT = "project.git_init"`、`PROJECT_GIT_BRANCHES = "project.git_branches"`、`PROJECT_GIT_LOG = "project.git_log"`、`PROJECT_GIT_COMMIT = "project.git_commit"`、`PROJECT_GIT_BRANCH_CREATE = "project.git_branch_create"`、`PROJECT_GIT_BRANCH_SWITCH = "project.git_branch_switch"`、`PROJECT_GIT_BRANCH_DELETE = "project.git_branch_delete"`、`PROJECT_GIT_PULL = "project.git_pull"`、`PROJECT_GIT_PUSH = "project.git_push"`、`SESSION_GIT_STATUS = "session.git_status"`、`SESSION_DELETE_PREFLIGHT = "session.delete_preflight"`。
- `crates/server/src/methods/project.rs`：新增与常量对应的 `pub async fn project_git_status(state: &AppState, params: &Value) -> Result<Value, RpcError>` 等 handler（模式同 :55-61 `project_changes`：`required_str(params, "project_id")?` → 调 api → `serde_json::to_value`）。`project_git_commit` 读 `message`；分支操作读 `name`；`project_git_log` 读可选 `limit`。
- `crates/server/src/methods/session.rs`：新增 `session_git_status`、`session_delete_preflight` handler；更新 `create_session`（project_id 必填）、`archive_session`（可选 commit_message）、`delete_session`（可选 force）。
- `crates/server/src/dispatch.rs`：按现有 `PROJECT_CHANGES` 路由（:267-269）添加所有新常量的 match 分支，调用对应 handler。
- `crates/server/src/methods/mod.rs` / `lib.rs`：如有 re-export 清单，补齐。
- 测试：`crates/server/tests/` 用 daemon 测试夹具（参考已有测试）调用 `project.git_status` / `project.git_init` 往返；`session.create` 缺 `project_id` 报错；`project.git_push` 不在测试中真推远端（仅验证参数缺失报错或路由存在）。
- 验证：`cargo make server-test`。

### 任务 9：前端类型、API 与 Store

- `crates/desktop/frontend/src/types/index.ts`：
  - `Session`（:1-28）加 `base_branch?: string | null; base_commit?: string | null; branch?: string | null; worktree_path?: string | null;`；
  - 新增 `GitStatusInfo`、`BranchInfo`、`GitCommit`、`SessionGitStatus`、`SessionDeleteRisk`、`ArchiveOutcome`（与 Rust serde 字段一致，`ArchiveOutcome` 用可辨识联合 `status: 'merged' | 'fast_forwarded' | 'nothing_to_merge' | 'conflict' | 'legacy'`）。
- `api/management.ts`：`getProjectGitStatus`、`initProjectGit`、`getProjectGitBranches`、`getProjectGitLog`、`commitProjectGit`、`createProjectGitBranch`、`switchProjectGitBranch`、`deleteProjectGitBranch`、`pullProjectGit`、`pushProjectGit`，全部 `rpc<T>('project.git_xxx', {...})`。
- `api/session.ts`：`archiveSession`（:156 起）改传 `commit_message?` 并返回 `ArchiveOutcome`；新增 `getSessionGitStatus`、`getSessionDeleteRisk`；`deleteSession(id, force = false)`；`unarchiveSession` 删除/不再使用。
- `store/gitSlice.ts` 新建（加入 `store/index.ts:60-72` 组合与类型声明）：
  - 状态：`projectGitStatus: GitStatusInfo | null`、`sessionGitStatus: SessionGitStatus | null`、`gitBusy: boolean`、`gitError: string | null`、`archiveConflict: { paths: string[]; message: string } | null`；
  - actions：`refreshProjectGitStatus(projectId)`、`refreshSessionGitStatus(sessionId)`、`refreshGit()`（对当前 activeProjectId + activeSessionId 同时刷新）；`initProjectGit`、`commitProjectGit(message)`、`createBranch/switchBranch/deleteBranch`、`pullProjectGit`、`pushProjectGit` 调 API 后刷新状态与项目会话；`archiveActiveSession(commitMessage)` 调 `archiveSession`：成功刷新会话/项目状态，`conflict` 时写 `archiveConflict` 不关闭当前视图；`abandonActiveSession()` 调 risk → 有风险由 UI 确认后 `deleteSession(id, true)` → 刷新。
  - 监听 `branch_merged` 事件（现有事件订阅方式，见 store 中 `rpc` 事件桥接/store slices）：收到后刷新项目 Git 状态与会话列表。
- `store/lifecycleSlice.ts`（:9-10,42-69）：`archiveSession` 委托 gitSlice 归档合并流程；删除/隐藏 `unarchiveSession`；归档后从活跃会话列表移除（归档即终态）。
- 测试（vitest 轻量）：mock `api/rpc`，断言 `archiveSession` 携带 `commit_message`、`deleteSession` 带 `force`、`pushProjectGit` 仅在显式调用时触发。
- 验证：`cargo make ui-typecheck` + `cargo make ui-test-one src/store`（按实际路径）。

### 任务 10：项目详情页 Git 状态条与操作

- 新建 `components/management/ProjectGitBar.tsx`（无 props，读 `useStore(s => s.activeProjectId)` 与 gitSlice；样式用现有 Tailwind / antd token 约定）：
  - 未初始化：提示条「未启用 Git 版本管理」+「初始化 Git」按钮，点击弹出 antd `Popconfirm`（`title` 说明将执行 `git init -b main`、`git add -A`、首次提交，不改文件内容；`okText: "初始化"`）→ 确认后 `initProjectGit()`，loading 期间禁用，失败 `message.error`；
  - 已初始化：单行状态条显示当前分支、未提交变更数、有 remote 时显示 `ahead/behind`；操作按钮：
    - 「变更 / Diff」：切到项目面板 `changes` tab（复用现有 `ProjectChangesSection` / `DiffViewer`，无需改其内部）；
    - 「提交」：antd `Popconfirm`，`description` 内放 antd `Input` 输入提交信息（默认空，非空才可确认）；
    - 「历史」：antd `Popover` 列表展示 `getProjectGitLog` 的最近提交（hash 前 7 位 + message + 时间）；
    - 「分支」：antd `Popover` 列出分支（当前分支标记），支持新建（Input + 确认）、切换（点击按钮）、删除（非当前分支，Popconfirm 确认）；
    - 「拉取」：直接调用 `pullProjectGit`（失败 `message.error` 展示 stderr）；
    - 「推送」：**必须二次确认**（Popconfirm 说明将把本地提交推送到远端），确认后调用 `pushProjectGit`。
  - 每次 `activeProjectId` 变化或窗口/事件刷新时调用 `refreshProjectGitStatus`。
- `components/management/ProjectDetailPanel.tsx`：在 header（:101-122）与 tabs（:124-143）之间渲染 `<ProjectGitBar />`；项目未初始化时也展示（供初始化入口）。
- 测试 `components/management/__tests__/ProjectGitBar.test.tsx`（模式参考 `ProjectChangesSection.test.tsx:1-52`，mock `api/rpc`）：
  1. 初始状态未初始化 → 显示「未启用 Git 版本管理」与初始化按钮；点击确认调用 `project.git_init`；
  2. 已初始化 → 展示分支名、dirty 数；推送点击后先出现二次确认文案，确认才调用 `project.git_push`；
  3. 未确认取消推送 → 不调用 `project.git_push`。
- 验证：`cargo make ui-typecheck` + `cargo make ui-test-one src/components/management/__tests__/ProjectGitBar.test.tsx`。

### 任务 11：会话页分支徽标与归档/放弃按钮

- 新建 `components/chat/SessionGitBadge.tsx`（无 props 或仅 `sessionId`，读当前会话）：
  - 徽标（样式参考 `LifecycleBadge.tsx:40`）：展示 `branch`（`ai/<id>` 可缩短为 `ai/<前8位>` 并 `title` 全名）、基线分支 `base_branch`；有未提交改动时显示 dirty 计数徽标；已归档显示「已归档」；旧会话（无 `branch`）不渲染或显示「未启用分支」；
  - 按钮：
    - 「归档并合并」：仅在未归档且 `branch` 存在时显示；antd `Popconfirm` 内含可编辑 `Input` 预填默认提交信息 `session: <title> (<id>)`，同时展示 `base_branch` 与未提交改动提示；确认 → `archiveActiveSession(commitMessage)`；成功 `message.success`；如归档后会话从活跃列表移除；`archiveConflict` 非空时在组件内渲染 antd `Alert`（列出冲突路径与「主工作区已回滚，分支与 worktree 已保留」提示）；
    - 「放弃会话」：antd `Popconfirm`：先取 `getSessionDeleteRisk(sessionId)`；若 `dirty_files` 非空或 `unmerged_commits > 0`，`description` 列出将丢失的文件与未合并提交数，`okText: "仍要放弃"`（破坏性）；确认 → `deleteSession(id, true)`；无风险直接确认删除；
    - 已归档会话隐藏两个按钮，输入区沿用现有只读/归档态。
- `components/ChatArea.tsx`：顶部工具栏（:254-261，`SessionIntentSelector` / `IntentResolvedBadge` 附近）插入 `<SessionGitBadge />`；切换会话时调用 `refreshSessionGitStatus(sessionId)`。
- `components/Sidebar.tsx`（:198-210 归档 Popconfirm 与删除项）：
  - 归档动作改调 `archiveActiveSession` / 对应会话的归档合并接口（Popconfirm 说明「会提交会话改动并合并回基线分支」；有需要可复用输入框）；
  - 删除动作改为：先查询 risk，有风险时 Popconfirm 展示丢失内容后调用 `deleteSession(id, true)`，无风险 `force=false` 直接删；
  - 归档视图（列出归档会话）**移除 unarchive 还原按钮**（归档即终态）。
- 测试 `components/chat/__tests__/SessionGitBadge.test.tsx`（mock `api/rpc`）：
  1. 展示分支与基线徽标；
  2. 点击「归档并合并」→ 确认弹窗中修改提交信息 → 调用 `session.archive` 携带 `commit_message`；
  3. mock 返回 `status: 'conflict'` → 展示冲突 Alert 且列出路径；
  4. dirty 会话点击「放弃会话」→ 弹窗列出 dirty 文件 → 确认调用 `session.delete` 带 `force: true`；取消不调用。
- 验证：`cargo make ui-typecheck` + `cargo make ui-test-one src/components/chat/__tests__/SessionGitBadge.test.tsx`。

### 任务 12：集成验证与文档收尾

- `cargo make rust-test`、`cargo make server-test`、`cargo make ui-test`、`cargo make rust-clippy`、`cargo make ui-typecheck` 全绿。
- `cargo make ci`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check` 通过。
- 勾选 `openspec/changes/forced-git-workflow/tasks.md`；任务卡 `progress` 填 `N/N`、`status: 待验收`、`verified: <本地提交 sha>`。
- 更新 `docs/tasks/items/forced-git-workflow.md` 说明实现落点与验证证据；提醒用户本地提交尚未推送（AI 不执行 push）。

## 3. Review Focus

- 所有会话创建必须有 `project_id`；非 Git 项目拒绝创建（未初始化不静默 `git init`）。
- worktree 路径在应用数据目录，不写用户仓库；子会话共享父 worktree；旧会话不迁移、行为不变。
- 归档前主工作区必须位于 `base_branch` 且干净；冲突回滚主工作区且保留分支/worktree/会话；合并成功发 `branch_merged` 并调用 `on_branch_merged`（如已接线）。
- 删除 / 放弃会话在 dirty 或未合并提交时 `force=false` 必须拒绝；确认后才清理。
- 归档即终态：`unarchive` 报错，归档会话发消息被拒，前端不再提供还原入口。
- `project.git_push` 只有用户点击 + 二次确认才会触发；任何后台/工具代码都不调用 push。
- 写操作 git 失败信息可操作（指明分支/冲突/脏文件）；不经 shell 拼接命令参数。
