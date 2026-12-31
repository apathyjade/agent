---
status: approved
date: 2026-12-31
---
# 会话锚点分支与远程同步 PRD

## 背景

当前会话创建时把项目主工作区当前分支隐式当作基线分支：`base_branch` 取 `git current_branch`，`base_commit` 取当前 HEAD，随后从该提交拉出 `ai/<session-id>` worktree 分支。归档时把 `ai/<id>` 合回 `base_branch`，并硬性要求主工作区正切在 `base_branch` 且干净。

这带来两个问题：

- 用户无法为一次会话指定开发起点（锚点分支），只能先切换主工作区分支再新建会话。
- 归档目标被绑定为基线分支且合并必须占用主工作区；锚点不是当前分支时无法归档。

## 目标

每个会话显式绑定一个“锚点分支”：创建时选择本地锚点分支，AI 从锚点当前提交拉出 `ai/<session-id>` 开发，归档时合回锚点分支，并通过临时 worktree 完成非当前分支的合并，不打扰主工作区。同时在锚点选择处提供“同步远程”能力，可把远程分支拉到本地后选为锚点。

## 非目标

- 不改变 `ai/<session-id>` 分支命名、会话 worktree 位置与子会话共享父会话 worktree 的规则。
- 不改变合并方式（仍为普通 merge，不改成 squash/rebase）。
- 不自动 push；除用户在锚点选择器显式点击同步/同步远程外，不自动 fetch/pull。
- 不提供项目级默认锚点配置；旧会话不追溯修改。
- 不把远程分支直接作为锚点；锚点始终是本地分支。

## 分级

`standard`：跨 crate、改 IPC 契约（`session.create_session` 加参数并新增 `project.*` 方法）；不改数据库 schema，不加依赖。

## 接口契约

- `session.create_session` 新增可选参数 `anchor_branch: string | null`；省略/`null` 时保持现状（取主工作区当前分支）。需同步更新 `protocol` 参数结构、`server` 分发、`api`、`client` 与前端 `api/session.ts`。
- 新增 `project.*` 方法（`protocol/src/methods.rs` 注册、`server` 分发、`api` 实现、`client` 与前端 `api/management.ts` 暴露）：
  - `project.git_anchor_branches`（参数 `project_id`）：返回可选本地分支（`name`、`is_current`、`upstream`、`ahead`、`behind`、可快进标记）与远程分支（`remote`、`name`、`local_exists`）；本地列表排除 `ai/*`，远程列表排除 `*/HEAD` 与 `ai/*`。
  - `project.git_fetch`（参数 `project_id`）：执行 `git fetch --all --prune`，只更新远程引用，不改本地分支与工作区。
  - `project.git_branch_create_from_remote`（参数 `project_id`、`remote`、`branch`）：在本地同名分支不存在时创建本地跟踪分支（`<branch>` 跟踪 `<remote>/<branch>`），不切换主工作区。
  - `project.git_branch_fast_forward`（参数 `project_id`、`local_branch`）：仅当本地分支跟踪远端同名分支、落后且可快进、未被任何 worktree 检出时快进本地分支。

## 需求

### 1. 锚点分支选择

- 欢迎页选定项目后展示“锚点分支”选择器，列出本地分支（排除 `ai/*`），默认选中项目主工作区当前分支；主工作区为 detached HEAD 或当前分支被排除时默认不预选，要求用户显式选择；无合法本地分支时禁用创建并提示。
- 不选锚点时行为与现状一致；后端 `session.create_session` 校验锚点本地分支存在，`base_branch` 存锚点名，`base_commit` 取锚点分支当时的提交（`refs/heads/<anchor>`，不是主工作区 HEAD）。
- 从该 `base_commit` 创建 worktree 与 `ai/<session-id>` 分支。
- 项目未初始化 Git 或无提交时沿用现有拦截与初始化提示；锚点分支在创建前被删除时返回明确错误，不创建 worktree/分支/会话记录。

### 2. 锚点分支的远程同步

- 选择器“同步远程”按钮调用 `project.git_fetch` 并刷新分支列表；无 remote 时禁用并提示；无网络、认证失败或 fetch 失败时提示错误，本地分支列表仍可使用。
- 拉取后同时展示各 remote 的远程分支条目（带 remote 前缀，避免多 remote 同名歧义），过滤 `*/HEAD` 与 `ai/*`。
- 本地同名分支不存在时，选择远程分支会调用 `project.git_branch_create_from_remote` 创建本地跟踪分支，不切换主工作区，创建成功后选为锚点；本地同名分支已存在时按本地分支处理，并提示跟踪关系。
- 快进同步：本地分支落后其跟踪的远端同名分支、可快进且未被任何 worktree 检出时提供同步操作；未设置 upstream、已领先或已分叉、正被任意 worktree 检出时不做覆盖，并提示原因（被检出时引导使用现有项目拉取功能）。
- 同步只更新本地分支引用，不修改会话 worktree。

