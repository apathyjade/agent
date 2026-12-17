export interface Session {
  id: string;
  title: string;
  model_id: string;
  /** 会话使用的 provider id；旧会话可能为空串。 */
  provider?: string;
  system_prompt?: string | null;
  persona_id?: string | null;
  title_source?: string;
  archived?: boolean;
  config?: string | null;
  created_at: string;
  updated_at: string;
  mode?: string;
  /** 任务调度模式：auto 由模型选择，todo 强制线性清单，dag 强制任务图。 */
  task_mode?: TaskMode;
  execution_status?: string;
  active_plan_id?: string | null;
  project_id?: string | null;
  /** 父会话 id；子代理会话才有值 */
  parent_session_id?: string | null;
  /** 本会话绑定的 agent 定义 id */
  agent_id?: string | null;
  /** 会话类型：primary / subagent */
  kind?: string;
  /** 子会话当前是否有后台任务在跑（仅 session.list_children 返回） */
  running?: boolean;
  /** 会话分支的基线分支名（旧会话为空） */
  base_branch?: string | null;
  /** 会话分支创建时的基线提交 sha（旧会话为空） */
  base_commit?: string | null;
  /** 会话绑定的工作分支名，如 ai/<session-id>（旧会话为空） */
  branch?: string | null;
  /** 会话 worktree 目录（旧会话为空） */
  worktree_path?: string | null;
}

/** 项目工作区 Git 状态摘要。 */
export interface GitStatusInfo {
  initialized: boolean;
  branch: string | null;
  head: string | null;
  dirty_count: number;
  has_remote: boolean;
  ahead: number;
  behind: number;
}

/** 分支列表项。 */
export interface BranchInfo {
  name: string;
  is_current: boolean;
  is_remote: boolean;
}

/** 一条提交记录。 */
export interface GitCommit {
  hash: string;
  author: string;
  timestamp: string;
  message: string;
}

/** 单个会话 worktree 的 Git 状态。 */
export interface SessionGitStatus {
  branch: string | null;
  base_branch: string | null;
  base_commit: string | null;
  worktree_path: string | null;
  dirty_files: string[];
  unmerged_commits: number;
  archived: boolean;
}

/** 删除会话前的风险预检结果。 */
export interface SessionDeleteRisk {
  dirty_files: string[];
  unmerged_commits: number;
  has_worktree: boolean;
}

/** 归档并合并的结果（与后端 ArchiveOutcome 的 serde tag 一致）。 */
export type ArchiveOutcome =
  | {
      status: 'merged';
      target_branch: string;
      base_commit: string;
      merge_commit: string;
      changed_paths: string[];
    }
  | {
      status: 'fast_forwarded';
      target_branch: string;
      base_commit: string;
      merge_commit: string;
      changed_paths: string[];
    }
  | { status: 'nothing_to_merge'; target_branch: string }
  | { status: 'conflict'; paths: string[]; message: string }
  | { status: 'legacy'; archived: boolean };

/** 任务调度模式；缺失时按 auto 处理。 */
export type TaskMode = 'auto' | 'todo' | 'dag';

/** DAG 节点状态。 */
export type DagNodeStatus = 'pending' | 'running' | 'completed' | 'failed' | 'skipped';

/** DAG 节点（plan_dag 的产物）。 */
export interface DagNode {
  id: string;
  role: string;
  instruction: string;
  needs?: string[];
  status?: DagNodeStatus;
  result?: string;
  error?: string;
  /** 模型打标的意图 id（当前会话领域下已启用的意图）。 */
  intent_id?: string;
}

/** DAG 依赖边：`from` 完成后才执行 `to`。 */
export interface DagEdge {
  from: string;
  to: string;
}

/** 单个清单项（todo_write 的产物）。 */
export interface TodoItem {
  id: string;
  content: string;
  status: 'pending' | 'in_progress' | 'completed';
  /** 模型打标的意图 id（当前会话领域下已启用的意图）。 */
  intent_id?: string;
}

/** 会话当前任务状态；来自 `task_state_updated` 事件或会话恢复。 */
export type TaskState =
  | { kind: 'todo'; todos?: TodoItem[] }
  | { kind: 'dag'; rationale?: string; nodes?: DagNode[]; edges?: DagEdge[] };

