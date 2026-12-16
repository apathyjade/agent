# 会话内容展示优化 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 会话主消息流只展示精简流程状态；子代理改为点击进入子页面查看完整回复链路并可返回。

**Architecture:** 前端展示层改造。`SubagentCard` 变纯单行状态条并通过 `onOpen` 打开；新增 `SubagentDetailView` 复用 `buildSessionTimeline` 展示子会话链路；`ChatArea` 以 `subagentStack` 在消息流区域切换主子页面并恢复滚动；`ToolCallCard` 折叠态去掉参数预览。

**Tech Stack:** React 19 / TypeScript / TailwindCSS / antd 6 / Zustand / Vitest + Testing Library。

**Spec:** `docs/specs/session-display-optimization.md`、`openspec/changes/session-display-optimization/specs/session-display/spec.md`

## Global Constraints

- 只改前端展示层，不动 Rust、IPC、store 数据结构。
- 组件注释使用简体中文；不用 `as any` / `@ts-ignore`。
- 测试与校验命令统一用 `cargo make ui-test-one <file>`、`cargo make ui-test`、`cargo make ui-typecheck`、`cargo make ui-lint`、`cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`。
- 每次本地 commit，禁止 `git push`。

## Review Focus

- `childSessionId` 为 null 的子代理打开子页面：显示「子会话尚未创建」空态，不发起拉取、不崩溃。
- `fetchChildMessages` 拒绝（reject）时：子页面不崩溃，仍可点击返回。
- 嵌套子代理：从子页面继续下钻后返回回到上一级，栈空才回主会话。
- 主会话滚动位置：从子页面返回后恢复打开前 `scrollTop`。
- 工具消息 envelope：子会话中的工具消息渲染为折叠工具卡，折叠态不泄露结果文本。

---

### Task 1: SubagentCard 改为单行状态条 + onOpen 回调

**Files:**
- Modify: `crates/desktop/frontend/src/components/session/SubagentCard.tsx`
- Modify: `crates/desktop/frontend/src/components/session/__tests__/SubagentCard.test.tsx`

**Interfaces:**
- Consumes: `TimelineSubagentItem` from `./sessionTimeline`；store `cancelChildSession`
- Produces: `export function SubagentCard({ item, onOpen }: { item: TimelineSubagentItem; onOpen: (item: TimelineSubagentItem) => void }): JSX.Element`

- [ ] **Step 1: 改写失败测试** `SubagentCard.test.tsx`
  - 渲染 `SubagentCard item={makeItem()} onOpen={onOpen}`，断言显示 `explorer`、`运行中`、`停止任务` 按钮、`查看`，且不包含 `定位入口`、`子代理回复`、`最终回报`。
  - `await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }))` 后 `expect(onOpen).toHaveBeenCalledWith(item)`。
  - 移除旧的展开/拉取用例；`fetchChildMessages` 不再被卡片使用。
- [ ] **Step 2: 运行测试确认失败**：`cargo make ui-test-one SubagentCard.test.tsx`，Expected: FAIL（`onOpen` 不是调用参数/仍渲染展开态）。
- [ ] **Step 3: 实现** `SubagentCard.tsx`
  - 删除 `expanded` state、`useEffect`、`fetchChildMessages`、展开区（任务目标/最终回报/子会话记录/`MessageBubble` 引入）。
  - 根 div 保留单行布局；`role="button"`、`aria-label={`子代理调用记录：${item.agent}`}`（去掉 `aria-expanded`）；`onClick={() => onOpen(item)}`。
  - 尾部改为 `<span ...>查看 <ChevronRight size={12} /></span>`；保留运行中停止 Popconfirm 与 `stopPropagation`。
- [ ] **Step 4: 运行测试确认通过**：`cargo make ui-test-one SubagentCard.test.tsx`，Expected: PASS。
- [ ] **Step 5: Commit**：`git add ... && git commit -m "feat(session): compact subagent status row opens detail page"`。

### Task 2: SubagentDetailView 组件

**Files:**
- Create: `crates/desktop/frontend/src/components/session/SubagentDetailView.tsx`
- Create: `crates/desktop/frontend/src/components/session/__tests__/SubagentDetailView.test.tsx`

**Interfaces:**
- Consumes: `TimelineSubagentItem`、`buildSessionTimeline`、`MessageBubble`、`ToolCallCard`、`SubagentCard`、store `childMessagesBySession` / `fetchChildMessages` / `cancelChildSession`
- Produces:
  ```ts
  export interface SubagentDetailViewProps {
    item: TimelineSubagentItem;
    backLabel: string;
    onBack: () => void;
    onOpenSubagent: (item: TimelineSubagentItem) => void;
  }
  export function SubagentDetailView(props: SubagentDetailViewProps): JSX.Element
  ```

