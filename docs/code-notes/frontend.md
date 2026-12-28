# 代码说明：前端（crates/desktop/frontend）

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/desktop/frontend/.eslintrc.cjs`

### 原 L1 · 块注释
关联代码：`module.exports = {`

>  @type {import('eslint').Linter.Config}

## `crates/desktop/frontend/e2e/app.spec.ts`

### 原 L6 · 行注释
关联代码：`await expect(page.locator('aside')).toBeVisible();`

> The sidebar should be visible with a "New Chat" or conversation list area

### 原 L12 · 行注释
关联代码：`const toggle = page.locator('button[aria-label*="dark" i], button[aria-label*="theme" i]');`

> Find the theme toggle button (usually in the sidebar footer)

### 原 L16 · 行注释
关联代码：`await expect(page.locator('html')).toHaveClass(/dark/);`

> Check dark class was added

### 原 L23 · 行注释
关联代码：`const settingsBtn = page.locator('button[aria-label*="setting" i], svg.lucide-settings').first();`

> Look for a settings button (gear icon)

### 原 L27 · 行注释
关联代码：`await expect(page.locator('[role="dialog"], .fixed.inset-0')).toBeVisible({ timeout: 3000 });`

> Settings modal should appear

## `crates/desktop/frontend/playwright.config.ts`

### 原 L11 · 行注释
关联代码：`baseURL: 'http://localhost:1420',`

> Tauri dev server or production build

### 原 L15 · 行注释
关联代码：`webServer: process.env.CI`

> For Tauri E2E testing, run the app with `cargo tauri dev` first
> Then point tests to the webview URL (default: http://localhost:1420)
> webServer.command 默认在配置文件所在目录执行，无需再写相对路径

## `crates/desktop/frontend/src/api/agents.ts`

### 原 L9 · 块注释
关联代码：`export const listAgents = () => rpc<AgentSummary[]>('agents.list_agents');`

>  列出当前生效的 agent 定义（内置 + 全局 + 项目）。

### 原 L12 · 块注释
关联代码：`export const getAgent = (id: string) => rpc<AgentDetail>('agents.get_agent', { id });`

>  读取单个 agent 定义的完整信息与磁盘原文。

### 原 L15 · 块注释
关联代码：`export const saveAgent = (input: AgentSaveInput) => {`

>  保存 agent 定义（表单字段或源码原文）。

### 原 L28 · 块注释
关联代码：`export const deleteAgent = (source: 'global' | 'project', id: string) =>`

>  删除指定来源的 agent 定义；`removed: false` 表示文件不存在。

### 原 L32 · 块注释
关联代码：`export const renderAgent = (fields: AgentFields) =>`

>  把表单字段渲染为 Markdown 原文（无副作用）。

### 原 L36 · 块注释
关联代码：`export const parseAgent = (raw: string) =>`

>  把 Markdown 原文解析为表单字段（无副作用）。

### 原 L40 · 块注释
关联代码：`export const cancelSubagent = (sessionId: string) =>`

>  取消某个子会话上仍在跑的子代理任务；`cancelled: false` 表示已结束。

## `crates/desktop/frontend/src/api/clarification.ts`

### 原 L3 · 块注释
关联代码：`export interface PendingClarification {`

>  待回答的澄清问题。

### 原 L10 · 块注释
关联代码：`export async function getPendingClarification(`

>  读取会话当前待回答的澄清问题；无则返回 null。

## `crates/desktop/frontend/src/api/config.ts`

### 原 L17 · 行注释
关联代码：`export async function listProviders(): Promise<ProviderStatus[]> {`

> ── Provider Commands ──

### 原 L29 · 块注释
关联代码：`export async function fetchProviderModels(`

>  让 provider 重新拉取 `/models`，返回最新缓存。失败时后端保留旧缓存。

### 原 L72 · 行注释
关联代码：`export async function getModels(): Promise<ModelConfig[]> {`

> ── Model Commands ──

### 原 L92 · 行注释
关联代码：`export async function updateSettings(key: string, value: string): Promise<void> {`

> ── Settings Commands ──

### 原 L102 · 行注释
关联代码：`export async function listTools(): Promise<ToolInfo[]> {`

> ── Tool Commands ──

### 原 L116 · 行注释
关联代码：`export async function createSystemPrompt(`

> ── System Prompt Commands ──

### 原 L142 · 行注释
关联代码：`export async function getLifecycleConfig(): Promise<LifecycleConfig> {`

> ── Lifecycle Commands ──

## `crates/desktop/frontend/src/api/management.ts`

### 原 L48 · 行注释
关联代码：`export async function getSkillsEnv(): Promise<CliStatus> {`

> ── Skill Commands ──

### 原 L130 · 行注释
关联代码：`export async function listWorkflows(): Promise<WorkflowInfo[]> {`

> ── Workflow Commands ──

### 原 L184 · 行注释
关联代码：`export async function listMcpConnections(): Promise<McpConnectionInfo[]> {`

> ── MCP Commands ──

### 原 L257 · 行注释
关联代码：`export async function listRuntimes(): Promise<RuntimeInfo[]> {`

> ── Runtime Commands ──

### 原 L390 · 行注释
关联代码：`export async function createPersona(params: CreatePersonaParams): Promise<PersonaInfo> {`

> ── Persona Commands ──

### 原 L443 · 行注释
关联代码：`export async function getMemoryConfig(): Promise<MemoryConfig> {`

> ── Memory Commands ──

### 原 L469 · 行注释
关联代码：`export async function listProjects(): Promise<Project[]> {`

> ── Project Commands ──

### 原 L497 · 块注释
关联代码：`export async function getProjectDiff(projectId: string, path: string): Promise<string> {`

>  取单个文件的 unified patch 文本；非 git 仓库返回 "(not a git repository)"。

### 原 L535 · 行注释
关联代码：`export async function getProjectGitStatus(projectId: string): Promise<GitStatusInfo> {`

> ── Project Git Commands ──

## `crates/desktop/frontend/src/api/prompts.ts`

### 原 L3 · 块注释
关联代码：`export type PromptOverrideScope = 'global' | 'project';`

>  覆盖层：全局配置目录或项目工作区。

### 原 L6 · 块注释
关联代码：`export interface PromptCatalogItem {`

>  一条提示词在界面上的完整视图。

### 原 L18 · 块注释
关联代码：`export const listPromptCatalog = () => rpc<PromptCatalogItem[]>('prompt.list_catalog');`

>  列出全部生效提示词（内置 + 全局覆盖 + 项目覆盖）。

### 原 L21 · 块注释
关联代码：`export const savePromptOverride = (id: string, body: string, scope: PromptOverrideScope) =>`

>  写入一层覆盖，返回覆盖文件路径。

### 原 L25 · 块注释
关联代码：`export const resetPromptOverride = (id: string, scope: PromptOverrideScope) =>`

>  删除单条覆盖，回落到低优先级层。

### 原 L29 · 块注释
关联代码：`export const resetAllPromptOverrides = (scope: PromptOverrideScope) =>`

>  清空一层的全部覆盖。

## `crates/desktop/frontend/src/api/rpc.ts`

### 原 L3 · 块注释
关联代码：`export const rpc = <T>(method: string, params: Record<string, unknown> = {}) =>`

>  通用协议入口：转发到常驻 daemon。

## `crates/desktop/frontend/src/api/session.ts`

### 原 L44 · 块注释
关联代码：`export async function listChildSessions(sessionId: string): Promise<Session[]> {`

>  列出某个父会话的全部子代理子会话（含运行状态）。

### 原 L84 · 块注释
关联代码：`export async function getSessionTaskState(sessionId: string): Promise<SessionTaskRecord | null> {`

>  读取会话当前任务状态；没有记录返回 null。

### 原 L151 · 块注释
关联代码：`export async function getSessionGitStatus(sessionId: string): Promise<SessionGitStatus> {`

>  查询单个会话 worktree 的分支、未提交改动与未合并提交数。

### 原 L156 · 块注释
关联代码：`export async function getSessionDeleteRisk(sessionId: string): Promise<SessionDeleteRisk> {`

>  删除会话前的风险预检（未提交文件与未合并提交）。

## `crates/desktop/frontend/src/api/shellProcess.ts`

### 原 L3 · 块注释
关联代码：`export interface ShellProcessStatus {`

>  后台进程状态：与 protocol 层 serde 表示一致。

### 原 L10 · 块注释
关联代码：`export interface ShellProcessInfo {`

>  后台 shell 进程摘要。

### 原 L22 · 块注释
关联代码：`export function listShellProcesses(): Promise<ShellProcessInfo[]> {`

>  拉取后台进程列表。

### 原 L27 · 块注释
关联代码：`export function killShellProcess(id: string): Promise<{ killed: boolean }> {`

>  结束后台进程树。

## `crates/desktop/frontend/src/api/tauri.ts`

### 原 L1 · 行注释
关联代码：`export * from './session';`

> Barrel file — re-exports all Tauri IPC API functions by domain.
> Existing imports (`import * as api from '../api/tauri'`) continue to work.
> New consumers may import directly from the domain file for clarity:
>   import { createSession } from '../api/session';
>   import { listProviders } from '../api/config';

## `crates/desktop/frontend/src/App.tsx`

### 原 L41 · 行注释
关联代码：`}`

> Not running in Tauri (e.g. browser dev)

### 原 L79 · 行注释
关联代码：`}`

> Not in Tauri

### 原 L89 · 行注释
关联代码：`useEffect(() => {`

> Init dark mode on mount

### 原 L98 · 行注释
关联代码：`useEffect(() => {`

> 子代理报告：只在报告所属会话就是当前会话时刷新消息，避免串进别的聊天流。

### 原 L120 · 行注释
关联代码：`useEffect(() => {`

> Listen for execution_log events

### 原 L130 · 行注释
关联代码：`useEffect(() => {`

> 会话日志：实时条目按当前会话过滤后追加

### 原 L140 · 行注释
关联代码：`useEffect(() => {`

> 会话日志：回合结束收起实时区，面板打开时刷新历史列表

### 原 L155 · 行注释
关联代码：`useEffect(() => {`

> LLM 调用事件只携带摘要；原文由面板在展开时按需请求。

### 原 L165 · 行注释
关联代码：`useEffect(() => {`

> 审批/澄清监听绑定在应用生命周期，不随聊天页卸载而丢失队列。

### 原 L175 · 行注释
关联代码：`useEffect(() => {`

> 任务清单 / DAG 推送：只接受当前会话的状态，避免串台。

### 原 L231 · 块注释
关联代码：`{`

>  Top Bar — always visible, draggable for frameless window

### 原 L263 · 块注释
关联代码：`{`

>  Window controls

### 原 L287 · 块注释
关联代码：`{`

>  Main Row — Col.RowItem is both a Col item and a Row container (no extra <Row>)

## `crates/desktop/frontend/src/components/chat/SessionGitBadge.tsx`

### 原 L7 · 块注释
关联代码：`function errorText(err: unknown): string {`

>  从任意错误值提取可读文本。

### 原 L12 · 块注释
关联代码：`function shortBranch(branch: string): string {`

>  将 `ai/<session-id>` 缩短展示，其余分支名原样返回。

### 原 L24 · 块注释
关联代码：`export function SessionGitBadge({ sessionId }: SessionGitBadgeProps = {}) {`

>  会话页顶部 Git 徽标与「归档并合并 / 放弃会话」操作。

## `crates/desktop/frontend/src/components/common/CodeBlock.tsx`

### 原 L80 · 行注释
关联代码：`monaco.editor.defineTheme('agentDark', {`

> Configure Monaco to match our dark/light theme

### 原 L116 · 行注释
关联代码：`editor.updateOptions({ readOnly: true });`

> Enable cmd/ctrl+click for selection, disable editing

## `crates/desktop/frontend/src/components/common/DirectoryPicker.tsx`

### 原 L11 · 块注释
关联代码：`export function DirectoryPicker({ value, onChange, placeholder, disabled }: DirectoryPickerProps) {`

> Directory picker that opens the system's native folder selection dialog.
> Wraps Tauri's `@tauri-apps/plugin-dialog` `open()` with directory filter.

## `crates/desktop/frontend/src/components/common/ManagerPageLayout.tsx`

### 原 L13 · 块注释
关联代码：`icon: ReactNode;`

>  Icon element displayed in the header gradient badge

### 原 L15 · 块注释
关联代码：`title: string;`

>  Page title

### 原 L17 · 块注释
关联代码：`subtitle?: string;`

>  Subtitle shown below the title

### 原 L19 · 块注释
关联代码：`headerActions?: ReactNode;`

>  Optional action buttons rendered on the right side of the header

### 原 L21 · 块注释
关联代码：`searchBar?: ReactNode;`

>  Optional search / filter bar rendered below the header top row

### 原 L23 · 块注释
关联代码：`onBack?: () => void;`

>  When provided, renders a back button on the left of the header

### 原 L25 · 块注释
关联代码：`className?: string;`

>  Additional classes applied to the outer container

### 原 L27 · 块注释
关联代码：`children: ReactNode;`

>  Main scrollable content

### 原 L30 · 行注释
关联代码：`tabs?: TabConfig[];`

> ── Tabs configuration ──
>  Tab definitions — when provided, renders a horizontal tab bar in the header

### 原 L33 · 块注释
关联代码：`activeTab?: string;`

>  Controlled active tab key (defaults to first tab)

### 原 L35 · 块注释
关联代码：`onTabChange?: (key: string) => void;`

>  Callback when active tab changes

### 原 L52 · 行注释
关联代码：`const [internalTab, setInternalTab] = useState(tabs?.[0]?.key ?? '');`

> Uncontrolled fallback: manage active tab internally

### 原 L64 · 块注释
关联代码：`{`

>  Header

### 原 L67 · 块注释
关联代码：`{`

>  Title + search section — border-b only when no tabs

### 原 L99 · 块注释
关联代码：`{`

>  Tab bar — sits flush below padding, its border-b separates header from content

### 原 L123 · 块注释
关联代码：`{`

>  Content

## `crates/desktop/frontend/src/components/common/ModuleBar.tsx`

### 原 L92 · 块注释
关联代码：`{`

>  Module icons

### 原 L173 · 块注释
关联代码：`{`

>  Bottom: Theme + Settings

## `crates/desktop/frontend/src/components/common/scopeLabels.ts`

### 原 L1 · 块注释
关联代码：`export function scopeStatusLabel(status: string): string {`

> 资源作用域状态标签 → 中文说明。
>
> 后端 `ScopeStatus::label()` 是稳定英文标识；这里集中做展示映射，
> 未知状态原样返回，避免静默丢信息。

## `crates/desktop/frontend/src/components/common/Sidebar.tsx`

### 原 L22 · 行注释
关联代码：`const [editingId, setEditingId] = useState<string | null>(null);`

> ── Local state ──

### 原 L24 · 行注释
关联代码：`const [editingId, setEditingId] = useState<string | null>(null);`

> Session editing

### 原 L28 · 行注释
关联代码：`const [showArchived, setShowArchived] = useState(false);`

> Archive filter

### 原 L31 · 行注释
关联代码：`const [deleteTargetId, setDeleteTargetId] = useState<string | null>(null);`

> 删除归档会话前的风险预检

### 原 L36 · 行注释
关联代码：`const handleOpenDelete = async (id: string) => {`

> ── Session risk-aware delete ──

### 原 L58 · 行注释
关联代码：`useEffect(() => {`

> ── Load projects ──
> Load projects on mount

### 原 L64 · 行注释
关联代码：`if (list.length > 0) {`

> Auto-activate the most recent project

### 原 L85 · 行注释
关联代码：`}`

> Backend command not yet available

### 原 L90 · 行注释
关联代码：`const filteredSessions = sessions.filter(`

> ── Session grouping ──

### 原 L103 · 行注释
关联代码：`for (const [, sessList] of sessionsByProject) {`

> Sort sessions within each project: most recent first

### 原 L110 · 行注释
关联代码：`const projectIds = [...projects]`

> Active project first, then rest sorted by last updated (most recent first)

### 原 L122 · 行注释
关联代码：`const handleStartEdit = (sess: { id: string; title: string }) => {`

> ── Handlers ──

### 原 L144 · 行注释
关联代码：`const existing = projects.find((p) => p.path === folderPath);`

> Check if a project with this path already exists

### 原 L171 · 行注释
关联代码：`}`

> Not running in Tauri

### 原 L177 · 行注释
关联代码：`useStore.getState().setPendingProjectId(projectId ?? null);`

> Set pending project so WelcomePage can create session under it

### 原 L179 · 行注释
关联代码：`useStore.getState().setCurrentView('chat');`

> Navigate to welcome page

### 原 L184 · 行注释
关联代码：`const getMostRecentSession = useCallback(`

> Helper: get most recent session for a project (or null)

### 原 L202 · 行注释
关联代码：`const renderSessionItem = (sess: Session) => (`

> ── Render helpers ──

### 原 L293 · 块注释
关联代码：`{`

>  Project header — actions via right-click dropdown menu

### 原 L332 · 块注释
关联代码：`{`

>  Sessions nested under project

### 原 L355 · 块注释
关联代码：`{`

>  Filter toggle

### 原 L379 · 块注释
关联代码：`{`

>  Empty state

### 原 L388 · 块注释
关联代码：`{`

>  Active project at top

### 原 L395 · 块注释
关联代码：`{`

>  Spacer to push inactive projects to bottom

### 原 L400 · 块注释
关联代码：`{`

>  All other projects at bottom (collapsed)

### 原 L408 · 块注释
关联代码：`{`

>  Uncategorized sessions

### 原 L423 · 块注释
关联代码：`{`

>  Bottom bar

## `crates/desktop/frontend/src/components/common/WelcomePage.tsx`

### 原 L9 · 块注释
关联代码：`function errorText(err: unknown): string {`

>  从任意错误值提取可读文本。

### 原 L14 · 块注释
关联代码：`function isGitNotInitializedText(text: string): boolean {`

>  判断失败是否源于项目 Git 尚未初始化或没有任何提交。

### 原 L30 · 块注释
关联代码：`const [gitInitPrompt, setGitInitPrompt] = useState<{`

>  Git 未初始化时待确认的会话参数（弹确认框）。

### 原 L40 · 块注释
关联代码：`const createAndSend = async (`

>  创建会话成功后写入待生效任务模式并发送首条消息。

### 原 L73 · 行注释
关联代码：`const title = prompt.trim().slice(0, 30) || 'New Chat';`

> 默认：会话标题截取第一个问题的内容

### 原 L87 · 块注释
关联代码：`const handleConfirmGitInit = async () => {`

>  确认初始化 Git 后重试创建会话并发送首条消息。

## `crates/desktop/frontend/src/components/management/__tests__/DiffViewer.test.tsx`

### 原 L4 · 行注释
关联代码：`vi.mock('react-diff-viewer-continued', () => ({`

> 用轻量替身替代真实 diff 组件，直接回显两侧内容。

### 原 L18 · 块注释
关联代码：`function makePair(overrides: Partial<ProjectFilePair> = {}): ProjectFilePair {`

>  构造一个默认的内容对，按需覆盖字段。

## `crates/desktop/frontend/src/components/management/__tests__/InstallProgressBar.test.tsx`

### 原 L39 · 行注释
关联代码：`act(() => {`

> 进度对象再次变化（例如尾部日志更新），不应重置已完成定时器

## `crates/desktop/frontend/src/components/management/__tests__/McpManagerPage.test.tsx`

### 原 L132 · 行注释
关联代码：`expect(screen.getByText(/自动刷新失败/)).toBeTruthy();`

> 若拒绝未被捕获，vitest 会以 Unhandled Rejection 使本用例失败。

## `crates/desktop/frontend/src/components/management/__tests__/ProjectChangesSection.test.tsx`

### 原 L13 · 行注释
关联代码：`vi.mock('../DiffViewer', () => ({`

> 替身 diff 组件只回显内容对，避免在测试环境加载真实高亮实现。

### 原 L25 · 块注释
关联代码：`function makePair(overrides: Partial<ProjectFilePair> = {}): ProjectFilePair {`

>  构造一个默认的内容对，按需覆盖字段。

### 原 L90 · 行注释
关联代码：`fireEvent.click(screen.getByText('a.ts'));`

> 收起后重新展开，应复用缓存。

### 原 L112 · 行注释
关联代码：`fireEvent.click(screen.getByText('src'));`

> 目录节点可折叠

## `crates/desktop/frontend/src/components/management/__tests__/ProjectFileTree.test.tsx`

### 原 L49 · 行注释
关联代码：`expect(screen.getByText('a.ts')).toBeTruthy();`

> 默认展开一层，文件可见

## `crates/desktop/frontend/src/components/management/AgentEditDrawer.tsx`

### 原 L111 · 块注释
关联代码：`function validateForm(id: string, fields: AgentFields): string | null {`

>  校验表单；返回错误文案，通过时返回 null。

### 原 L132 · 块注释
关联代码：`export function AgentEditDrawer({ open, mode, detail, onClose, onSaved }: AgentEditDrawerProps) {`

>  Agent 编辑抽屉：表单与 Markdown 源码双模式，支持内置定义复制覆盖。

### 原 L241 · 行注释
关联代码：`if (view === 'form') {`

> 源码模式下说明与模型以原文为准，只校验 ID。

## `crates/desktop/frontend/src/components/management/AgentsPanel.tsx`

### 原 L22 · 块注释
关联代码：`export function AgentsPanel() {`

>  Agent 定义列表：来源、模式与可用状态，支持新建、编辑与删除。

## `crates/desktop/frontend/src/components/management/DiffViewer.tsx`

### 原 L5 · 块注释
关联代码：`function isDarkTheme(): boolean {`

>  读取当前主题是否为暗色（由 <html class="dark"> 决定）。

### 原 L10 · 块注释
关联代码：`export function DiffViewer({ path, pair }: { path: string; pair: ProjectFilePair }) {`

> 文件改动阅读器：直接把后端返回的前后完整内容交给 react-diff-viewer-continued，
> 行内 diff、着色与折叠全部由该组件负责，这里只处理主题同步与边界提示。

### 原 L17 · 行注释
关联代码：`useEffect(() => {`

> 监听 <html> 的 class 变化，跟随应用主题切换。

## `crates/desktop/frontend/src/components/management/HealthCenter.tsx`

### 原 L96 · 行注释
关联代码：`}, []);`

> eslint-disable-next-line react-hooks/exhaustive-deps

### 原 L103 · 行注释
关联代码：`const runtimeStatuses = runtimes.map((rt) => {`

> Build runtime status list from runtimes

### 原 L113 · 行注释
关联代码：`const update = versionUpdates.find((u) => u.runtime_type === rt.runtime_type);`

> Check if there's an update for this runtime

### 原 L138 · 块注释
关联代码：`{`

>  Header

### 原 L171 · 块注释
关联代码：`{`

>  Loading state

### 原 L179 · 块注释
关联代码：`{`

>  Version updates

### 原 L252 · 块注释
关联代码：`{`

>  Runtime status

### 原 L283 · 块注释
关联代码：`{`

>  Disk usage

### 原 L353 · 块注释
关联代码：`{`

>  Empty state when everything is healthy

## `crates/desktop/frontend/src/components/management/InstallSkillDrawer.tsx`

### 原 L51 · 行注释
关联代码：`setTimeout(() => previewSource(initialSource), 0);`

> Trigger preview on next tick after state flush

### 原 L138 · 行注释
关联代码：`} finally {`

> error handled in store

### 原 L173 · 块注释
关联代码：`{`

>  Source

### 原 L208 · 块注释
关联代码：`{`

>  Preview skills

### 原 L264 · 块注释
关联代码：`{`

>  Agents

### 原 L324 · 块注释
关联代码：`{`

>  Scope

### 原 L361 · 块注释
关联代码：`{`

>  Copy toggle

## `crates/desktop/frontend/src/components/management/McpManagerPage.tsx`

### 原 L24 · 行注释
关联代码：`const STATUS_CONFIG: Record<`

> ── Status helpers ──

### 原 L68 · 行注释
关联代码：`function LogViewerModal({ serverId, serverName }: { serverId: string; serverName: string }) {`

> ── Log Viewer Modal ──

### 原 L86 · 块注释
关联代码：`{`

>  Header

### 原 L111 · 块注释
关联代码：`{`

>  Log content

### 原 L145 · 行注释
关联代码：`export function McpManagerPage() {`

> ── Main Page ──

### 原 L177 · 行注释
关联代码：`useEffect(() => {`

> 仅页面可见时每 5 秒刷新连接状态；隐藏时暂停，轮询失败被捕获并展示，不产生未处理 rejection。

### 原 L252 · 块注释
关联代码：`{`

>  Empty state

### 原 L263 · 块注释
关联代码：`{`

>  Connection cards

### 原 L273 · 块注释
关联代码：`{`

>  Top row

### 原 L275 · 块注释
关联代码：`{`

>  Status icon

### 原 L286 · 块注释
关联代码：`{`

>  Name + Status

### 原 L310 · 块注释
关联代码：`{`

>  Status detail (error message, etc.)

### 原 L317 · 块注释
关联代码：`{`

>  Action buttons

### 原 L335 · 块注释
关联代码：`{`

>  Action buttons

### 原 L375 · 块注释
关联代码：`{`

>  Stats bar (when ready or degraded)

### 原 L391 · 块注释
关联代码：`{`

>  Expandable tools

### 原 L430 · 块注释
关联代码：`{`

>  Loading

### 原 L438 · 块注释
关联代码：`{`

>  Auto-refresh error banner

### 原 L448 · 块注释
关联代码：`{`

>  Error banner

### 原 L466 · 块注释
关联代码：`{`

>  Add MCP Server Dialog

### 原 L532 · 块注释
关联代码：`{`

>  Runtime hint

## `crates/desktop/frontend/src/components/management/MemoryManagerPage.tsx`

### 原 L18 · 块注释
关联代码：`function parseExtraArgs(text: string, label: string): ParseResult {`

>  解析 extra_args JSON 文本框，要求为空或 JSON 对象。

### 原 L187 · 块注释
关联代码：`{`

>  Provider 设置

### 原 L360 · 块注释
关联代码：`{`

>  记忆文件

## `crates/desktop/frontend/src/components/management/PersonaManagerPage.tsx`

### 原 L293 · 块注释
关联代码：`{`

>  Error state

### 原 L300 · 块注释
关联代码：`{`

>  Loading

### 原 L307 · 块注释
关联代码：`{`

>  Empty state

### 原 L316 · 块注释
关联代码：`{`

>  Persona cards grid

### 原 L325 · 块注释
关联代码：`{`

>  Default badge

### 原 L332 · 块注释
关联代码：`{`

>  Header: icon + name

### 原 L347 · 块注释
关联代码：`{`

>  Description

### 原 L354 · 块注释
关联代码：`{`

>  System prompt preview

### 原 L361 · 块注释
关联代码：`{`

>  Meta info

### 原 L367 · 块注释
关联代码：`{`

>  Actions

### 原 L387 · 块注释
关联代码：`{`

>  Dialogs

### 原 L401 · 块注释
关联代码：`{`

>  Delete confirmation

## `crates/desktop/frontend/src/components/management/ProjectBindingPanel.tsx`

### 原 L104 · 块注释
关联代码：`{`

>  Header

### 原 L122 · 块注释
关联代码：`{`

>  Loading state

### 原 L130 · 块注释
关联代码：`{`

>  Project list - empty state

### 原 L139 · 块注释
关联代码：`{`

>  Project list

### 原 L244 · 块注释
关联代码：`{`

>  Add project form

## `crates/desktop/frontend/src/components/management/ProjectChangesSection.tsx`

### 原 L8 · 块注释
关联代码：`const statusStyles: Record<string, { label: string; className: string }> = {`

>  文件状态徽标样式：新增绿 / 修改琥珀 / 删除红 / 重命名蓝 / 未跟踪与类型变更灰。

### 原 L54 · 块注释
关联代码：`interface InternalDir {`

>  目录树的中间结构，便于自底向上聚合增删行数。

### 原 L62 · 块注释
关联代码：`function buildFileTree(changes: ProjectFileChange[]): TreeNode[] {`

>  把扁平的 path 列表按 `/` 分段构造成嵌套目录树。

### 原 L121 · 块注释
关联代码：`export function ProjectChangesSection() {`

>  右侧区块：项目改动文件目录树与按需展开的行内 diff。

## `crates/desktop/frontend/src/components/management/ProjectDetailPanel.tsx`

### 原 L14 · 块注释
关联代码：`type PanelTab = 'changes' | 'files' | 'session' | 'output';`

>  右侧面板的标签页。

### 原 L30 · 块注释
关联代码：`export function ProjectDetailPanel() {`

>  右侧区块：以标签页切换 改动 / 文件 / 会话 / 输出（支持收起/展开）。

### 原 L66 · 行注释
关联代码：`}`

> 单条失败不影响整体

### 原 L77 · 行注释
关联代码：`useEffect(() => {`

> 面板内展示当前会话的回合数据，切换会话时重新拉取。

### 原 L83 · 行注释
关联代码：`const projectChangesRequested = useStore((s) => s.projectChangesRequested);`

> Git 状态条「变更 / Diff」按钮通过 store 请求切换到改动标签。

## `crates/desktop/frontend/src/components/management/ProjectFileTree.tsx`

### 原 L7 · 块注释
关联代码：`function TreeNodeRow({`

>  递归渲染单个树节点，目录可展开/折叠，文件点击预览。

### 原 L73 · 块注释
关联代码：`export function ProjectFileTree() {`

>  右侧「文件」页：项目目录树 + 文件名搜索 + 文件预览。

### 原 L92 · 行注释
关联代码：`useEffect(() => {`

> 项目切换或挂载时拉取文件树，默认展开一层目录

### 原 L130 · 行注释
关联代码：`useEffect(() => {`

> 搜索防抖 250ms，清空后回到树视图

## `crates/desktop/frontend/src/components/management/ProjectGitBar.tsx`

### 原 L7 · 块注释
关联代码：`function errorText(err: unknown): string {`

>  从任意错误值提取可读文本。

### 原 L15 · 块注释
关联代码：`export function ProjectGitBar() {`

>  项目详情页顶部 Git 状态条与操作区（无 props，读 activeProjectId 与 gitSlice）。

## `crates/desktop/frontend/src/components/management/ProjectOutputSection.tsx`

### 原 L4 · 块注释
关联代码：`interface OutputRow {`

>  统一的输出行结构。

### 原 L26 · 行注释
关联代码：`const rows: OutputRow[] = [`

> 合并全局执行日志与实时 execute 阶段条目

## `crates/desktop/frontend/src/components/management/ProjectSessionInfo.tsx`

### 原 L12 · 块注释
关联代码：`function latestPersona(logs: TurnLogSummary[]): string {`

>  取最近一条日志（按 started_at 倒序）的人设名。

### 原 L19 · 块注释
关联代码：`function topModels(logs: TurnLogSummary[]): Array<{ model: string; count: number }> {`

>  按 model_id 计数，降序取前 3。

### 原 L38 · 行注释
关联代码：`useEffect(() => {`

> 切换项目 / 会话后刷新日志列表

### 原 L70 · 块注释
关联代码：`{`

>  基本信息

### 原 L96 · 块注释
关联代码：`{`

>  用量汇总

### 原 L122 · 块注释
关联代码：`{`

>  模型分布 Top 3

## `crates/desktop/frontend/src/components/management/RuntimeCard.tsx`

### 原 L177 · 块注释
关联代码：`{`

>  Header

### 原 L239 · 块注释
关联代码：`{`

>  Installed versions

## `crates/desktop/frontend/src/components/management/RuntimeManagerPage.tsx`

### 原 L23 · 行注释
关联代码：`const RUNTIME_LABELS: Record<RuntimeType, { icon: string; color: string }> = {`

> ── Runtime display config ──

### 原 L36 · 行注释
关联代码：`function InstallDialog({ rt: runtimeType, onClose }: { rt: RuntimeType; onClose: () => void }) {`

> ── Install Dialog ──

### 原 L62 · 行注释
关联代码：`export function InstallProgressBar() {`

> ── Install Progress Bar ──

### 原 L161 · 行注释
关联代码：`export function RuntimeManagerPage() {`

> ── Main Page ──

### 原 L191 · 行注释
关联代码：`const q = searchQuery.toLowerCase();`

> Filtered lists

### 原 L209 · 行注释
关联代码：`const generateReport = useCallback(async () => {`

> Generate diagnostic report

### 原 L242 · 行注释
关联代码：`useEffect(() => {`

> Keyboard shortcuts

### 原 L264 · 行注释
关联代码：`useEffect(() => {`

> Auto-select first runtime when runtimes load

### 原 L278 · 行注释
关联代码：`useEffect(() => {`

> Auto-dismiss error after 8 seconds

### 原 L333 · 块注释
关联代码：`{`

>  运行时列表 tab — 全高左右布局，独立滚动

### 原 L355 · 块注释
关联代码：`{`

>  左侧运行时 tab 列表

### 原 L392 · 块注释
关联代码：`{`

>  右侧详情区域 — 独立滚动

### 原 L419 · 块注释
关联代码：`{`

>  非 versions tab 保持 max-width 约束

### 原 L454 · 块注释
关联代码：`{`

>  PATH conflicts

### 原 L530 · 块注释
关联代码：`{`

>  System runtimes

### 原 L590 · 块注释
关联代码：`{`

>  Empty state

### 原 L599 · 块注释
关联代码：`{`

>  Skeleton loading

### 原 L624 · 块注释
关联代码：`{`

>  Error toast at top-right

### 原 L659 · 块注释
关联代码：`{`

>  Install dialog

### 原 L664 · 块注释
关联代码：`{`

>  Install progress bar

## `crates/desktop/frontend/src/components/management/SkillDetailPanel.tsx`

### 原 L52 · 行注释
关联代码：`} finally {`

> error handled in store

### 原 L73 · 行注释
关联代码：`} finally {`

> error handled in store

## `crates/desktop/frontend/src/components/management/SkillManagerPage.tsx`

### 原 L341 · 行注释
关联代码：`}`

> error handled in store

### 原 L359 · 行注释
关联代码：`}`

> error handled in store

## `crates/desktop/frontend/src/components/management/ToolManagerPage.tsx`

### 原 L8 · 行注释
关联代码：`const CATEGORY_ORDER = ['file', 'exec', 'net', 'time', 'mcp', 'other'];`

> ── 分类配置 ──

### 原 L25 · 行注释
关联代码：`interface BadgeConfig {`

> ── 徽标 ──

### 原 L61 · 行注释
关联代码：`export function ToolManagerPage() {`

> ── 主页面 ──

### 原 L174 · 块注释
关联代码：`{`

>  外部工具入口：扩展工具通过 MCP 服务器接入，添加后自动出现在"外部"分组

### 原 L187 · 块注释
关联代码：`{`

>  错误状态

### 原 L195 · 块注释
关联代码：`{`

>  加载状态

### 原 L203 · 块注释
关联代码：`{`

>  空状态

### 原 L211 · 块注释
关联代码：`{`

>  分类分组

## `crates/desktop/frontend/src/components/management/VersionSelector.tsx`

### 原 L16 · 行注释
关联代码：`function getLifecycle(v: RuntimeVersion): VersionLifecycle {`

> Helper to determine lifecycle from version data

### 原 L59 · 块注释
关联代码：`{`

>  Header

### 原 L62 · 块注释
关联代码：`{`

>  Search

### 原 L75 · 块注释
关联代码：`{`

>  Version list

### 原 L88 · 块注释
关联代码：`{`

>  Recommended section

### 原 L125 · 块注释
关联代码：`{`

>  All versions

### 原 L155 · 块注释
关联代码：`{`

>  Footer

## `crates/desktop/frontend/src/components/management/VersionTimeline.tsx`

### 原 L10 · 行注释
关联代码：`function parseVersion(v: string): number[] {`

> ── Version comparison helpers ──

### 原 L30 · 行注释
关联代码：`function getVersionLifecycle(v: RuntimeVersion, allSorted: RuntimeVersion[]): VersionLifecycle {`

> ── Lifecycle heuristics ──

### 原 L33 · 行注释
关联代码：`if (allSorted.length > 0 && allSorted[0].version === v.version) return 'latest';`

> Newest version is "latest"

### 原 L35 · 行注释
关联代码：`if (v.lts) return 'lts';`

> Has LTS codename → LTS

### 原 L37 · 行注释
关联代码：`if (v.is_stable && allSorted.length > 0) {`

> Stable but not LTS → determine by age

### 原 L48 · 行注释
关联代码：`const DOT_COLORS: Record<VersionLifecycle, string> = {`

> ── Dot color per lifecycle ──

### 原 L58 · 行注释
关联代码：`export function VersionTimeline({`

> ── Component ──

### 原 L65 · 行注释
关联代码：`const sorted = [...versions].sort((a, b) => compareVersions(b.version, a.version));`

> Sort newest → oldest

### 原 L78 · 块注释
关联代码：`{`

>  Vertical timeline line

### 原 L98 · 块注释
关联代码：`{`

>  Timeline dot

### 原 L105 · 块注释
关联代码：`{`

>  Version info

### 原 L120 · 块注释
关联代码：`{`

>  Date

### 原 L129 · 块注释
关联代码：`{`

>  Current marker

## `crates/desktop/frontend/src/components/management/WorkflowManagerPage.tsx`

### 原 L142 · 块注释
关联代码：`{`

>  Execution history

### 原 L203 · 块注释
关联代码：`{`

>  Variables & Secrets

### 原 L249 · 块注释
关联代码：`{`

>  AI Generate Dialog

## `crates/desktop/frontend/src/components/session/__tests__/ChatArea.test.tsx`

### 原 L103 · 行注释
关联代码：`Element.prototype.scrollIntoView = vi.fn(() => {`

> 返回后不能有延迟的自动滚底把位置覆盖掉。

## `crates/desktop/frontend/src/components/session/__tests__/ClarificationBar.test.tsx`

### 原 L303 · 行注释
关联代码：`await emit(request({ id: 'clarification-1', session_id: 'sess-1' }));`

> 同一请求的事件晚到，不应重复入队。

### 原 L307 · 行注释
关联代码：`await emit(request({ id: 'clarification-2', title: '第二个请求', session_id: 'sess-1' }));`

> 不同 id 的事件正常入队。

### 原 L351 · 行注释
关联代码：`expect(screen.getByTestId('clarification-bar')).toBeTruthy();`

> 请求仍保留在队列中，按钮可再次点击。

## `crates/desktop/frontend/src/components/session/__tests__/sessionTimeline.test.ts`

### 原 L232 · 行注释
关联代码：`expect(first.calls.map((call) => call.id)).toEqual(['t1', 't2', 't3']);`

> 合并后展开的单项顺序保持原顺序

### 原 L309 · 行注释
关联代码：`const noLive = buildTurnBlocks([`

> 首个项就是用户消息时不产出空的 live 块

## `crates/desktop/frontend/src/components/session/ChatArea.tsx`

### 原 L25 · 块注释
关联代码：`parentSessionId: string | null;`

>  该项位于哪个会话的消息流：null 表示主时间线，否则为父级子会话 id。

### 原 L49 · 块注释
关联代码：`const VISIBLE_WINDOW = 50;`

>  长会话仅渲染末尾窗口内的轮次，其余通过「加载更早消息」按窗口增量展开。

### 原 L52 · 块注释
关联代码：`const ChatAreaHeader = memo(function ChatAreaHeader() {`

>  顶部状态栏：只订阅其自身展示所需字段，避免消息流更新触发重渲染。

### 原 L118 · 行注释
关联代码：`useEffect(() => {`

> 切换会话时刷新该会话的 Git 状态。

### 原 L143 · 行注释
关联代码：`const viewingSubagent = useMemo(() => {`

> 子页面优先取所属时间线中的最新项刷新状态与回报，避免停留在打开时的旧快照。

### 原 L176 · 行注释
关联代码：`if (subagentStack.length === 1) skipAutoScrollRef.current = true;`

> 回到主会话这一跳要跳过自动滚底，否则会覆盖稍后恢复的滚动位置。

### 原 L181 · 行注释
关联代码：`const liveToolItems = useMemo<TimelineToolItem[]>(`

> 仍在执行的调用转为实时时间线项，与已落库时间线合并后按轮次展示。

### 原 L237 · 行注释
关联代码：`useEffect(() => {`

> 返回主会话时恢复打开子页面前的滚动位置，恢复后清空避免跨会话误用。

### 原 L253 · 行注释
关联代码：`}, [currentSession?.id]);`

> eslint-disable-line react-hooks/exhaustive-deps

### 原 L257 · 行注释
关联代码：`}, [currentSession?.id]);`

> eslint-disable-line react-hooks/exhaustive-deps

### 原 L274 · 块注释
关联代码：`{`

>  Top status bar — session context badges

### 原 L279 · 块注释
关联代码：`{`

>  Message stream

### 原 L300 · 块注释
关联代码：`<div className="space-y-3">`

>  单一时间线容器：历史消息、工具、子代理、摘要与流式实时内容统一排布，避免脱离时间线。

### 原 L341 · 块注释
关联代码：`{`

>  Streaming content

### 原 L346 · 块注释
关联代码：`{`

>  Loading

### 原 L354 · 块注释
关联代码：`{`

>  Error

### 原 L378 · 块注释
关联代码：`{`

>  Scroll button

### 原 L393 · 块注释
关联代码：`{`

>  澄清提示卡：需要澄清时展示在输入行上方

### 原 L407 · 块注释
关联代码：`{`

>  Input area

### 原 L410 · 块注释
关联代码：`{`

>  后台进程：本会话运行中的 shell 进程，可展开关闭

### 原 L412 · 块注释
关联代码：`{`

>  工具审批：输入框上方的内联确认条，不弹窗

### 原 L414 · 块注释
关联代码：`{`

>  澄清问题：非模态面板挂在输入框上方

## `crates/desktop/frontend/src/components/session/ChatInput.tsx`

### 原 L26 · 行注释
关联代码：`const currentSession = useStore((s) => s.currentSession);`

> Model state

### 原 L37 · 行注释
关联代码：`}, []);`

> eslint-disable-line react-hooks/exhaustive-deps

### 原 L39 · 行注释
关联代码：`useEffect(() => {`

> Sync model selector with session when it changes

### 原 L46 · 行注释
关联代码：`const match = buildModelOptions(providers).find(`

> 旧会话没有 provider：尝试按裸 model_id 匹配当前缓存，匹配不到就保留原值。

### 原 L193 · 块注释
关联代码：`{`

>  Bottom toolbar — task mode + model selector

### 原 L196 · 块注释
关联代码：`{`

>  Model selector pill

## `crates/desktop/frontend/src/components/session/ClarificationBar.tsx`

### 原 L13 · 块注释
关联代码：`export function ClarificationBar() {`

> 非模态澄清面板。请求按到达顺序排队，用户可继续使用聊天区其它功能。

### 原 L29 · 行注释
关联代码：`useEffect(() => {`

> 刷新或切换会话后重放该会话尚未回答的澄清请求，避免面板消失后回合永久挂起。

### 原 L42 · 行注释
关联代码：`});`

> 重放失败不阻塞其它功能；事件通道仍可接收后续请求。

## `crates/desktop/frontend/src/components/session/ClarifyPrompt.tsx`

### 原 L10 · 块注释
关联代码：`export function ClarifyPrompt({ question, round, max_rounds, onDismiss }: ClarifyPromptProps) {`

>  需要向用户澄清时的轻量提示卡；只做展示，回复由聊天输入行负责。

## `crates/desktop/frontend/src/components/session/MessageBubble.tsx`

### 原 L150 · 块注释
关联代码：`export function ToolCallCard({`

>  工具调用卡片：折叠展示摘要，展开查看参数与结果。

### 原 L181 · 块注释
关联代码：`}`

>  剪贴板不可用时忽略

## `crates/desktop/frontend/src/components/session/phaseLabel.ts`

### 原 L1 · 块注释
关联代码：`const PHASE_LABELS: Record<string, string> = {`

> 流式阶段到中文文案的映射。
>
> 未知阶段回落到通用文案，避免前端升级滞后时显示原始英文或空白。

### 原 L19 · 块注释
关联代码：`export function phaseLabel(phase: string | null | undefined): string {`

>  返回阶段的展示文案；未登记阶段回落为「处理中...」。

## `crates/desktop/frontend/src/components/session/RawPayloadViewer.tsx`

### 原 L17 · 行注释
关联代码：`}`

> 非 JSON 内容按原文呈现。

## `crates/desktop/frontend/src/components/session/SessionConfigPanel.tsx`

### 原 L43 · 行注释
关联代码：`}, []);`

> eslint-disable-line react-hooks/exhaustive-deps

### 原 L68 · 块注释
关联代码：`{`

>  Model selection

### 原 L89 · 块注释
关联代码：`{`

>  Persona selection

### 原 L111 · 块注释
关联代码：`{`

>  Tools section — collapsible

### 原 L166 · 块注释
关联代码：`{`

>  Skills hint

### 原 L176 · 块注释
关联代码：`{`

>  Workspace section

### 原 L224 · 块注释
关联代码：`{`

>  MCP section — collapsible

### 原 L276 · 块注释
关联代码：`{`

>  Action buttons

### 原 L305 · 块注释
关联代码：`function ToolRiskBadges({ tool }: { tool: ToolInfo }) {`

>  工具风险徽标：只读 / 可写 / 外部。

### 原 L338 · 块注释
关联代码：`function ToolParameters({ tool }: { tool: ToolInfo }) {`

>  参数表：名称 / 类型 / 是否必填。

## `crates/desktop/frontend/src/components/session/SessionShellProcessBar.tsx`

### 原 L7 · 块注释
关联代码：`export function SessionShellProcessBar() {`

>  会话后台进程入口：只显示本会话运行中的 shell 进程，展开可手动关闭。

### 原 L36 · 行注释
关联代码：`const running: ShellProcessInfo[] = processes`

> 进程归属会话：只保留本会话、运行中的条目，按启动时间排序。

## `crates/desktop/frontend/src/components/session/sessionTimeline.ts`

### 原 L3 · 块注释
关联代码：`export type SubagentStatus = 'calling' | 'running' | 'completed' | 'failed' | 'stopped';`

>  子代理卡片状态；`running` 表示子会话仍有后台任务。

### 原 L27 · 块注释
关联代码：`goal: string;`

>  一句话目标；优先取 brief.goal，其次 prompt 首行。

### 原 L51 · 块注释
关联代码：`export interface ToolCount {`

>  工具组内某工具名的调用次数。

### 原 L57 · 块注释
关联代码：`export interface TimelineToolGroupItem {`

>  连续工具调用合并后的展示项。

### 原 L73 · 块注释
关联代码：`export interface TurnBlock {`

>  以一条用户消息开头的轮次块。

### 原 L93 · 块注释
关联代码：`function parseJson(raw: string): unknown {`

>  解析 JSON；失败返回 `null`。

### 原 L112 · 块注释
关联代码：`function collectToolCalls(message: Message, calls: Map<string, CallInfo>): number {`

>  解析助手行持久化的 `tool_calls`（兼容 `{id, function:{name, arguments}}` 与扁平形态）。

### 原 L139 · 块注释
关联代码：`function parseToolEnvelope(content: string): ParsedToolEnvelope | null {`

>  判断实时工具消息是否使用 `{name,args,result,status}` envelope。

### 原 L182 · 块注释
关联代码：`export function buildSessionTimeline(`

> 把父会话消息折叠为按时间/调用顺序排列的展示项：
> - 跳过仅承载 `tool_calls` 的空助手行；
> - 统一实时 envelope 与历史 `tool_name` 工具行为工具卡；
> - `subagent` 调用提升为子代理项，按 `tool_call_id = child_session_id` 吸收回报，
>   旧数据无标记时按 `[agent_id] ` 前缀回退匹配最近未关联的子代理项。

### 原 L235 · 行注释
关联代码：`const legacy = LEGACY_REPORT_RE.exec(content);`

> 旧数据回报：无 tool_name 标记的 `[agent_id] 结果` 归属到尚未收报告的同类子代理。

### 原 L323 · 行注释
关联代码：`for (const summary of summaries) {`

> 摘要区间对应消息不在当前列表时兜底展示，避免摘要丢失。

### 原 L338 · 块注释
关联代码：`export function groupConsecutiveTools(items: TimelineItem[]): TurnActivityItem[] {`

>  把连续的工具项合并为一个工具组，非工具项原样通过。

### 原 L389 · 块注释
关联代码：`export function buildTurnBlocks(items: TimelineItem[]): TurnBlock[] {`

>  按用户消息把时间线切分为轮次块，并提取每轮最后一条助手消息为最终回复。

### 原 L396 · 行注释
关联代码：`if (user === null && pending.length === 0) return;`

> 既无用户消息也无内容的空块不产出。

### 原 L399 · 行注释
关联代码：`let lastNonSummary = pending.length - 1;`

> 尾部可能紧跟摘要项：最后一条非摘要项若为助手正文，仍应作为本轮最终回复直接可见。

## `crates/desktop/frontend/src/components/session/SubagentCard.tsx`

### 原 L25 · 块注释
关联代码：`export function SubagentCard({`

>  主消息流内的子代理状态条：只展示一行执行状态，点击进入子页面查看完整链路。

## `crates/desktop/frontend/src/components/session/SubagentDetailView.tsx`

### 原 L53 · 块注释
关联代码：`export function SubagentDetailView({`

>  子代理子页面：替换消息流区域展示子代理完整回复链路，顶部可返回。

### 原 L66 · 行注释
关联代码：`const [nestedChildSessions, setNestedChildSessions] = useState<Session[]>([]);`

> 嵌套子代理的子会话列表（含运行状态）需按当前子会话单独查询，store 只缓存当前主会话的子列表。

### 原 L73 · 行注释
关联代码：`void Promise.resolve(fetchChildMessages(childSessionId)).catch(() => {});`

> 拉取失败由 store 记录日志；这里吞掉 reject 避免未处理异常，页面仍可返回。

### 原 L77 · 行注释
关联代码：`useEffect(() => {`

> 运行中的子会话每 2 秒轮询一次消息，卸载或结束后停止。

### 原 L92 · 行注释
关联代码：`api`

> 列表失败不影响子会话内容展示。

## `crates/desktop/frontend/src/components/session/TaskModeSwitch.tsx`

### 原 L4 · 块注释
关联代码：`const MODES: Array<{ value: TaskMode; label: string; hint: string }> = [`

>  三档任务模式；顺序与后端枚举一致。

### 原 L11 · 块注释
关联代码：`export function TaskModeSwitch() {`

> 会话任务模式切换。
>
> 切换只影响下一回合：进行中的回合已按启动时的模式锁定工具与提示片段。

### 原 L22 · 行注释
关联代码：`const mode: TaskMode = currentSession?.task_mode ?? pendingTaskMode;`

> 无会话（欢迎页）时切换的是待生效模式，建会话后应用。

## `crates/desktop/frontend/src/components/session/TaskPanel.tsx`

### 原 L6 · 块注释
关联代码：`const MAX_BODY_HEIGHT = 'max-h-40';`

>  看板正文的最大高度（rem）；超出部分内部滚动，避免挤占聊天区。

### 原 L37 · 块注释
关联代码：`function TodoView({ todos }: { todos: TodoItem[] }) {`

>  线性清单：按数组顺序即执行顺序。

### 原 L55 · 块注释
关联代码：`function DagView({ task }: { task: DagTaskState }) {`

>  任务图：按依赖关系展示节点状态与输出摘要。

### 原 L116 · 块注释
关联代码：`export function TaskPanel() {`

> 当前会话的任务面板。
>
> 没有任务状态时整块不渲染，避免占用聊天区；模式由 `TaskModeSwitch` 控制。
> 看板正文限高滚动，并可收起为单行标题，避免长清单挤占聊天区。

## `crates/desktop/frontend/src/components/session/ToolApprovalBar.tsx`

### 原 L9 · 块注释
关联代码：`export function approvalSummary(request: ToolApprovalRequest): string {`

> 单行审批摘要：优先取 shell 的 `command`，其次回退到参数 JSON。
>
> 只取第一行并截断，保证提示条不会把聊天区顶高；完整参数在「详情」里看。

### 原 L26 · 块注释
关联代码：`export function ToolApprovalBar() {`

> 工具审批内联提示条。
>
> 挂在聊天输入框上方，不遮挡、不拦截其它操作。并发请求按到达顺序排队，
> 逐个确认；没有待确认请求时渲染为空。

### 原 L42 · 行注释
关联代码：`useEffect(() => {`

> 换到下一条请求时收起详情，避免把上一条的参数当成这一条。

## `crates/desktop/frontend/src/components/session/ToolGroupCard.tsx`

### 原 L12 · 块注释
关联代码：`export function ToolGroupCard({ calls, counts, status }: ToolGroupCardProps) {`

>  连续工具调用聚合卡片：折叠展示计数摘要，展开逐个查看工具调用。

## `crates/desktop/frontend/src/components/session/TurnActivity.tsx`

### 原 L66 · 块注释
关联代码：`function summarize(items: TurnActivityItem[]): { steps: number; text: string } {`

>  汇总本轮步骤数、工具计数（按工具名首次出现顺序）与子代理数。

### 原 L91 · 块注释
关联代码：`export function TurnActivity({`

>  单轮活动聚合区：折叠展示摘要，展开按顺序渲染消息、工具组、子代理与摘要。

## `crates/desktop/frontend/src/components/settings/__tests__/SettingsModal.test.tsx`

### 原 L63 · 行注释
关联代码：`vi.mocked(api.listProviders).mockResolvedValue([provider('deepseek', 'DeepSeek')]);`

> 关闭期间后端数据发生变化

## `crates/desktop/frontend/src/components/settings/PromptCatalogSection.tsx`

### 原 L7 · 块注释
关联代码：`const CATEGORY_LABELS: Array<[string, string]> = [`

>  分类展示名与固定顺序；未知分类追加在末尾。

### 原 L25 · 块注释
关联代码：`const CONTRACT_NOTES: Record<string, string> = {`

>  与解析器耦合的分类：改动字段名会让对应解析失败。

### 原 L38 · 块注释
关联代码：`function groupByCategory(items: PromptCatalogItem[]): Array<[string, PromptCatalogItem[]]> {`

>  按分类分组，保持固定顺序。

### 原 L64 · 块注释
关联代码：`export function PromptCatalogSection() {`

>  内置提示词管理：分类列表 + 正文编辑 + 覆盖保存/恢复默认。

### 原 L79 · 行注释
关联代码：`const [unlockTarget, setUnlockTarget] = useState<PromptCatalogItem | null>(null);`

> 内置提示词与解析器耦合：选中后先只读，确认「高级编辑」才解锁。

### 原 L88 · 行注释
关联代码：`useEffect(() => {`

> daemon 写盘后会广播；收到即重新拉取，避免两个窗口各自改覆盖后视图过期。

### 原 L103 · 行注释
关联代码：`setUnlockedId(null);`

> 换条目即回到只读，避免顺手把上一条的解锁状态带过来。

## `crates/desktop/frontend/src/components/settings/PromptForm.tsx`

### 原 L5 · 块注释
关联代码：`export function PromptForm() {`

>  新建会话系统提示词的表单。

## `crates/desktop/frontend/src/components/settings/providerForm.ts`

### 原 L1 · 块注释
关联代码：`export function isValidProviderId(id: string): boolean {`

>  自定义提供商表单的纯辅助函数。

### 原 L3 · 块注释
关联代码：`export function isValidProviderId(id: string): boolean {`

>  校验 provider id：非空、首字符 [a-z0-9]、其余 [a-z0-9_-]、长度 ≤64。

### 原 L8 · 块注释
关联代码：`export type HeaderRow = { key: string; value: string };`

>  Headers 编辑行。

### 原 L11 · 块注释
关联代码：`export const CLIENT_KIND_OPTIONS: Array<{ value: string; label: string }> = [`

>  协议下拉选项（与后端 ClientKind 序列化名一致）。

### 原 L24 · 块注释
关联代码：`export function headerRowsToMap(rows: HeaderRow[]): Record<string, string> {`

> 把 Headers 行转换为对象：key/value 去首尾空白，丢弃空 key，后写覆盖先写。

### 原 L37 · 块注释
关联代码：`export function headerKeysToRows(keys: string[]): HeaderRow[] {`

>  编辑已有 provider 时，用 header_keys 生成初始行（值留空，需用户重填）。

## `crates/desktop/frontend/src/components/settings/SettingsContent.tsx`

### 原 L20 · 块注释
关联代码：`mode: 'page' | 'modal';`

>  页面模式带侧栏与整页布局；弹窗模式只输出顶部 Tab 与内容区。

### 原 L22 · 块注释
关联代码：`active?: boolean;`

>  为 true（或变化为 true）时刷新设置数据。

### 原 L26 · 块注释
关联代码：`export function SettingsContent({ mode, active = true }: SettingsContentProps) {`

>  设置页与设置弹窗共享的内容实现：Tab 导航、数据加载与各设置面板。

### 原 L36 · 行注释
关联代码：`useEffect(() => {`

> 依赖完整（含 active 与各加载函数），避免弹窗重开时读取旧闭包。

### 原 L111 · 块注释
关联代码：`{`

>  Sidebar tabs — vertical with categories

## `crates/desktop/frontend/src/components/settings/SettingsModal.tsx`

### 原 L9 · 块注释
关联代码：`export function SettingsModal({ isOpen, onClose }: SettingsModalProps) {`

> 设置弹窗：外壳只负责遮罩/标题栏，内容与设置页共享 SettingsContent。
> 每次打开（isOpen 变为 true）都会重新挂载并触发数据刷新。

## `crates/desktop/frontend/src/components/settings/SettingsPage.tsx`

### 原 L3 · 块注释
关联代码：`export function SettingsPage() {`

>  系统设置页：复用共享设置内容组件。

## `crates/desktop/frontend/src/components/settings/tabs/ConversationTab.tsx`

### 原 L7 · 块注释
关联代码：`function getDefaultWorkspacePath(): string {`

> 默认工作空间：按系统生成占位默认值（~ 或 %USERPROFILE%）。
> 未设置时不把占位值写回后端，由后端使用应用数据目录兜底。

### 原 L26 · 块注释
关联代码：`export function ConversationTab() {`

>  对话管理 Tab：默认工作空间与自动生命周期配置。

### 原 L64 · 行注释
关联代码：`}`

> Not in Tauri

## `crates/desktop/frontend/src/components/settings/tabs/PromptsTab.tsx`

### 原 L6 · 块注释
关联代码：`export function PromptsTab() {`

>  提示词 Tab：会话系统提示词 + 内置提示词目录。

## `crates/desktop/frontend/src/components/settings/tabs/ProvidersTab.tsx`

### 原 L35 · 行注释
关联代码：`const PROVIDER_HINTS: Record<string, { hint: string; docs?: string }> = {`

> Provider metadata for Rig-backed configuration hints

### 原 L57 · 块注释
关联代码：`export function ProvidersTab() {`

>  模型提供商 Tab：默认模型、provider 列表与编辑/新增表单。

### 原 L87 · 行注释
关联代码：`const configuredProviders = providers.filter((p) => p.configured || p.is_custom);`

> 已配置的提供商与未配置的预设模板严格分开：左栏只列已配置项，
> 预设模板只在「添加提供商」选择器里出现。

### 原 L113 · 块注释
关联代码：`const fillForm = (provider: ProviderStatus) => {`

>  用 provider 已有信息填充表单（编辑/配置共用）。

### 原 L167 · 块注释
关联代码：`const buildHeadersPayload = (): Record<string, string> | undefined => {`

>  Headers 提交：编辑时用户未填任何值则省略（后端保留原值）；否则整体替换。

### 原 L171 · 行注释
关联代码：`if (!isAddingCustom && !formHeaders.some((r) => r.value.trim() !== '')) return undefined;`

> 预填自已有 provider 时，仅当用户填了值才整体替换，否则保持后端原值。

### 原 L267 · 行注释
关联代码：`void useEffect;`

> 未使用的引用占位，保持原有导出/依赖结构

### 原 L414 · 块注释
关联代码：`{`

>  Provider-specific hint

### 原 L507 · 块注释
关联代码：`{`

>  Provider hint

## `crates/desktop/frontend/src/components/settings/tabs/RuntimeTab.tsx`

### 原 L16 · 块注释
关联代码：`export function RuntimeTab() {`

>  运行环境 Tab：运行时安装目录与网络代理。

### 原 L43 · 行注释
关联代码：`}`

> ignore

## `crates/desktop/frontend/src/main.tsx`

### 原 L10 · 行注释
关联代码：`}`

> localStorage 不可用（隐私模式/配额满）时忽略，错误日志不是关键路径

## `crates/desktop/frontend/src/modelOptions.ts`

### 原 L3 · 块注释
关联代码：`export interface ModelOption {`

>  会话模型选择器的选项值：`provider::model_id`，避免跨 provider 同名歧义。

### 原 L13 · 块注释
关联代码：`export function buildModelOptions(providers: ProviderStatus[]): ModelOption[] {`

>  把 provider 缓存展开成扁平选项（只保留已配置的 provider）。

### 原 L30 · 块注释
关联代码：`export function parseModelValue(value: string): { provider: string; modelId: string } {`

>  解析选项值；不含分隔符时视为旧格式，provider 留空由后端推断。

### 原 L37 · 块注释
关联代码：`export function toModelValue(provider: string | undefined, modelId: string): string {`

>  把会话里的 `(provider, model_id)` 还原成选项值；provider 为空时退回裸 id。

## `crates/desktop/frontend/src/store/__tests__/sessionSlice.test.ts`

### 原 L27 · 行注释
关联代码：`...({`

> 流式发送由另一个 slice 提供，这里注入替身以便断言「消息是否发送」。

## `crates/desktop/frontend/src/store/__tests__/skillSlice.test.ts`

### 原 L76 · 行注释
关联代码：`vi.mocked(api.checkSkillUpdates).mockClear();`

> The combined store must resolve to the skill action, not the runtime one.

## `crates/desktop/frontend/src/store/__tests__/streamChunk.test.ts`

### 原 L28 · 行注释
关联代码：`return {`

> 用真实 set/get 驱动；把缺省字段补齐为可选访问所需形态。

### 原 L131 · 行注释
关联代码：`store.setState({`

> 模拟已切到会话 s2：B 正在展示自己的流式内容。

## `crates/desktop/frontend/src/store/approvalSlice.ts`

### 原 L6 · 块注释
关联代码：`export interface ApprovalSlice {`

>  工具审批与澄清请求的全局队列及事件监听。

### 原 L25 · 块注释
关联代码：`let approvalListenersBound = false;`

>  全局仅绑定一次事件监听，避免重复订阅。

### 原 L62 · 行注释
关联代码：`await rpc('tool.respond_tool_approval', { id: current.id, approved });`

> 审批通道在常驻 daemon，必须走 JSON-RPC。

### 原 L65 · 行注释
关联代码：`console.error('Failed to respond to tool approval:', err);`

> 请求可能已失效；无论结果如何都出队继续下一个。

### 原 L91 · 行注释
关联代码：`});`

> 事件通道不可用时不影响其它功能。

### 原 L125 · 行注释
关联代码：`console.error('Failed to respond to clarification:', err);`

> 保留当前请求并显示可重试错误，避免 RPC 失败时丢失请求导致回合挂起。

### 原 L154 · 行注释
关联代码：`});`

> 事件通道不可用时不影响其它功能。

## `crates/desktop/frontend/src/store/gitSlice.ts`

### 原 L7 · 块注释
关联代码：`export interface GitSlice {`

>  项目 Git 状态、会话 Git 状态与分支/归档/放弃操作的 slice。

### 原 L35 · 块注释
关联代码：`let gitListenersCleanup: (() => void) | null = null;`

>  当前生效的监听清理函数；null 表示未绑定，保证初始化幂等。

### 原 L39 · 块注释
关联代码：`const ensureGitListeners = (): (() => void) => {`

>  注册 branch_merged 监听；重复调用返回同一清理函数。

### 原 L67 · 行注释
关联代码：`}`

> 非 Tauri 环境（如单元测试）忽略事件订阅失败

### 原 L77 · 块注释
关联代码：`const reloadAfterProjectChange = async (projectId?: string | null) => {`

>  项目级 Git 写操作后刷新项目状态与会话列表。

## `crates/desktop/frontend/src/store/index.ts`

### 原 L24 · 行注释
关联代码：`export interface StreamSlice {`

> Cross-slice method for streaming (spans messages + UI state)

### 原 L56 · 块注释
关联代码：`pendingTaskMode: TaskMode;`

>  欢迎页（无会话）选中的任务模式，建会话时生效。

### 原 L108 · 行注释
关联代码：`sendMessageStream: async (`

> sendMessageStream spans both conversation and UI state

### 原 L148 · 行注释
关联代码：`if (get().currentSession?.id === sendSessionId) {`

> 回合结束：实时区收起，事件侧（session_log_done）负责刷新历史列表。
> 已切到别的会话时不得改写当前会话的回合状态。

## `crates/desktop/frontend/src/store/lifecycleSlice.ts`

### 原 L43 · 行注释
关联代码：`try {`

> 归档即终态：委托 gitSlice 执行提交 + 合并回基线流程。

## `crates/desktop/frontend/src/store/mcpSlice.ts`

### 原 L13 · 块注释
关联代码：`mcpRuntimeSuggestion: RuntimeSuggestion | null;`

>  Runtime suggestion for the current MCP command (for add dialog)

### 原 L17 · 行注释
关联代码：`logViewerServerId: string | null;`

> Log viewer state

### 原 L54 · 块注释
关联代码：`checkMcpCommandRuntime: (command: string) => Promise<void>;`

>  Check runtime availability for the current MCP command

### 原 L94 · 行注释
关联代码：`const rtSuggestion = await api.suggestRuntimeForCommand(newMcpCommand.trim());`

> Infer runtime type from command

### 原 L203 · 行注释
关联代码：`get().checkMcpCommandRuntime(cmd);`

> Debounced runtime check could be added here, but for now trigger on command change

### 原 L210 · 行注释
关联代码：`set({ mcpRuntimeSuggestion: null });`

> Reset suggestion when dialog closes

### 原 L213 · 行注释
关联代码：`const { newMcpCommand } = get();`

> Check current command when opening

## `crates/desktop/frontend/src/store/projectSlice.ts`

### 原 L5 · 块注释
关联代码：`export interface ProjectSlice {`

>  项目列表与跨组件面板请求状态。

### 原 L9 · 块注释
关联代码：`projectChangesRequested: boolean;`

>  ProjectGitBar 请求切换到 ProjectDetailPanel 的改动标签。

## `crates/desktop/frontend/src/store/runtimeSlice.ts`

### 原 L25 · 块注释
关联代码：`installProgress: InstallProgress | null;`

>  Current installation progress (null if not installing)

### 原 L29 · 块注释
关联代码：`availableVersions: RuntimeVersion[];`

>  Available versions for the runtime being installed

### 原 L33 · 块注释
关联代码：`versionCache: Record<string, RuntimeVersion[]>;`

>  Cached versions keyed by runtime_type

### 原 L36 · 块注释
关联代码：`installDir: string;`

>  Install directory path

### 原 L45 · 块注释
关联代码：`fetchAvailableVersions: (rt: RuntimeType) => Promise<void>;`

>  Version management

### 原 L51 · 块注释
关联代码：`fetchInstallDir: () => Promise<void>;`

>  Install directory

### 原 L55 · 行注释
关联代码：`projectBindings: BoundProject[];`

> ── Project Binding ──

### 原 L66 · 行注释
关联代码：`healthItems: HealthCheckItem[];`

> ── Health & Updates ──

### 原 L74 · 行注释
关联代码：`pathConflicts: PathConflict[];`

> ── PATH Conflicts & Batch Install ──

### 原 L83 · 行注释
关联代码：`managers: Record<string, VersionManager[]>;`

> ── Version Manager Integration ──

### 原 L93 · 行注释
关联代码：`diskUsage: DiskUsageItem[];`

> ── Disk Usage ──

### 原 L157 · 行注释
关联代码：`const runtimes = await api.listRuntimes();`

> Refresh full runtime list after install

### 原 L177 · 行注释
关联代码：`fetchAvailableVersions: async (rt) => {`

> ── Version Management ──

### 原 L236 · 行注释
关联代码：`fetchInstallDir: async () => {`

> ── Install Directory ──

### 原 L252 · 行注释
关联代码：`const runtimes = await api.listRuntimes();`

> Re-detect runtimes at new location

### 原 L260 · 行注释
关联代码：`fetchProjectBindings: async () => {`

> ── Project Binding ──

### 原 L298 · 行注释
关联代码：`const runtimes = await api.listRuntimes();`

> Refresh runtimes after sync

### 原 L316 · 行注释
关联代码：`fetchHealthStatus: async () => {`

> ── Health & Updates ──

### 原 L321 · 行注释
关联代码：`const items: HealthCheckItem[] = [];`

> Build health items from updates

### 原 L323 · 行注释
关联代码：`set({ versionUpdates: updates, healthItems: items });`

> For now, basic health info — will be enhanced

### 原 L335 · 行注释
关联代码：`}`

> ignore

### 原 L339 · 行注释
关联代码：`fetchPathConflicts: async () => {`

> ── PATH Conflicts & Batch Install ──

### 原 L359 · 行注释
关联代码：`const runtimes = await api.listRuntimes();`

> Refresh runtimes after batch install

### 原 L367 · 行注释
关联代码：`fetchManagers: async (rt) => {`

> ── Version Manager Integration ──

### 原 L423 · 行注释
关联代码：`fetchDiskUsage: async () => {`

> ── Disk Usage ──

## `crates/desktop/frontend/src/store/sessionSlice.ts`

### 原 L27 · 行注释
关联代码：`sessionMode: SessionMode;`

> Execution state

### 原 L31 · 块注释
关联代码：`clarifyPrompt: { question: string; round: number; max_rounds: number } | null;`

>  当前待回复的澄清问题；非空时聊天区展示澄清卡。

### 原 L34 · 行注释
关联代码：`activeTurnId: string | null;`

> ── 会话日志（回合时间线）──
>  本回合 id；由 `beginTurn` 生成并贯穿拆解 / 流式 / 执行。

### 原 L37 · 块注释
关联代码：`liveTurnLog: { turnId: string; entries: TurnLogEntry[] } | null;`

>  当前回合实时条目（随 `session_log` 事件追加）。

### 原 L44 · 行注释
关联代码：`childSessions: Session[];`

> ── 子代理会话（内联卡片展开查看）──

### 原 L46 · 块注释
关联代码：`childMessagesBySession: Record<string, Message[]>;`

>  已加载的子会话消息缓存，按子会话 id 索引。

### 原 L51 · 块注释
关联代码：`taskState: TaskState | null;`

>  当前会话的清单 / DAG；由任务工具推送填充。

### 原 L65 · 块注释
关联代码：`refreshMessages: () => Promise<void>;`

>  重新拉取当前会话的消息（子代理报告到达后调用）。

### 原 L84 · 块注释
关联代码：`setTaskMode: (id: string, mode: TaskMode) => Promise<void>;`

>  修改会话任务模式；下一回合生效。

### 原 L86 · 块注释
关联代码：`setTaskState: (taskState: TaskState | null) => void;`

>  接收 `task_state_updated` 推送的清单或 DAG。

### 原 L89 · 行注释
关联代码：`setSessionMode: (mode: SessionMode) => void;`

> Execution actions

### 原 L94 · 行注释
关联代码：`tools: ToolInfo[];`

> ── Tools state (merged from toolSlice) ──

### 原 L99 · 行注释
关联代码：`systemPrompts: SystemPrompt[];`

> ── System prompts state (merged from promptSlice) ──

### 原 L108 · 行注释
关联代码：`let selectSeq = 0;`

> 每次切换会话递增；过期响应按版本丢弃，避免慢响应覆盖后选中的会话。

### 原 L181 · 行注释
关联代码：`throw err;`

> 把失败抛给调用方（如欢迎页），由页面决定是否引导初始化 Git 或提示。

### 原 L188 · 行注释
关联代码：`const isStale = () => requestId !== selectSeq;`

> 本次请求是否已过期（有更新的切换 / newChat），或当前会话已不是目标会话。

### 原 L198 · 行注释
关联代码：`const ctxJson = await api.getRequestContext(id);`

> Load persisted request context for this session

### 原 L216 · 行注释
关联代码：`isStreaming: false,`

> 切换会话丢弃上一会话的实时流式残留，避免显示到新会话。

### 原 L223 · 行注释
关联代码：`try {`

> 恢复上次落库的清单 / DAG；解析失败按无状态处理，不影响聊天。

### 原 L234 · 行注释
关联代码：`try {`

> 刷新 / 切换会话后，从后端回填仍然待回答的澄清问题。

### 原 L267 · 行注释
关联代码：`get().newChat();`

> 删除当前会话后切换到会话初始页

### 原 L323 · 行注释
关联代码：`selectSeq += 1;`

> 作废进行中的 selectSession，避免其响应把旧会话写回当前视图。

### 原 L383 · 行注释
关联代码：`set((state) => {`

> 切模式只影响下一回合；旧模式的清单/DAG 不再适用，清空面板。

### 原 L402 · 行注释
关联代码：`beginTurn: () => {`

> ── 会话日志 ──

### 原 L414 · 行注释
关联代码：`if (payload.session_id !== get().currentSession?.id) return;`

> 跨会话事件直接丢弃：抽屉只看当前会话。

### 原 L446 · 行注释
关联代码：`fetchChildSessions: async (parentId) => {`

> ── 子代理会话 ──

### 原 L453 · 行注释
关联代码：`if (get().currentSession?.id !== id) return;`

> 会话已切换：丢弃过期结果，避免把别的父会话子列表写进当前视图。

### 原 L490 · 行注释
关联代码：`}`

> 本地存储不可用时仍保留当前会话内宽度。

### 原 L524 · 行注释
关联代码：`setSessionMode: (mode) => set({ sessionMode: mode }),`

> ── Execution Actions ──

### 原 L529 · 行注释
关联代码：`const sessionId = get().currentSession?.id;`

> Add execution log as a visible message in the chat

### 原 L568 · 行注释
关联代码：`fetchTools: async () => {`

> ── Tools (merged from toolSlice) ──

### 原 L590 · 行注释
关联代码：`fetchSystemPrompts: async () => {`

> ── System prompts (merged from promptSlice) ──

## `crates/desktop/frontend/src/store/shellProcessSlice.ts`

### 原 L10 · 块注释
关联代码：`processes: ShellProcessInfo[];`

>  后台进程列表。

### 原 L12 · 块注释
关联代码：`loading: boolean;`

>  是否正在拉取列表。

### 原 L15 · 块注释
关联代码：`loadProcesses: () => Promise<void>;`

>  拉取后台进程列表。

### 原 L17 · 块注释
关联代码：`killProcess: (id: string) => Promise<void>;`

>  结束后台进程并刷新列表。

### 原 L21 · 块注释
关联代码：`export async function subscribeShellProcessChanged(`

>  订阅后台进程变化事件，返回取消函数。

## `crates/desktop/frontend/src/store/skillSlice.ts`

### 原 L25 · 块注释
关联代码：`busy: string | null;`

>  Short name of the operation currently running, or null.

### 原 L49 · 行注释
关联代码：`const refreshInstalled = async () => {`

> Internal refresh helpers. Composite actions use these so that a delegated
> refresh can never reset `busy` or wipe a `skillError` set by the caller.

### 原 L134 · 行注释
关联代码：`await refreshInstalled();`

> A failed or timed-out install may still have written a partial
> result. Re-list so the real on-disk state is visible and can be
> removed, then surface the original error (the refresh has its own).

### 原 L234 · 行注释
关联代码：`set({ scope, updates: null });`

> Update results belong to the previous scope; drop them on switch.

### 原 L236 · 行注释
关联代码：`if (scope === 'project' && !get().projectPath) {`

> Project scope without a chosen directory is an empty state, not an
> error: there is nothing to list yet and the backend would reject it.

## `crates/desktop/frontend/src/store/streamChunk.ts`

### 原 L5 · 块注释
关联代码：`export function applyStreamChunk(`

> 处理一个流式分片：追加内容、合并工具调用、落已完成工具消息、更新阶段，
> 并在 `done` 时把累积内容落为一条 assistant 消息并复位流式状态。
>
> 独立成模块是为了让 `sessionSlice`（确认执行计划）与 `index`（普通发送）
> 共用同一套行为，而不形成 store 内部的循环依赖。

### 原 L18 · 行注释
关联代码：`const sourceId = chunk.session_id || currentSession.id;`

> 来源会话 id：优先分片自带的 session_id，缺失时回退到发送时闭包会话。

### 原 L20 · 行注释
关联代码：`if (currentSession.id && sourceId !== currentSession.id) return;`

> 异会话分片（如子代理流）整体忽略，避免污染当前会话状态。

### 原 L22 · 行注释
关联代码：`if (get().currentSession?.id !== sourceId) return;`

> 发送后已切走：丢弃旧会话实时分片，不得写入新会话可见状态或触发其刷新。

### 原 L30 · 行注释
关联代码：`const pending = get().streamingContent;`

> 工具调用到达前先把已流出的正文落为助手消息，保证「正文 → 工具 → 正文」顺序。

### 原 L45 · 行注释
关联代码：`set((state) => {`

> 并行调用按 id 合并：后到的结果不能把同轮其它调用从列表里挤掉。

### 原 L54 · 行注释
关联代码：`const finished = chunk.tool_calls.filter(`

> 已完成/失败的工具调用落为可见消息。

### 原 L104 · 行注释
关联代码：`get().fetchSummaries(currentSession.id);`

> Refresh summaries after stream completes

## `crates/desktop/frontend/src/store/workflowSlice.ts`

### 原 L73 · 行注释
关联代码：`}`

> silently fail

### 原 L84 · 行注释
关联代码：`}`

> silently fail

### 原 L93 · 行注释
关联代码：`}`

> silently fail

## `crates/desktop/frontend/src/styles/global.css`

### 原 L5 · 块注释
关联代码：`.tui-divider {`

>  ── TUI Stream Styles (structural only, colors use Tailwind theme) ──

### 原 L86 · 块注释
关联代码：`.dark .prose {`

>  Dark mode base overrides

### 原 L242 · 块注释
关联代码：`@layer utilities {`

>  Text truncation utility — apply to any text that might overflow its container

### 原 L272 · 块注释
关联代码：`::-webkit-scrollbar {`

>  ── Custom Scrollbar ──

### 原 L299 · 块注释
关联代码：`* {`

>  Firefox

### 原 L309 · 块注释
关联代码：`.project {`

>  ── 会话/项目列表样式 ──

## `crates/desktop/frontend/src/testSetup.ts`

### 原 L1 · 块注释
关联代码：`class ResizeObserverStub {`

> 测试环境补齐 jsdom 缺失的浏览器 API。
>
> antd 的 Table（响应式列）依赖 ResizeObserver 与 matchMedia，
> jsdom 默认不实现，交给测试用例各自 mock 会重复且易漏。

## `crates/desktop/frontend/src/types/index.ts`

### 原 L5 · 块注释
关联代码：`provider?: string;`

>  会话使用的 provider id；旧会话可能为空串。

### 原 L15 · 块注释
关联代码：`task_mode?: TaskMode;`

>  任务调度模式：auto 由模型选择，todo 强制线性清单，dag 强制任务图。

### 原 L18 · 块注释
关联代码：`parent_session_id?: string | null;`

>  父会话 id；子代理会话才有值

### 原 L20 · 块注释
关联代码：`agent_id?: string | null;`

>  本会话绑定的 agent 定义 id

### 原 L22 · 块注释
关联代码：`kind?: string;`

>  会话类型：primary / subagent

### 原 L24 · 块注释
关联代码：`running?: boolean;`

>  子会话当前是否有后台任务在跑（仅 session.list_children 返回）

### 原 L26 · 块注释
关联代码：`base_branch?: string | null;`

>  会话分支的基线分支名（旧会话为空）

### 原 L28 · 块注释
关联代码：`base_commit?: string | null;`

>  会话分支创建时的基线提交 sha（旧会话为空）

### 原 L30 · 块注释
关联代码：`branch?: string | null;`

>  会话绑定的工作分支名，如 ai/<session-id>（旧会话为空）

### 原 L32 · 块注释
关联代码：`worktree_path?: string | null;`

>  会话 worktree 目录（旧会话为空）

### 原 L36 · 块注释
关联代码：`export interface GitStatusInfo {`

>  项目工作区 Git 状态摘要。

### 原 L47 · 块注释
关联代码：`export interface BranchInfo {`

>  分支列表项。

### 原 L54 · 块注释
关联代码：`export interface GitCommit {`

>  一条提交记录。

### 原 L62 · 块注释
关联代码：`export interface SessionGitStatus {`

>  单个会话 worktree 的 Git 状态。

### 原 L73 · 块注释
关联代码：`export interface SessionDeleteRisk {`

>  删除会话前的风险预检结果。

### 原 L80 · 块注释
关联代码：`export type ArchiveOutcome =`

>  归档并合并的结果（与后端 ArchiveOutcome 的 serde tag 一致）。

### 原 L100 · 块注释
关联代码：`export type TaskMode = 'auto' | 'todo' | 'dag';`

>  任务调度模式；缺失时按 auto 处理。

### 原 L103 · 块注释
关联代码：`export type DagNodeStatus = 'pending' | 'running' | 'completed' | 'failed' | 'skipped';`

>  DAG 节点状态。

### 原 L106 · 块注释
关联代码：`export interface DagNode {`

>  DAG 节点（plan_dag 的产物）。

### 原 L117 · 块注释
关联代码：`export interface DagEdge {`

>  DAG 依赖边：`from` 完成后才执行 `to`。

### 原 L123 · 块注释
关联代码：`export interface TodoItem {`

>  单个清单项（todo_write 的产物）。

### 原 L130 · 块注释
关联代码：`export type TaskState =`

>  会话当前任务状态；来自 `task_state_updated` 事件或会话恢复。

### 原 L148 · 块注释
关联代码：`export function parseTaskState(payload: string): TaskState | null {`

>  解析持久化任务状态载荷；非法 JSON、旧文本或未知 kind 返回 `null`。

### 原 L225 · 块注释
关联代码：`export interface SessionTaskRecord {`

>  持久化的任务状态记录；`payload` 是 `TaskState` 的 JSON 字符串。

### 原 L275 · 块注释
关联代码：`client: string;`

>  协议（ClientKind 序列化名）。

### 原 L277 · 块注释
关联代码：`header_keys: string[];`

>  已配置的 header key 列表；header 值不回传。

### 原 L279 · 块注释
关联代码：`is_custom: boolean;`

>  是否为用户自定义 provider（非内置预设）。

### 原 L289 · 块注释
关联代码：`export interface ProviderModelInput {`

>  手填/编辑模型条目。

### 原 L300 · 块注释
关联代码：`enabledModels?: string[];`

>  已废弃：模型由 `/models` 派生，保留字段仅兼容旧调用。

### 原 L304 · 块注释
关联代码：`headers?: Record<string, string>;`

>  省略表示保持原值；{} 表示清空。

### 原 L318 · 块注释
关联代码：`category: string;`

>  工具分类：file / exec / net / time / mcp / other

### 原 L320 · 块注释
关联代码：`default_enabled: boolean;`

>  是否为默认启用状态

### 原 L324 · 块注释
关联代码：`export interface ToolApprovalRequest {`

>  一次工具审批请求。

### 原 L330 · 块注释
关联代码：`session_id?: string;`

>  发起请求的会话；与当前会话不同说明来自子代理。

### 原 L365 · 块注释
关联代码：`session_id?: string;`

>  分片所属会话；缺省视为当前会话，异会话分片应被忽略。

### 原 L385 · 块注释
关联代码：`export type SkillScope = 'global' | 'project';`

>  Where a skill is installed

### 原 L388 · 块注释
关联代码：`export interface CliStatus {`

>  Result of probing the local `skills` CLI environment

### 原 L397 · 块注释
关联代码：`export interface InstalledSkill {`

>  A skill installed through the `skills` CLI, metadata merged from `SKILL.md`

### 原 L414 · 块注释
关联代码：`export interface AgentOption {`

>  An agent the `skills` CLI can install into

### 原 L416 · 块注释
关联代码：`id: string;`

>  Value accepted by the CLI's `--agent` flag

### 原 L418 · 块注释
关联代码：`name: string;`

>  Human-readable name shown in the UI

### 原 L420 · 块注释
关联代码：`project_path: string;`

>  Project-scoped install path, relative to the workspace root

### 原 L422 · 块注释
关联代码：`global_path?: string | null;`

>  User-scoped install path, relative to the home directory

### 原 L426 · 块注释
关联代码：`export interface RepoSkill {`

>  One skill offered by a repository source

### 原 L432 · 块注释
关联代码：`export interface RepoSkillPreview {`

>  Result of previewing a repository source before installing

### 原 L435 · 块注释
关联代码：`raw: string;`

>  CLI output with ANSI escapes removed; manual-entry fallback

### 原 L439 · 块注释
关联代码：`export interface LegacySkill {`

>  One skill directory found under a legacy root

### 原 L443 · 块注释
关联代码：`importable: boolean;`

>  True when the directory contains `SKILL.md` and can be imported

### 原 L445 · 块注释
关联代码：`reason?: string | null;`

>  Why the directory cannot be imported, when `importable` is false

### 原 L449 · 块注释
关联代码：`export interface LegacyImportFailure {`

>  One path that could not be imported, with the reason

### 原 L455 · 块注释
关联代码：`export interface LegacyImportResult {`

>  Outcome of one bulk legacy import run

### 原 L461 · 块注释
关联代码：`export interface UpdateCheck {`

>  Result of a `skills check` run

### 原 L468 · 块注释
关联代码：`export interface InstallSkillParams {`

>  Parameters for one `skills add` invocation

### 原 L478 · 块注释
关联代码：`export interface MarketSkill {`

>  A skill from the skills.sh marketplace search API

### 原 L482 · 块注释
关联代码：`description: string;`

>  Human-readable install count (e.g. "1.6M installs")

### 原 L484 · 块注释
关联代码：`source: string;`

>  GitHub owner/repo source (e.g. "vercel-labs/agent-skills")

### 原 L486 · 块注释
关联代码：`installs: number;`

>  Raw install count number

### 原 L490 · 块注释
关联代码：`export interface WorkflowVar {`

>  Key-value pair for workflow variables

### 原 L496 · 块注释
关联代码：`export interface WorkflowInfo {`

>  A discovered workflow definition

### 原 L502 · 行注释
关联代码：`trigger: string;`

> "manual" | "cron: 0 9 * * *"

### 原 L508 · 块注释
关联代码：`export interface WorkflowRunRecord {`

>  A workflow run record from DB

### 原 L514 · 行注释
关联代码：`step_progress?: string | null;`

> JSON string of StepProgress[]

### 原 L516 · 行注释
关联代码：`trigger_type: string;`

> NEW

### 原 L521 · 块注释
关联代码：`export interface StepProgress {`

>  Step execution progress for realtime timeline display

### 原 L530 · 块注释
关联代码：`export interface McpToolInfo {`

>  Per-tool configuration from MCP server

### 原 L535 · 行注释
关联代码：`confirmation: string;`

> "auto_allow" | "confirm_once" | "deny"（历史值，语义同 confirm_once）

### 原 L538 · 块注释
关联代码：`export interface ConnectionStats {`

>  Health and usage stats for an MCP connection

### 原 L547 · 块注释
关联代码：`export type McpConnectionStatus =`

>  Connection status string from backend

### 原 L551 · 块注释
关联代码：`export interface McpLogEntry {`

>  A single stderr log entry from an MCP server

### 原 L558 · 块注释
关联代码：`export interface McpConnectionInfo {`

>  MCP server connection info returned from backend

### 原 L562 · 块注释
关联代码：`status: McpConnectionStatus;`

>  Connection status: "ready" | "starting" | "error" | "stopped" | etc.

### 原 L564 · 块注释
关联代码：`status_detail?: string | null;`

>  Human-readable status detail (e.g. error message)

### 原 L572 · 行注释
关联代码：`export type RuntimeType = 'node' | 'python' | 'docker' | 'uv' | 'go' | 'rust' | 'java' | 'deno';`

> ── Runtime Environment Types ──

### 原 L574 · 块注释
关联代码：`export type RuntimeType = 'node' | 'python' | 'docker' | 'uv' | 'go' | 'rust' | 'java' | 'deno';`

>  Supported runtime types

### 原 L577 · 块注释
关联代码：`export type RuntimeSource = 'system' | 'built_in' | 'none';`

>  Where a runtime is installed

### 原 L580 · 块注释
关联代码：`export interface InstalledVersion {`

>  A single installed version of a runtime

### 原 L588 · 块注释
关联代码：`export interface RuntimeInfo {`

>  Detailed info about a detected/installed runtime

### 原 L593 · 块注释
关联代码：`version: string | null;`

>  Currently active version string

### 原 L595 · 块注释
关联代码：`installed_versions: InstalledVersion[];`

>  All locally installed versions

### 原 L602 · 块注释
关联代码：`export interface InstallProgress {`

>  Progress of a runtime installation

### 原 L610 · 块注释
关联代码：`export interface AvailableVersion {`

>  A version available for download

### 原 L617 · 块注释
关联代码：`export interface RuntimeSuggestion {`

>  Runtime suggestion for a CLI command

### 原 L627 · 块注释
关联代码：`export type VersionLifecycle = 'latest' | 'lts' | 'active' | 'maintenance' | 'eol';`

>  Version lifecycle status

### 原 L630 · 块注释
关联代码：`export interface RuntimeVersion {`

>  A version available for download with lifecycle info

### 原 L642 · 块注释
关联代码：`export interface VersionUpdate {`

>  Upgrade suggestion

### 原 L650 · 块注释
关联代码：`export interface BoundProject {`

>  A project bound to runtime management

### 原 L662 · 块注释
关联代码：`export interface ProjectRuntimeRequirement {`

>  A single runtime requirement for a project

### 原 L670 · 块注释
关联代码：`export interface ProjectScanResult {`

>  Result of scanning a project directory

### 原 L678 · 块注释
关联代码：`export interface SyncResult {`

>  Result of syncing project runtime versions

### 原 L686 · 块注释
关联代码：`export interface SyncAction {`

>  A single sync action

### 原 L695 · 块注释
关联代码：`export interface HealthCheckItem {`

>  Health check result item

### 原 L703 · 块注释
关联代码：`export interface FoundExecutable {`

>  A single executable found on PATH

### 原 L710 · 块注释
关联代码：`export interface PathConflict {`

>  PATH conflict info for a runtime type

### 原 L717 · 块注释
关联代码：`export interface BatchInstallItem {`

>  Batch install request item

### 原 L723 · 块注释
关联代码：`export interface DiskUsageItem {`

>  Disk usage for a runtime

### 原 L732 · 块注释
关联代码：`export interface BatchInstallResult {`

>  Batch install result

### 原 L740 · 行注释
关联代码：`export type MemoryProviderKind = 'file' | 'mcp';`

> ── Memory System Types ──

### 原 L742 · 块注释
关联代码：`export type MemoryProviderKind = 'file' | 'mcp';`

>  记忆 provider 类型

### 原 L745 · 块注释
关联代码：`export type MemoryContentShape = 'text' | 'messages';`

>  MCP 记忆写入内容形态

### 原 L748 · 块注释
关联代码：`export interface McpRecallConfig {`

>  MCP 召回映射配置

### 原 L756 · 块注释
关联代码：`export interface McpRememberConfig {`

>  MCP 写入映射配置

### 原 L764 · 块注释
关联代码：`export interface McpMemoryConfig {`

>  MCP 记忆 provider 配置

### 原 L771 · 块注释
关联代码：`export interface MemoryConfig {`

>  记忆 provider 配置

### 原 L777 · 块注释
关联代码：`export interface MemoryFilesView {`

>  记忆文件视图（全局 + 项目）

### 原 L785 · 行注释
关联代码：`export interface PersonaInfo {`

> ── Persona System Types ──

### 原 L787 · 块注释
关联代码：`export interface PersonaInfo {`

>  A virtual persona with its own identity, memories, and config

### 原 L804 · 块注释
关联代码：`export interface CreatePersonaParams {`

>  Parameters for creating a new persona

### 原 L818 · 块注释
关联代码：`export interface UpdatePersonaParams {`

>  Parameters for updating a persona

### 原 L832 · 行注释
关联代码：`export interface ResolveResult {`

> / Result of persona resolution

### 原 L838 · 块注释
关联代码：`export interface VersionManager {`

>  A version manager tool for a runtime type

### 原 L852 · 行注释
关联代码：`export interface SessionSummary {`

> ── Lifecycle Types ──

### 原 L877 · 行注释
关联代码：`export type SessionMode = 'chat' | 'autonomous';`

> ── Execution Types ──

### 原 L881 · 行注释
关联代码：`export interface ExecutionLogEntry {`

> ── Execution Log Types ──

### 原 L891 · 行注释
关联代码：`export interface AgentSummary {`

> ── Agent 定义（agents.list_agents） ──

### 原 L893 · 块注释
关联代码：`export interface AgentSummary {`

>  单个 agent 定义的展示信息。

### 原 L897 · 块注释
关联代码：`mode: string;`

>  运行模式：primary / subagent / all

### 原 L899 · 块注释
关联代码：`source: string;`

>  定义来源：builtin / global / project

### 原 L901 · 块注释
关联代码：`path?: string;`

>  项目定义的绝对路径；仅 source = project 时有值

### 原 L903 · 块注释
关联代码：`model?: string;`

>  模型覆盖（provider/model）

### 原 L905 · 块注释
关联代码：`skills: string[];`

>  Agent 绑定的已安装技能 id 列表

### 原 L907 · 块注释
关联代码：`mcp_servers: string[];`

>  Agent 绑定的 MCP server 名称列表

### 原 L913 · 块注释
关联代码：`export interface AgentModelSpec {`

>  agent 的模型覆盖配置。

### 原 L920 · 块注释
关联代码：`export interface AgentPermissionRule {`

>  agent 权限规则。

### 原 L927 · 块注释
关联代码：`export interface AgentFields {`

>  agent 定义的结构化字段（表单与源码互转的核心模型）。

### 原 L943 · 块注释
关联代码：`export interface AgentDetail extends AgentFields {`

>  管理抽屉使用的完整 agent 信息。

### 原 L952 · 块注释
关联代码：`export type AgentSaveInput = {`

>  保存 agent 定义的输入。

### 原 L962 · 行注释
关联代码：`export * from './session';`

> ── 领域模块汇总 re-export ──

## `crates/desktop/frontend/src/types/management.ts`

### 原 L1 · 块注释
关联代码：`export type ProjectFileChange = {`

>  项目工作区相对 HEAD 的单个文件改动条目。

### 原 L10 · 块注释
关联代码：`export type ProjectFilePair = {`

>  单个文件改动前后的完整内容对，供 diff 阅读器渲染。

### 原 L21 · 块注释
关联代码：`export type ProjectTreeNode = {`

>  项目文件树节点，path 为相对项目根的路径。

### 原 L30 · 块注释
关联代码：`export type ProjectFileMatch = {`

>  文件搜索命中项。

### 原 L37 · 块注释
关联代码：`export type ProjectFileContent = {`

>  单个文件的读取结果。

## `crates/desktop/frontend/src/types/session.ts`

### 原 L1 · 块注释
关联代码：`export type TurnLogStage =`

>  回合日志阶段。

### 原 L73 · 块注释
关联代码：`export interface SessionLogEvent {`

>  实时推送的 session_log 事件负载（detail 为空）。

### 原 L80 · 块注释
关联代码：`export interface SessionLogDoneEvent {`

>  回合结束时推送的 session_log_done 事件负载。

## `crates/desktop/frontend/tailwind.config.js`

### 原 L1 · 块注释
关联代码：`export default {`

>  @type {import('tailwindcss').Config}
