# 会话生命周期补齐决策

日期：2026-12-31
状态：已实施
关联规格：`docs/specs/conversation-lifecycle.md`
关联变更：`openspec/changes/session-lifecycle-completion/`

## 1. 上下文压缩

- 保留全部 system 消息且不计入 token；仅统计非 system 消息 token。
- 阈值为 `context_window * 0.8`（compactor 的 `SAFETY_FACTOR`），未超限时原样返回。
- 超限时从最早连续的非 system 消息段开始处理：若 `session_summaries` 有摘要覆盖该段起点并延伸至某结束消息，则用固定三行 system 摘要消息替换该段；否则丢弃该段最早消息；循环直到不超限。
- 摘要消息格式固定为：
  `[Previous conversation compressed]`、`Summary: {summary_text}`、`Key points: {key_points}`（`key_points` 为空时使用空串）。
- 压缩器对摘要表只读，不阻塞摘要生成；集成点在每轮准备上下文时按 `model_id` 查 `context_window`。
- 消息 ID 配对从 `history_messages` 贯通到压缩器，保证摘要覆盖区间按数据库消息 ID 匹配。

## 2. 摘要生成

- 非强制触发条件：未摘要消息数达到 `summarize_chunk_size`（默认 20），或会话总 token 数达到 `context_window * 0.7`；`auto_summarize_enabled = false` 时不触发。
- 从最后一个摘要的 `message_end_id` 之后收集消息，单块最多 20 条；chunk prompt 与 top-level prompt 均为英文。
- 已有多条摘要时，追加生成一条合并摘要（覆盖首摘要起点到末摘要终点），返回本次 chunk 摘要。
- 强制路径忽略阈值与自动开关，无消息时返回 `InvalidInput("no messages to summarize")`。
- `lifecycle.force_generate_summary` RPC 返回生成的 `SessionSummary` 对象。

## 3. 自动归档

- 生命周期调度器启动时执行一次 `run_archive_check`，之后按每小时（3600 秒）tick；使用 `MissedTickBehavior::Skip`。
- 归档候选条件沿用 `updated_at < now - archive_after_days` 且 `archived = 0`，并受 `auto_archive_enabled` 开关控制。
- 归档前对存在 user / assistant 消息的会话强制生成最终摘要；摘要失败只记录告警并继续归档。
- 跳过 `title_source = 'manual'` 且没有任何消息的会话。
- 调度器由 `agent-server` 的 stdio 与 pipe 启动路径共同拉起，并在 `AppState` 关闭时中止。

## 4. 归档恢复策略变更

- 本决策覆盖 `docs/design/2026-12-17-forced-git-workflow-design.md` 中“归档即终态、禁用 unarchive 还原”的旧约束。
- `session.unarchive_session { id }` 只将会话 `archived` 置为 `false`；不重建 worktree，不恢复已删除或已合并的会话分支，也不回滚基线分支。
- 恢复后的会话可继续发送消息并写入消息记录；无 worktree 的会话按 legacy 路径在项目根目录工作。
- 会话不存在返回 `NotFound`；会话未归档返回 `InvalidInput("session is not archived")`。
- `session.list_archived_sessions {}` 返回已归档且非子代理会话列表；前端 Sidebar 已归档视图提供恢复入口，slice 同步更新本地会话列表与已归档列表。