const TODO_STATUSES: readonly TodoItem['status'][] = ['pending', 'in_progress', 'completed'];
const DAG_NODE_STATUSES: readonly DagNodeStatus[] = [
  'pending',
  'running',
  'completed',
  'failed',
  'skipped',
];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** 解析持久化任务状态载荷；非法 JSON、旧文本或未知 kind 返回 `null`。 */
export function parseTaskState(payload: string): TaskState | null {
  let raw: unknown;
  try {
    raw = JSON.parse(payload);
  } catch {
    return null;
  }
  if (!isRecord(raw)) return null;

  if (raw.kind === 'todo') {
    const todos = Array.isArray(raw.todos)
      ? raw.todos.flatMap((item): TodoItem[] => {
          if (!isRecord(item)) return [];
          const { id, content, status, intent_id } = item;
          if (
            typeof id !== 'string' ||
            typeof content !== 'string' ||
            typeof status !== 'string' ||
            !TODO_STATUSES.includes(status as TodoItem['status'])
          ) {
            return [];
          }
          const todo: TodoItem = { id, content, status: status as TodoItem['status'] };
          if (typeof intent_id === 'string') todo.intent_id = intent_id;
          return [todo];
        })
      : undefined;
    return todos === undefined ? { kind: 'todo' } : { kind: 'todo', todos };
  }

  if (raw.kind === 'dag') {
    const seenNodeIds = new Set<string>();
    const nodes = Array.isArray(raw.nodes)
      ? raw.nodes.flatMap((item): DagNode[] => {
          if (!isRecord(item)) return [];
          const { id, role, instruction, needs, status, result, error, intent_id } = item;
          if (
            typeof id !== 'string' ||
            typeof role !== 'string' ||
            typeof instruction !== 'string'
          ) {
            return [];
          }
          if (seenNodeIds.has(id)) return [];
          seenNodeIds.add(id);
          const node: DagNode = { id, role, instruction };
          if (Array.isArray(needs)) {
            node.needs = needs.filter((need): need is string => typeof need === 'string');
          }
          if (
            typeof status === 'string' &&
            DAG_NODE_STATUSES.includes(status as DagNodeStatus)
          ) {
            node.status = status as DagNodeStatus;
          }
          if (typeof result === 'string') node.result = result;
          if (typeof error === 'string') node.error = error;
          if (typeof intent_id === 'string') node.intent_id = intent_id;
          return [node];
        })
      : undefined;
    const edges = Array.isArray(raw.edges)
      ? raw.edges.flatMap((item): DagEdge[] => {
          if (!isRecord(item)) return [];
          const { from, to } = item;
          return typeof from === 'string' && typeof to === 'string' ? [{ from, to }] : [];
        })
      : undefined;
    return {
      kind: 'dag',
      ...(typeof raw.rationale === 'string' ? { rationale: raw.rationale } : {}),
      ...(nodes === undefined ? {} : { nodes }),
      ...(edges === undefined ? {} : { edges }),
    };
  }

  return null;
}

/** 持久化的任务状态记录；`payload` 是 `TaskState` 的 JSON 字符串。 */
export interface SessionTaskRecord {
  session_id: string;
  mode: string;
  payload: string;
  updated_at: string;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  created_at: string;
  updated_at: string;
}

export interface Message {
  id: string;
  session_id: string;
  role: 'user' | 'assistant' | 'system' | 'tool';
  content: string;
  tool_calls?: string | null;
  tool_call_id?: string | null;
  tool_name?: string | null;
  tokens?: number | null;
  created_at: string;
}

export interface ModelInfo {
  id: string;
  name: string;
  context_window?: number;
}

export interface ModelConfig {
  id: string;
  name: string;
  display_name: string;
  provider: string;
  api_key: string;
  base_url?: string | null;
  is_default: boolean;
  enabled: boolean;
  context_window?: number | null;
  max_tokens?: number | null;
}

