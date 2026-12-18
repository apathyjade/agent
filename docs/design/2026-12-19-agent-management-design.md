# Agent 管理编辑能力设计

- 日期：2026-12-19
- 状态：待批准
- 关联：`AgentsPanel.tsx`（现有只读列表）、`crates/api/src/agents.rs`（只读查询）、`crates/features/src/agents/discovery.rs`（解析/发现）、`crates/features/src/agents/watch.rs`（热加载）

## 1. 背景与目标

现状 `Agent 管理` 页只有一张通过 `agents.list_agents` 拉取的只读表格，要改一个 agent 只能手动去磁盘上找 Markdown 文件。Agent 定义（`AgentDef`）是带 YAML frontmatter 的 Markdown，分三层来源：内置种子（`AgentCatalog::builtin_seeds`）、全局 `<config>/agents/`、项目 `<workspace>/agents/`；同名 id 后到覆盖先到（项目 > 全局 > 内置）。

目标：在 `Agent 管理` 页直接完成完整管理——新建、编辑、复制内置为全局/项目覆盖、改名、删除；编辑入口为右侧抽屉，支持**表单**与**源码（原始 Markdown）**两种模式，用户不必离开应用去翻文件。

## 2. 非目标

- 不做内置项的原地修改（内置定义无文件，只能复制成文件覆盖）。
- 不做同名多来源的可视化并列编辑：列表只展示生效项；覆盖关系靠编辑生效项 / 删除覆盖文件回退解决。
- 不做并发冲突合并（多个客户端同时保存时按后写覆盖，写前不做版本号检查）。
- 不改运行时子代理调度、权限判定等消费方逻辑。

## 3. 交互设计

列表页在现有表格上增加：
- 工具栏「新建 Agent」按钮。
- 行操作列「编辑」「删除」（删除需二次确认 Popconfirm；内置项没有删除）。
- 行点击等价于编辑。

右侧抽屉（`AgentEditDrawer`）：

```
┌─ 编辑 Agent：team/reviewer ──────────── [表单 | 源码] ┐
│ 来源  项目 · <workspace>/agents/team/reviewer.md       │
│ ID    team/reviewer                                    │
│ 说明  [……]                                             │
│ 模式  [子代理 ▾]（主代理 / 子代理 / 两者皆可）         │
│ 模型  provider / model / variant（留空=继承会话）      │
│ 技能  [tags 多选]     MCP  [tags 多选]                 │
│ 工具  [tags 多选]                                      │
│ 权限  规则列表（action / resource / effect 下拉）      │
│ 步数  [ ]   颜色 [ ]   [ ] 隐藏   [ ] 禁用             │
│ 系统提示词                                             │
│ ┌───────────────────────────────────────────────────┐ │
│ │ Markdown 正文…                                     │ │
│ └───────────────────────────────────────────────────┘ │
│                                  [取消] [保存]         │
└────────────────────────────────────────────────────────┘
```

- 新建：选择来源（全局 / 项目）+ 输入 ID（相对路径，可带子目录如 `team/reviewer`），默认 `mode: subagent`。
- 内置项：抽屉只读展示，底部提供「复制为全局」「复制为项目」；成功后转为对该新文件的可编辑状态。
- 表单 ↔ 源码切换：
  - 表单 → 源码：调用 `agents.render_agent` 用当前表单字段生成规范 Markdown，覆盖源码文本框。
  - 源码 → 表单：调用 `agents.parse_agent` 解析当前原文；失败则提示错误并留在源码模式。
  - 切换会用对方模式的结果覆盖当前草稿（未保存修改不保留）。
- 源码模式保存：后端用 `parse_agent` 校验，通过后原样写盘（未知 frontmatter 字段得以保留）；表单模式保存：后端按字段重写 frontmatter，未知字段会被丢弃（与现状解析器行为一致）。
- 列表保存/删除后重新拉取 `agents.list_agents`；删除项目覆盖后若存在同名全局定义，列表回退显示全局项。

## 4. 方案选择

- **A 后端结构化写回**：3 个 RPC，前端纯表单。简单但与用户想要的「源码模式」不符。
- **B 原始 Markdown 读写**：前端只有大文本框。后端最小，但不够方便。
- **C 表单 + 源码模式（采用）**：在 A 的结构化写回基础上增加 `render_agent` / `parse_agent` 两个无副作用转换 RPC，实现双模式切换；后端统一负责 YAML 序列化与校验。

## 5. RPC 设计

新增方法常量在 `crates/protocol/src/methods.rs`，在 `crates/server/src/dispatch.rs` 与 `crates/server/src/methods/agents.rs` 接线，实现在 `crates/api/src/agents.rs`。

| 方法 | 参数 | 返回 |
|------|------|------|
| `agents.get_agent` | `{ id }` | `AgentDetail` |
| `agents.save_agent` | `{ source, id, original_id?, mode, fields?, raw? }` | `AgentDetail` |
| `agents.delete_agent` | `{ source, id }` | `{ removed: bool }` |
| `agents.render_agent` | `{ fields }` | `{ raw }` |
| `agents.parse_agent` | `{ raw }` | `{ fields }` |