- [ ] **Step 1: 写失败测试** `SubagentDetailView.test.tsx`
  - 用 `useStore.setState({ childMessagesBySession: ... , fetchChildMessages, cancelChildSession })`。
  - 用例 1（完整链路）：传入已缓存的 `c1` 消息（assistant 文本「子代理回复」+ role tool envelope `{name:'read_file',args:'{}',result:'秘密结果',status:'completed'}`）以及 `report: '[explorer] 最终结果'`、`goal: '定位入口'`；断言 `返回主会话`、`定位入口`、`最终结果`、`子代理回复`、`read_file` 可见，`秘密结果` 不可见，点击返回触发 `onBack`。
  - 用例 2（触发拉取）：空缓存时挂载，断言 `fetchChildMessages` 被以 `c1` 调用且显示加载中。
  - 用例 3（未创建子会话）：`childSessionId: null`，断言显示「子会话尚未创建」且 `fetchChildMessages` 未调用。
  - 用例 4（嵌套子代理）：子会话消息为 `role: 'tool'` 的 envelope `name:'subagent'`（`args` 含 agent/prompt，`result` 含 `{"session_id":"c2"}`），断言渲染子代理状态条，点击触发 `onOpenSubagent` 参数含 `agent`。
- [ ] **Step 2: 运行测试确认失败**：`cargo make ui-test-one SubagentDetailView.test.tsx`，Expected: FAIL（模块不存在）。
- [ ] **Step 3: 实现** `SubagentDetailView.tsx`
  - `useEffect`：`if (!childSessionId || childMessages !== undefined) return; void fetchChildMessages(childSessionId).catch(() => {});`
  - 顶栏：`<button type="button" aria-label={backLabel} onClick={onBack}><ArrowLeft .../>{backLabel}</button>`、`item.agent`、状态徽标（复用 `statusLabel` 风格，可本地实现或导出）、运行中 Popconfirm 停止 `cancelChildSession(childSessionId)`。
  - 内容：`item.goal` 区块、`item.report !== null` 区块（`stripAgentPrefix`）、子会话区域按空态/加载/无消息/时间线四态分支。
  - 时间线：`useMemo(() => buildSessionTimeline(childMessages ?? []), [childMessages])`；`message`→`MessageBubble`；`tool`→`ToolCallCard`；`subagent`→`SubagentCard item={item} onOpen={onOpenSubagent}`；`summary`→不渲染（子会话无摘要）。
- [ ] **Step 4: 运行测试确认通过**：`cargo make ui-test-one SubagentDetailView.test.tsx`，Expected: PASS。
- [ ] **Step 5: Commit**：`git add ... && git commit -m "feat(session): add subagent detail page"`。

### Task 3: ChatArea 主子页面导航与滚动恢复

**Files:**
- Modify: `crates/desktop/frontend/src/components/session/ChatArea.tsx`
- Create: `crates/desktop/frontend/src/components/session/__tests__/ChatArea.test.tsx`

**Interfaces:**
- Consumes: `SubagentCard` 新 `onOpen`、`SubagentDetailView` props（Task 2）
- Produces: ChatArea 内部 `subagentStack: TimelineSubagentItem[]`；子代理状态条点击入栈；子页面返回出栈。

- [ ] **Step 1: 写失败集成测试** `ChatArea.test.tsx`
  - `useStore.setState` 提供最小状态：`currentSession`（id `s1` 的最小 Session）、`messages` 含一条用户消息「主会话内容」与一条 role tool envelope `name:'subagent'`（`args: JSON.stringify({agent:'explorer',prompt:'查找入口'})`, `result: JSON.stringify({session_id:'c1'})`）、`childSessions` 含 `c1`、`childMessagesBySession: { c1: [assistant 消息「子代理回复」] }`、`fetchChildMessages`/`cancelChildSession`/`fetchSummaries`/`fetchChildSessions`/`openSessionLog` 等 `vi.fn()`。
  - 渲染 `<ChatArea />`：断言 `主会话内容` 可见；点击 `子代理调用记录：explorer` 后断言 `返回主会话` 与 `子代理回复` 可见；将消息容器 `scrollTop` 预设值（`Object.defineProperty` 可写）后点击返回，断言 `主会话内容` 可见且返回按钮消失。
  - 若子组件依赖 store 字段过多，可在测试中 `vi.mock` 掉无关面板（`./SessionLogPanel`、`./TaskPanel`、`./PlanTimeline`、`../management/ExecutionStatusBar`、`./SessionIntentSelector`），不得 mock `SubagentCard` / `SubagentDetailView`。