export interface ProviderStatus {
  id: string;
  name: string;
  /** 协议（ClientKind 序列化名）。 */
  client: string;
  /** 已配置的 header key 列表；header 值不回传。 */
  header_keys: string[];
  /** 是否为用户自定义 provider（非内置预设）。 */
  is_custom: boolean;
  configured: boolean;
  enabled?: boolean;
  base_url?: string;
  enabled_models: string[];
  available_models: ModelInfo[];
  requires_api_key: boolean;
}

/** 手填/编辑模型条目。 */
export interface ProviderModelInput {
  id: string;
  name?: string;
  context_window?: number;
}

export interface ProviderSetupParams {
  provider: string;
  apiKey: string;
  baseUrl?: string;
  /** 已废弃：模型由 `/models` 派生，保留字段仅兼容旧调用。 */
  enabledModels?: string[];
  name?: string;
  client?: string;
  /** 省略表示保持原值；{} 表示清空。 */
  headers?: Record<string, string>;
  models?: ProviderModelInput[];
}

export interface ToolInfo {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
  enabled: boolean;
  read_only: boolean;
  destructive: boolean;
  open_world: boolean;
  source: string;
  /** 工具分类：file / exec / net / time / mcp / other */
  category: string;
  /** 是否为默认启用状态 */
  default_enabled: boolean;
}

/** 一次工具审批请求。 */
export interface ToolApprovalRequest {
  id: string;
  tool_name: string;
  arguments: unknown;
  reason: string;
  /** 发起请求的会话；与当前会话不同说明来自子代理。 */
  session_id?: string;
}

export interface StreamChunk {
  content: string;
  done: boolean;
  /** 分片所属会话；缺省视为当前会话，异会话分片应被忽略。 */
  session_id?: string;
  tool_calls?: Array<{
    id: string;
    name: string;
    status: string;
    result?: string;
    arguments?: unknown;
  }>;
  phase?: string | null;
}

export interface SystemPrompt {
  id: string;
  name: string;
  content: string;
  is_default: boolean;
  created_at: string;
}

/** Where a skill is installed */
export type SkillScope = 'global' | 'project';

/** Result of probing the local `skills` CLI environment */
export interface CliStatus {
  available: boolean;
  cli_version?: string | null;
  node_version?: string | null;
  command?: string | null;
  error?: string | null;
}

/** A skill installed through the `skills` CLI, metadata merged from `SKILL.md` */
export interface InstalledSkill {
  name: string;
  description: string;
  version?: string | null;
  author?: string | null;
  tags?: string[] | null;
  path?: string | null;
  scope: string;
  agents: string[];
  source?: string | null;
  source_url?: string | null;
  source_type?: string | null;
  status: string;
  has_skill_md: boolean;
}

/** An agent the `skills` CLI can install into */
export interface AgentOption {
  /** Value accepted by the CLI's `--agent` flag */
  id: string;
  /** Human-readable name shown in the UI */
  name: string;
  /** Project-scoped install path, relative to the workspace root */
  project_path: string;
  /** User-scoped install path, relative to the home directory */
  global_path?: string | null;
}

/** One skill offered by a repository source */
export interface RepoSkill {
  name: string;
  description?: string | null;
}

/** Result of previewing a repository source before installing */
export interface RepoSkillPreview {
  skills: RepoSkill[];
  /** CLI output with ANSI escapes removed; manual-entry fallback */
  raw: string;
}

/** One skill directory found under a legacy root */
export interface LegacySkill {
  name: string;
  path: string;
  /** True when the directory contains `SKILL.md` and can be imported */
  importable: boolean;
  /** Why the directory cannot be imported, when `importable` is false */
  reason?: string | null;
}

/** One path that could not be imported, with the reason */
export interface LegacyImportFailure {
  path: string;
  error: string;
}

/** Outcome of one bulk legacy import run */
export interface LegacyImportResult {
  imported: string[];
  failed: LegacyImportFailure[];
}

/** Result of a `skills check` run */
export interface UpdateCheck {
  has_updates: boolean;
  has_failures: boolean;
  output: string;
}

/** Parameters for one `skills add` invocation */
export interface InstallSkillParams {
  source: string;
  skills: string[];
  agents: string[];
  scope: SkillScope;
  projectPath?: string | null;
  copy: boolean;
}

