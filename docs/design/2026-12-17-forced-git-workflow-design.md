# 强制 Git 版本管理与会话分支工作流设计

日期：2026-12-17
状态：待评审

## 1. 意图与背景

项目强制使用 Git 版本管理。每个会话在独立的 AI 开发分支上工作，完成后归档时合并回拉取时的基线分支；
删除会话时未提交改动必须强确认。项目概况（`docs/design/2026-12-17-project-overview-design.md`）的
变更检测与刷新挂在这套生命周期上。同时需要把 Git 相关操作接入页面（项目页 + 会话页按钮）。

## 2. 目标 / 非目标 / 反目标

### 目标

- 项目强制 Git 化；未初始化时以确认通知的方式引导 `git init`。
- 每会话独立 `git worktree` + 独立分支，多会话互不干扰、不占用用户主工作目录。
- 归档时提交并合并回基线分支；冲突时不丢数据。
- 删除 / 放弃会话时，有未提交改动（或未合并提交）必须强确认才删除。
- 项目页与会话页提供 Git 状态与按钮操作。

### 非目标

- 不做 Git 全功能 UI（rebase / cherry-pick / tag / submodule 管理等）。
- 不做远端 PR 流程；AI 不主动 `git push`（推送纯人工操作）。
- 不做自动冲突解决。
- 不自动生成 `.gitignore`（避免覆盖用户约定）。

### 反目标

- 静默初始化仓库、静默删除数据、静默丢改动。
- 未确认就合并或删除会话。
- 多个会话共享同一工作目录互相踩。

## 3. 约束（来自现有仓库）

- `crates/features/src/workspace/git.rs` 的 `GitIntegration` 目前只读：
  `open` / `is_repo` / `status` / `diff` / `changes` / `diff_vs_head` / `log` / `blame`，需扩展写操作。
- 前端已有 `ProjectChangesSection` / `DiffViewer` 可复用；`crates/api/src/project.rs` 已有
  `get_project_changes` / `get_project_diff`（`open_project_git` 直接绑定项目 path）。
- IPC 命令在 `crates/desktop/src/app/commands/` 并在 `crates/desktop/src/main.rs` 的 `generate_handler!` 注册；
  server RPC 在 `crates/server/src/dispatch.rs`；前端在 `crates/desktop/frontend/src/{api,components,store,types}`。
- 工具工作区根目前是 `ToolRegistry.root`（项目级），需改为按会话 worktree 路径解析；遵守 crate 分层
  （`agent` 不能依赖 `features`，经 trait 注入）。
- 全局约束：AI 只做本地 commit / merge，禁止主动 push。

## 4. 已定决定（用户选定）

- **隔离方式**：每会话独立 `git worktree` + 独立分支 `ai/<session-id>`（选 A）。
- **提交时机**：不逐轮提交；**归档时**提交（由归档流程执行）。
- **删除会话**：检查是否已提交 / 有无未提交改动；有未提交改动则强确认“将丢失”，用户确认后才删除。
- 未初始化 Git 时：项目页提示 + 会话入口拦截，用户确认后才 `git init`。
- 远端操作（拉取 / 推送）仅用户手动点击触发。
- **归档即终态**：归档并合并后会话只读，项目会话不再支持 unarchive 还原；继续工作必须新建会话从当前基线拉新分支。（2026-12-31 策略变更：已提供 `session.unarchive_session` 与前端恢复入口，恢复仅解除只读，不重建 worktree / branch，详见 `docs/design/2026-12-31-session-lifecycle-completion-decisions.md`。）
- **所有会话必须绑定项目**（`project_id` 非空；当前存在不绑项目的会话视为 bug，需修复）；Git 门禁与 worktree 对（绑定项目的）会话生效。
- **子代理会话**共享父会话的 worktree，不单独建分支 / worktree。
- **旧会话**（功能上线前创建、无 worktree / branch）：保持原行为、不追溯迁移。

## 5. 详细设计

### 5.1 未初始化 Git：确认式初始化

- 用 `.git` 是否存在（`GitIntegration::is_repo`）判断。
- 未初始化时：
  - 项目页显示提示条「未启用 Git 版本管理」+「初始化 Git」按钮；
  - 会话入口被门禁拦截，弹确认框说明将执行：`git init -b main`、`git add -A`、首次提交
    （如 `chore: initial commit`），不改动已有文件内容；用户确认后才执行，取消则不进入会话、不做任何写操作。
- 初始化成功后，可按项目概况设计的审批流程触发首次概况生成。

### 5.2 会话 worktree 与分支

- 会话创建时：读取项目当前分支与 HEAD → 记录会话元数据 `base_branch`、`base_commit`；
  分支名 `ai/<session-id>`；执行 `git worktree add <worktree_path> -b ai/<session-id> <base_commit>`。
- `worktree_path` 放**应用数据目录**（如 `.../worktrees/<project-id>/<session-id>`），放仓库外，
  不污染用户仓库、无需处理 `.gitignore`。