### 3. 会话与展示

- 会话 Git 状态与会话详情展示锚点分支（如 `ai/<session-id> ← <锚点分支>`）及当前会话分支；数据取会话记录已有 `base_branch` 与 `branch`。
- 子会话保持现有规则：共享父会话 worktree，`base_branch` 从父会话继承，不单独选择锚点。
- 归档结果与冲突提示回显实际合并目标分支；`branch_merged` 事件的 `target_branch` 为锚点分支。

### 4. 归档合并到锚点

- 归档合并目标固定为会话记录的锚点分支，不再取主工作区当前分支。
- 合并前照常自动提交会话 worktree 未提交改动。
- 无会话改动判定：以会话 worktree 相对 `base_commit` 为准——无未提交改动且 `HEAD == base_commit` 时判定 `nothing_to_merge`，直接清理归档；不以主工作区 HEAD 等于 `base_commit` 为前提，锚点分支前进不影响该判定。
- 锚点是主工作区当前分支：沿用现有做法，要求主工作区干净并在主工作区合并；冲突则 abort、保留会话分支与 worktree 并返回冲突路径。
- 锚点不是主工作区当前分支且未被其他 worktree 检出：在数据目录下新建临时 worktree 检出锚点并合并 `ai/<id>`，合并前做 git identity 兜底。成功则移除临时 worktree、发事件、按现有流程清理会话 worktree/分支并归档；冲突则 abort 合并、移除临时 worktree、保留会话分支与 worktree 并返回冲突路径；任何异常路径都必须清理临时 worktree。主工作区的当前分支与未提交改动不受影响。
- 锚点分支已在其他非主 worktree 检出：归档失败并提示该分支正被其他 worktree 检出，不做任何改动。
- 锚点分支在归档前被删除：归档失败并提示锚点分支不存在，不产生部分合并或删除，会话保持可重试状态。
- 锚点分支在会话期间前进时按普通 merge 合并（可能产生合并提交或冲突），不自动 fetch/pull 远端。

## 验收标准

1. 不传 `anchor_branch` 创建会话的行为与旧版完全兼容；传入合法本地锚点分支时，`ai/<id>` 从锚点分支当时提交拉出，数据库记录对应 `base_branch` / `base_commit`；非法/已删除锚点报错且无残留 worktree、分支、会话记录。
2. 锚点选择器默认当前分支，detached HEAD/被排除/无分支状态符合规则。
3. 同步远程：无 remote 禁用；fetch 失败提示且本地列表可用；fetch 成功后可选择远程分支创建本地跟踪分支（`git branch -vv` 跟踪关系正确、主工作区当前分支未变）并作为锚点；快进同步仅在满足条件时更新本地分支，其余场景明确拒绝或提示。
4. 主工作区停在任意其他分支时归档可把 `ai/<id>` 合入锚点分支并清理会话 worktree/分支；归档前后主工作区当前分支与 `git status` 完全一致。
5. 锚点是主工作区当前分支时归档行为与现状一致；冲突时保留会话分支/worktree 并返回冲突路径。
6. 锚点分支前进后无会话改动的会话归档走 `nothing_to_merge`，不会误合并锚点的新提交。
7. 锚点被删除或已被其他 worktree 检出时归档失败且无部分副作用；临时 worktree 在成功、冲突、异常路径均被清理。
8. 会话 Git 状态与归档结果展示锚点/合并目标分支；子会话继承父会话锚点。

## 任务拆分

| id | 任务 | 预估 | 依赖 |
|------|------|------|------|
| session-anchor-branch#1 | Git 层新增锚点分支解析/远程 fetch/本地跟踪分支创建/快进同步原语，并贯通 `project.git_anchor_branches`、`project.git_fetch`、`project.git_branch_create_from_remote`、`project.git_branch_fast_forward` 的 protocol/server/api/client RPC 契约与单测 | 0.5d | 无 |
| session-anchor-branch#2 | `session.create_session` 接入可选 `anchor_branch`（protocol/client/server/frontend api）并按锚点提交创建 worktree 与 `ai/<id>` | 0.25d | session-anchor-branch#1 |
| session-anchor-branch#3 | 归档合并改为按会话锚点：当前分支沿用主工作区，非当前分支用临时 worktree；补锚点缺失/被其他 worktree 占用/异常清理与无改动判定修订，更新既有归档测试 | 0.5d | session-anchor-branch#2 |
| session-anchor-branch#4 | 欢迎页锚点分支选择器与远程同步交互（默认态、detached/空分支态、fetch/创建跟踪分支/快进操作与失败提示） | 0.5d | session-anchor-branch#1, session-anchor-branch#2 |
| session-anchor-branch#5 | 会话 Git 状态与归档结果展示锚点/合并目标分支 | 0.15d | session-anchor-branch#2, session-anchor-branch#3 |