/** A skill from the skills.sh marketplace search API */
export interface MarketSkill {
  id: string;
  name: string;
  /** Human-readable install count (e.g. "1.6M installs") */
  description: string;
  /** GitHub owner/repo source (e.g. "vercel-labs/agent-skills") */
  source: string;
  /** Raw install count number */
  installs: number;
}

/** Key-value pair for workflow variables */
export interface WorkflowVar {
  key: string;
  value: string;
}

/** A discovered workflow definition */
export interface WorkflowInfo {
  name: string;
  description: string;
  step_count: number;
  file_path: string;
  trigger: string; // "manual" | "cron: 0 9 * * *"
  next_run_at?: string | null;
  last_run_status?: string | null;
  last_run_at?: string | null;
}

/** A workflow run record from DB */
export interface WorkflowRunRecord {
  id: string;
  workflow_name: string;
  status: string;
  step_results?: string | null;
  step_progress?: string | null; // JSON string of StepProgress[]
  error?: string | null;
  trigger_type: string; // NEW
  started_at: string;
  finished_at?: string | null;
}

/** Step execution progress for realtime timeline display */
export interface StepProgress {
  step_id: string;
  status: string;
  duration_ms?: number | null;
  error?: string | null;
  result_summary?: string | null;
}

/** Per-tool configuration from MCP server */
export interface McpToolInfo {
  name: string;
  description: string;
  enabled: boolean;
  confirmation: string; // "auto_allow" | "confirm_once" | "deny"（历史值，语义同 confirm_once）
}

/** Health and usage stats for an MCP connection */
export interface ConnectionStats {
  uptime_seconds: number;
  total_calls: number;
  error_count: number;
  avg_latency_ms: number;
  last_error?: string | null;
}

/** Connection status string from backend */
export type McpConnectionStatus =
  'disabled' | 'waiting' | 'starting' | 'ready' | 'degraded' | 'stopping' | 'stopped' | 'error';

/** A single stderr log entry from an MCP server */
export interface McpLogEntry {
  timestamp: string;
  level: string;
  message: string;
}

/** MCP server connection info returned from backend */
export interface McpConnectionInfo {
  id: string;
  name: string;
  /** Connection status: "ready" | "starting" | "error" | "stopped" | etc. */
  status: McpConnectionStatus;
  /** Human-readable status detail (e.g. error message) */
  status_detail?: string | null;
  tool_count: number;
  tools: McpToolInfo[];
  stats: ConnectionStats;
  error?: string | null;
}

// ── Runtime Environment Types ──

/** Supported runtime types */
export type RuntimeType = 'node' | 'python' | 'docker' | 'uv' | 'go' | 'rust' | 'java' | 'deno';

/** Where a runtime is installed */
export type RuntimeSource = 'system' | 'built_in' | 'none';

/** A single installed version of a runtime */
export interface InstalledVersion {
  version: string;
  path: string;
  installed_at: string;
  is_active: boolean;
}

/** Detailed info about a detected/installed runtime */
export interface RuntimeInfo {
  runtime_type: RuntimeType;
  display_name: string;
  source: RuntimeSource;
  /** Currently active version string */
  version: string | null;
  /** All locally installed versions */
  installed_versions: InstalledVersion[];
  executable_path: string | null;
  error: string | null;
  available: boolean;
}

/** Progress of a runtime installation */
export interface InstallProgress {
  runtime_type: RuntimeType;
  stage: string;
  progress: number;
  message: string;
}

/** A version available for download */
export interface AvailableVersion {
  version: string;
  display_name: string;
  url: string;
}

/** Runtime suggestion for a CLI command */
export interface RuntimeSuggestion {
  runtime_type: RuntimeType | null;
  available: boolean;
  version: string | null;
  source: RuntimeSource | null;
  display_name: string | null;
  error?: string | null;
}

/** Version lifecycle status */
export type VersionLifecycle = 'latest' | 'lts' | 'active' | 'maintenance' | 'eol';

/** A version available for download with lifecycle info */
export interface RuntimeVersion {
  runtime_type: RuntimeType;
  version: string;
  display_name: string;
  url: string;
  lts: string | null;
  is_stable: boolean;
  release_date: string | null;
  file_size: number | null;
}

