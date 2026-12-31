# 会话锚点分支与远程同步

## Git 原语（`crates/features/src/workspace/git/mod.rs`）

- 锚点分支必须是已存在的本地分支（`refs/heads/<name>`），名称以 `ai/` 开头的一律拒绝；候选列表同样排除 `ai/*`，远程候选额外排除 `*/HEAD`。
- `create_branch_from_remote` 只创建本地分支与上游跟踪关系，不切换任何工作区。
- `fast_forward_branch` 仅在本地分支跟踪同名远程分支、落后且可快进、当前未被任何 worktree 检出时执行；否则返回明确错误，绝不强制覆盖。
- 远程同步只有显式 `project.git_fetch`（`git fetch --all --prune`），应用不自动 push/fetch/pull。

## 会话创建（`crates/api/src/session/mod.rs`）

- `session.create_session` 接受可选 `anchor_branch`；缺省仍是项目当前分支，旧会话记录保持不变。
- 校验锚点后再产生产物；非法或不存在的锚点不会留下 worktree、分支或会话记录。
- `ai/<session-id>` 从锚点分支当前提交创建，`base_branch` 记录锚点名，`base_commit` 记录该提交供归档判定使用。
- 子会话继承父会话的锚点分支与 worktree。

## 归档（`crates/api/src/session/lifecycle.rs`）

- 归档目标固定为会话 `base_branch`；锚点缺失或正被其他 worktree 检出时直接报错且无部分副作用。
- 锚点等于主工作区当前分支时沿用主工作区就地合并，仍要求主工作区干净。
- 锚点非当前分支且未被占用时，在数据目录 `archive-worktrees/archive-<session-id>` 建临时 worktree 合并；无论成功、冲突或异常都清理临时路径，缺失 Git 身份时使用回退身份。
- “无会话改动”只看会话 worktree 是否干净（自动提交后）且 `HEAD == base_commit`，不受主工作区或锚点后续前进影响。

## 前端（`WelcomePage` / `SessionGitBadge` / `gitSlice`）

- 欢迎页选定项目后加载 Git 状态与锚点候选：默认选当前分支，detached 或无当前分支时不预选；已初始化 Git 且无本地候选或未选锚点时禁止发送，状态未知或未初始化 Git 时保持可用以走初始化引导。
- 可从远程分支创建本地跟踪分支并自动选为锚点；可快进分支提供“快进同步”，被其他 worktree 检出的落后分支只提示去项目拉取。
- 会话状态展示 `ai/<id> ← <锚点分支>`；归档成功与冲突提示回显实际目标分支。