- 会话内所有工具 / 文件读写 / 项目概况指纹的工作区根指向该 worktree。
- 用户主工作区（基线分支）的未提交改动不会被带入会话（worktree 基于 `base_commit`）；多个会话各用各的 worktree。
- **子代理会话**（`kind = subagent`、`parent_session_id`）不建自己的 worktree / 分支，直接使用父会话的 worktree
  （避免从 `base_commit` 另起分支丢掉父会话未提交的改动）。
- 会话必须绑定项目（`project_id` 非空）；无项目会话视为 bug，在会话创建入口修复 / 拦截。
- 旧会话（无 `worktree_path` / `branch`）不追溯迁移，继续在项目根目录工作。
- 存储：会话记录增加 `base_branch`、`base_commit`、`branch`、`worktree_path`、归档状态（字段形态 builder 定）。

### 5.3 归档：提交 + 合并回基线

触发：会话页「归档并合并」（归档流程）。

1. 在会话 worktree 检查未提交改动；有则执行 `git add -A && git commit`（提交信息在归档确认弹窗中可编辑，
   默认由会话标题 / 摘要生成）。
2. **预检主工作区**：当前分支必须等于 `base_branch`，且工作区无未提交改动；不满足则拒绝合并并给出可操作提示
   （不自动 stash、不改用户工作区）。
3. 把 `ai/<session-id>` 合并回 `base_branch`（在基线工作区 / 主仓库执行 merge）。
4. **冲突**：中止合并（`--abort`），保留分支与 worktree，提示冲突信息，不删任何数据；不自动解决。
5. 成功：发出 `branch_merged { target_branch, base_commit, merge_commit, changed_paths }` 事件，
   项目概况据此把基线分支快照标 stale（或按指纹提升会话快照）。
6. 清理：移除 worktree、删除已合并分支；会话标记已归档。无任何改动的会话：跳过提交，直接归档关闭。
7. **归档即终态**：归档后的会话只读、不能继续对话；项目会话禁用 / 移除 unarchive 还原；（2026-12-31 策略变更：归档会话可经 `session.unarchive_session` 恢复为可写，恢复不重建 worktree / branch，详见 `docs/design/2026-12-31-session-lifecycle-completion-decisions.md`。）
   继续工作需新建会话，从当前基线拉新分支。

### 5.4 删除 / 放弃会话

- 检查该会话 worktree：
  - 有**未提交改动** → 强制确认弹窗（列出将丢失的文件 / 改动概览），用户确认后才删除；取消则保留。
  - 有**未合并到基线的提交**（未归档）→ 同样强确认提示分支未合并。
- 确认后执行：移除 worktree、删除分支、删除 / 标记会话。未确认前不删除任何东西。

### 5.5 页面与按钮

**项目详情页**（顶部 Git 状态条 + 操作区）：
- 状态：当前分支名、未提交变更数、与远端差距（有 remote 时）、未初始化提示条。
- 按钮：初始化 Git（未初始化时）、查看变更 / Diff（复用现有组件）、手动提交、分支管理
  （列表 / 新建 / 切换 / 删除）、历史、拉取、推送。
- 拉取 / 推送仅用户点击触发，推送前二次确认；AI 不自动 push。

**会话页**：
- 徽标：会话分支、基线分支、worktree / 合并状态。
- 按钮：「归档并合并」、「放弃会话」；展示合并结果 / 冲突提示；未提交改动提醒。

**确认弹窗**（统一）：初始化 Git、归档提交信息确认、合并冲突提示、放弃 / 删除会话（强制确认）、
删除分支、远端推送等破坏性或不可逆操作。

### 5.6 与项目概况的衔接

见 `docs/design/2026-12-17-project-overview-design.md` 5.6：拉分支读基线快照；会话内按会话 worktree 判脏，
刷新写会话分支快照；合并事件标 stale 基线快照并传变更清单；指纹一致时会话快照提升为基线快照。

### 5.7 服务层与接口（方向）

- `features/workspace/git.rs` 扩展：`init`、`create_worktree`、`remove_worktree`、`commit`、`merge`、
  `delete_branch`、`current_branch`、`head`、`is_dirty`、`list_branches`、`pull` / `push` 等。
  git2 还是调 git CLI 由 builder 评估（worktree / merge 能力与可靠性）。
- API 层扩展 git 接口（`crates/api/src/project.rs` 或新增 git 模块），server RPC `dispatch.rs`、
  desktop IPC command、前端 api 封装与组件（`components/management/*`、会话页）。
- 会话工作区根解析改为按会话 worktree（trait 注入，遵守 crate 分层）。

## 6. 留给 builder 决定的

- git2 vs 调 git CLI 的实现选型（worktree / merge 的重合与错误处理）。
- `worktree_path` 命名与清理时机、孤立 worktree 回收。
- 归档提交信息生成细节（用户输入预填 / 会话摘要）、无改动会话归档行为。
- IPC / RPC 方法命名、前端组件拆分与状态管理。
- 冲突处理 UI 细节、错误语义、会话表字段与迁移。
- 会话 worktree 根的解析点（工具、文件读取、项目概况、shell）统一方式。
- 存量无项目会话（`project_id` 为空）与旧会话（无 worktree）的兼容 / 迁移处理细节。