/** Upgrade suggestion */
export interface VersionUpdate {
  runtime_type: RuntimeType;
  current_version: string;
  latest_version: string;
  reason: string;
}

/** A project bound to runtime management */
export interface BoundProject {
  id: string;
  path: string;
  name: string;
  auto_sync: boolean;
  last_scan: string | null;
  requirements: ProjectRuntimeRequirement[];
  created_at: string;
  updated_at: string;
}

/** A single runtime requirement for a project */
export interface ProjectRuntimeRequirement {
  runtime_type: RuntimeType;
  version_spec: string;
  source_file: string;
  resolved_version: string | null;
}

/** Result of scanning a project directory */
export interface ProjectScanResult {
  project_path: string;
  project_name: string;
  requirements: ProjectRuntimeRequirement[];
  errors: string[];
}

/** Result of syncing project runtime versions */
export interface SyncResult {
  project_id: string;
  actions: SyncAction[];
  success: boolean;
  error: string | null;
}

/** A single sync action */
export interface SyncAction {
  runtime_type: RuntimeType;
  action: string;
  from_version: string | null;
  to_version: string;
  success: boolean;
}

/** Health check result item */
export interface HealthCheckItem {
  runtime_type: RuntimeType;
  status: 'healthy' | 'warning' | 'error';
  message: string;
  detail: string | null;
}

/** A single executable found on PATH */
export interface FoundExecutable {
  path: string;
  version: string | null;
  is_active: boolean;
}

/** PATH conflict info for a runtime type */
export interface PathConflict {
  runtime_type: RuntimeType;
  executables: FoundExecutable[];
  conflict: boolean;
}

/** Batch install request item */
export interface BatchInstallItem {
  runtime_type: string;
  version: string | null;
}

/** Disk usage for a runtime */
export interface DiskUsageItem {
  runtime_type: RuntimeType;
  display_name: string;
  size_bytes: number;
  installed_count: number;
  active_version: string | null;
}

/** Batch install result */
export interface BatchInstallResult {
  runtime_type: string;
  version: string;
  success: boolean;
  error: string | null;
}

// ── Memory System Types ──

/** A memory entry remembered by the agent */
export interface MemoryInfo {
  id: string;
  content: string;
  memory_type: 'fact' | 'preference' | 'project_context' | 'user_info' | 'conversation_summary';
  scope: string;
  source: string;
  relevance: number;
  tags: string[] | null;
  created_at: string;
  updated_at: string;
  last_accessed_at: string;
  access_count: number;
}

/** Parameters for creating a new memory */
export interface CreateMemoryParams {
  content: string;
  memory_type?: string;
  scope?: string;
  source?: string;
  relevance?: number;
  tags?: string[] | null;
}

/** Parameters for updating a memory */
export interface UpdateMemoryParams {
  content?: string;
  memory_type?: string;
  scope?: string;
  relevance?: number;
  tags?: string[] | null;
}

// ── Persona System Types ──