- [ ] **Step 2: 运行测试确认失败**：`cargo make ui-test-one ChatArea.test.tsx`，Expected: FAIL（无返回按钮/子页面）。
- [ ] **Step 3: 实现** `ChatArea.tsx`
  - 新增 `const [subagentStack, setSubagentStack] = useState<TimelineSubagentItem[]>([]);`、`const savedScrollTopRef = useRef(0);`，引入 `TimelineSubagentItem` 类型与 `SubagentDetailView`。
  - `openSubagent = useCallback((item) => { if (subagentStack.length === 0 && messagesContainerRef.current) savedScrollTopRef.current = messagesContainerRef.current.scrollTop; setSubagentStack((s) => [...s, item]); }, [subagentStack.length])`。
  - `handleSubagentBack = useCallback(() => setSubagentStack((s) => s.slice(0, -1)), [])`。
  - 当前会话 id 变化的 effect 中 `setSubagentStack([])`；新增 effect：栈长度回 0 且 `savedScrollTopRef.current > 0` 时恢复 `messagesContainerRef.current.scrollTop`。
  - `const viewingSubagent = subagentStack[subagentStack.length - 1] ?? null;` 消息流滚动容器内：`viewingSubagent ? <SubagentDetailView item={viewingSubagent} backLabel={subagentStack.length > 1 ? '返回上一级' : '返回主会话'} onBack={handleSubagentBack} onOpenSubagent={openSubagent} /> : <原有主时间线及流式/loading/error 区块>`。
  - 自动滚动 effect 条件追加 `!viewingSubagent`；主时间线 `SubagentCard` 传 `onOpen={openSubagent}`；顶栏 `{messages.length} 条消息` 保持。
- [ ] **Step 4: 运行测试确认通过**：`cargo make ui-test-one ChatArea.test.tsx`，Expected: PASS。
- [ ] **Step 5: Commit**：`git add ... && git commit -m "feat(session): switch chat area to subagent detail page with back"`。

### Task 4: ToolCallCard 折叠态单行化

**Files:**
- Modify: `crates/desktop/frontend/src/components/session/MessageBubble.tsx:175-221`
- Create: `crates/desktop/frontend/src/components/session/__tests__/MessageBubble.test.tsx`

**Interfaces:**
- Produces: `ToolCallCard` props 不变；折叠态不再渲染参数预览行。

- [ ] **Step 1: 写失败测试** `MessageBubble.test.tsx`
  - 渲染 `<ToolCallCard name="read_file" args='{"path":"a.txt"}' result="文件内容" status="completed" />`。
  - 断言 `read_file` 与 `completed` 可见；`a.txt`、`文件内容` 均不可见。
  - 点击按钮后断言 `参数`、`结果`、`a.txt`、`文件内容` 可见。
- [ ] **Step 2: 运行测试确认失败**：`cargo make ui-test-one MessageBubble.test.tsx`，Expected: FAIL（折叠态仍显示参数预览）。
- [ ] **Step 3: 实现** `MessageBubble.tsx`
  - 删除 `const truncated = ...` 与 `{!expanded && (...)}` 区块；`prettyResult`、`handleCopy`、展开区保持不变。
- [ ] **Step 4: 运行测试确认通过**：`cargo make ui-test-one MessageBubble.test.tsx`，Expected: PASS。
- [ ] **Step 5: Commit**：`git add ... && git commit -m "feat(session): keep collapsed tool card to single line"`。

### Task 5: 全量验证与看板收尾

**Files:**
- Modify: `openspec/changes/session-display-optimization/tasks.md`
- Modify: `docs/tasks/items/session-display-optimization.md`
- Create: `docs/tasks/items/` 卡进度按脚本回填

- [ ] **Step 1: 运行校验**
  - `cargo make ui-test`
  - `cargo make ui-typecheck`
  - `cargo make ui-lint`
  - `cargo make docs-check`
  - `cargo make board-check`
  - `cargo make flow-check`
  Expected: 全部通过。
- [ ] **Step 2: 勾选 `openspec/changes/session-display-optimization/tasks.md` 全部条目**
- [ ] **Step 3: 提交代码并记录 sha**：`git commit` 后取 `git rev-parse --short HEAD`。
- [ ] **Step 4: 更新任务卡**：`status: 待验收`、`verified: <sha>`；`cargo make board-check` 通过；再推进 `已完成` 后执行 `cargo make board-archive`。