`AgentDetail`：在 `AgentSummary` 字段基础上补齐编辑所需内容，`model` 改为结构化对象：
```
AgentDetail {
  id, description, mode, hidden, disabled,
  model: { provider, model, variant? } | null,
  tools: string[], skills: string[], mcp_servers: string[],
  permissions: [{ action, resource, effect }],
  steps: number | null, color: string | null,
  system: string,
  source: "builtin" | "global" | "project",
  path: string | null,     // 文件绝对路径；builtin 为 null
  editable: boolean,       // source != "builtin"
  raw: string              // 文件原文；builtin 为按当前字段渲染的 Markdown
}
```

`AgentFields`（表单字段，即保存用的结构化载荷）：`description, mode, model, tools, skills, mcp_servers, permissions, steps, hidden, color, disabled, system`（不含 id/source）。

`save_agent.mode`：
- `"fields"`：校验 `AgentFields` → 序列化为 frontmatter + 正文 → 用 `parse_agent` 回读自检 → 写盘。
- `"raw"`：对 `raw` 调 `parse_agent`（id 用路径 id 作 hint）→ 通过后原样写盘。若 frontmatter 含 `name` 且与目标路径 id 不一致，报错（提示删除 `name` 或改为目标 id）。

`original_id` 语义：`None` = 新建（目标已存在则报错，不静默覆盖）；`Some(id)` = 更新（文件必须存在）；`Some(other)` = 同来源改名（旧文件必须存在、新文件必须不存在，先写新再删旧）。

`fields` 校验：`description` 非空；`mode` 必须是三个枚举之一；`model` 非空时 provider 与 model 均非空；`steps` 为空或 ≥ 1；`permissions[].effect` ∈ allow/ask/deny。

## 6. 后端落盘规则

- **id 与路径**：id 即相对文件路径去掉 `.md`，按 `/` 分段；每段非空、非 `.`/`..`、不含 `\ : * ? " < > |` 和控制字符，且不允许前后空格/点；总长 ≤ 200。拼接后强制落在对应根目录内（`agents_global_root` / `agents_project_root`），目标文件必须位于根下，拒绝任何越界路径。
- **新建/更新**：新建时目标必须不存在；更新时文件必须存在。
- **改名**：`original_id` 与 `id` 不同时，先写新文件，成功后删除同来源旧文件；目标已存在则报错。改名仅限同来源内。
- **删除**：`delete_agent` 只删对应根下的文件；文件不存在返回 `removed: false`。
- **写盘**：自动创建父目录；先写同目录临时文件再替换目标（Windows 覆盖时先删旧文件或直接 `std::fs::write`，保证不会留下半截文件），失败时清理临时文件并报错。
- **刷新目录**：写/删成功后调用 `AppState::reload_agents()`（与 `reload_prompts` 对称，用两个根重新 `load_catalog` 并原子替换 `state.agents`），保证紧随其后的 `list_agents` 立即看到变化；文件监听线程随后的防抖重载是幂等的。
- **编码/注释**：新代码遵守 `clippy.toml` 不用 `unwrap`/`expect`；`crates/desktop/src` 下的中文注释规则不涉及本改动（主要在 `api`/`features`/`frontend`）。

## 7. 前端改动

- `src/api/agents.ts`：新增 `getAgent / saveAgent / deleteAgent / renderAgent / parseAgent` 封装。
- `src/types/index.ts`：新增 `AgentDetail`、`AgentFields`、`AgentModelSpec`、`AgentPermissionRule`、`AgentSourceKind` 等类型。
- `src/components/management/AgentsPanel.tsx`：
  - 工具栏「新建 Agent」；行操作列「编辑」「删除」；行点击打开抽屉。
  - 保存/删除后刷新列表；删除内置项不显示删除按钮。
- 新组件 `src/components/management/AgentEditDrawer.tsx`：
  - 表单模式：antd Form；技能/MCP/工具用 `Select mode="tags"`；模式用 `Select`；权限规则用可增删行列表；系统提示词用 monospace `Input.TextArea`。
  - 源码模式：整页 monospace `Input.TextArea` 编辑原始 Markdown。
  - 顶部 Segmented「表单 / 源码」；内置项只读 + 「复制为全局」「复制为项目」。
  - 保存前前端做基础校验（ID 规则、说明非空），错误用 `message.error` 展示后端返回消息。

## 8. 测试与验证

- `crates/features`：序列化/解析往返（`AgentFields`/`AgentDef` → Markdown → `parse_agent` 等值）、默认值省略、非法字段拒绝、`raw` 的 name 一致性校验。
- `crates/api`：在 `tests/agents_catalog.rs` 或 `agents.rs` 单测覆盖：新建写盘并刷新目录、更新、改名移动、删除、内置复制为全局/项目覆盖、路径穿越与非法 id 拒绝、非法 raw 不落盘。
- 前端（Vitest + Testing Library，mock `api/agents`）：`AgentsPanel` 渲染/打开抽屉/删除确认；`AgentEditDrawer` 表单保存调用参数、表单↔源码切换调 render/parse、内置项只读与复制按钮。
- 验证命令：`cargo make rust-test-one agents`、`cargo make ui-test-one <file>`、`cargo make ui-typecheck`、`cargo make rust-clippy`、`cargo make board-check`、`cargo make flow-check`。

## 9. 流程

按仓库约定执行：先建任务卡 `docs/tasks/items/agent-management.md`，OpenSpec change 建于 `openspec/changes/agent-management/`（proposal / design / tasks / specs），实现完成后跑全量校验并归档。