/** A virtual persona with its own identity, memories, and config */
export interface PersonaInfo {
  id: string;
  name: string;
  title: string;
  emoji: string;
  description: string;
  system_prompt: string;
  temperature: number;
  response_style: string;
  model_provider: string;
  model_name: string;
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

/** Parameters for creating a new persona */
export interface CreatePersonaParams {
  name: string;
  title?: string;
  emoji?: string;
  description?: string;
  system_prompt: string;
  temperature?: number;
  response_style?: string;
  model_provider?: string;
  model_name?: string;
  is_default?: boolean;
}

/** Parameters for updating a persona */
export interface UpdatePersonaParams {
  name?: string;
  title?: string;
  emoji?: string;
  description?: string;
  system_prompt?: string;
  temperature?: number;
  response_style?: string;
  model_provider?: string;
  model_name?: string;
  is_default?: boolean;
}

/// Result of persona resolution
export interface ResolveResult {
  persona: PersonaInfo;
  mode: 'manual' | 'auto' | 'default';
}

/** A version manager tool for a runtime type */
export interface VersionManager {
  id: string;
  display_name: string;
  runtime_type: RuntimeType;
  installed: boolean;
  install_path?: string | null;
  version?: string | null;
  can_install: boolean;
  install_guide?: string | null;
  recommended: boolean;
  install_url?: string | null;
}

// ── Lifecycle Types ──

export interface SessionSummary {
  id: string;
  session_id: string;
  message_start_id: string;
  message_end_id: string;
  summary: string;
  key_points: string[] | null;
  original_token_count: number;
  summary_token_count: number;
  model_used: string | null;
  created_at: string;
}

export interface LifecycleConfig {
  auto_title_enabled: boolean;
  title_model: string | null;
  auto_summarize_enabled: boolean;
  summarize_chunk_size: number;
  summarize_model: string | null;
  auto_archive_enabled: boolean;
  archive_after_days: number;
}

// ── Execution Types ──

export type SessionMode = 'chat' | 'autonomous';

export type ExecStatus =
  | { type: 'idle' }
  | { type: 'running'; step_index: number; started_at: string }
  | { type: 'paused'; step_index: number; reason: string }
  | { type: 'completed'; finished_at: string }
  | { type: 'failed'; step_index: number; error: string }
  | { type: 'cancelled' };

export type ExecStep =
  | {
      type: 'agent_task';
      instruction: string;
      model_id?: string;
      max_iterations?: number;
      allowed_tools?: string[];
      temperature?: number;
      system_prompt_appendix?: string;
    }
  | {
      type: 'llm_call';
      prompt: string;
      system_prompt?: string;
      model_id?: string;
      temperature?: number;
      max_tokens?: number;
    }
  | {
      type: 'tool_call';
      tool: string;
      params: Record<string, unknown>;
      retry?: { max: number; delay_seconds: number };
      timeout_seconds?: number;
    }
  | { type: 'condition'; expression: string; on_true?: string; on_false?: string }
  | { type: 'pipeline'; name: string; params?: Record<string, string> };

export interface PlanStep {
  id: string;
  label: string;
  execution: ExecStep;
  status: 'pending' | 'running' | 'completed' | 'failed' | 'skipped';
  result?: unknown;
  error?: string | null;
  started_at?: string | null;
  duration_ms?: number | null;
  /** Intent that produced this step; absent for planner-generated plans. */
  intent_id?: string | null;
  confidence?: number | null;
  uncertain?: boolean;
}

export interface ExecutionPlan {
  id: string;
  session_id: string;
  source:
    | { type: 'dynamic'; goal: string; generated_by: string }
    | { type: 'static'; workflow_name: string };
  steps: PlanStep[];
  status: 'pending' | 'running' | 'completed' | 'failed' | 'cancelled';
  created_at: string;
  finished_at?: string | null;
  /** 计划拆解的取舍理由；旧计划没有该字段。 */
  rationale?: string | null;
}

export interface PlanProgressEvent {
  plan_id: string;
  session_id: string;
  event_type:
    | 'step_started'
    | 'step_completed'
    | 'step_failed'
    | 'plan_completed'
    | 'plan_failed'
    | 'paused'
    | 'cancelled';
  step_index?: number | null;
  step_label?: string | null;
  result_summary?: string | null;
  error?: string | null;
  total_steps: number;
  completed_steps: number;
}

export interface PlanStepRecord {
  id: string;
  plan_id: string;
  step_index: number;
  label: string;
  step_type: string;
  status: string;
  result_json?: string | null;
  error?: string | null;
  started_at?: string | null;
  duration_ms?: number | null;
}

export interface PlanDetail {
  plan: ExecutionPlan;
  step_records: PlanStepRecord[];
}

// ── Execution Log Types ──

export interface ExecutionLogEntry {
  timestamp: string;
  level: string;
  step: string;
  message: string;
  detail?: string | null;
}

// ── Agent 定义（agents.list_agents） ──

/** 单个 agent 定义的展示信息。 */
export interface AgentSummary {
  id: string;
  description: string;
  /** 运行模式：primary / subagent / all */
  mode: string;
  /** 定义来源：builtin / global / project */
  source: string;
  /** 项目定义的绝对路径；仅 source = project 时有值 */
  path?: string;
  /** 模型覆盖（provider/model） */
  model?: string;
  hidden: boolean;
  disabled: boolean;
}
