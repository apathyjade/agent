---
type: task
status: 待办
req: "[[prd/session-structure-refactor-followups]]"
id: session-structure-refactor-followups#2
---
# 优化会话列表查询、迁移事务健壮性与后台任务检查

后续可执行优化项，本轮仅登记，不实现：

1. 消除会话列表接口逐会话 hydrate 的 N+1 查询：批量读取 Git/MCP 绑定并在内存中按有效所有者解析，保持列表摘要输出与子会话继承结果不变。
2. 迁移 `migrate_v1_to_v2` 的 DDL 纳入事务或明确回滚范围；恢复 `PRAGMA foreign_keys = ON` 时不要静默忽略失败，迁移失败返回错误且不留下半迁移状态。
3. 清理 `LEGACY_INDEXES` 中重复声明的 `idx_sessions_parent`。
4. 归档/删除会话前检查运行中的后台子代理任务（`BackgroundRuns::is_running`），防止误删仍在运行的任务上下文。

完成标准：先补对应回归测试（N+1 次数或批量查询行为、迁移失败恢复、索引清单无重复、运行中子任务拒绝归档/删除），实现后通过定向测试与 `cargo make ci`。开工时创建对应 OpenSpec change 并回填 `change:` 字段。
