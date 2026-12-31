export interface SessionConfig {
  enabled_tools?: string[] | null;
}

export interface SessionSummary {
  id: string;
  title: string;
  model_id: string;
  provider?: string;
  project_id?: string | null;
  kind?: string;
  archived?: boolean;
  task_mode?: TaskMode;
  parent_session_id?: string | null;
  created_at: string;
  updated_at: string;
}

export interface Session extends SessionSummary {
  system_prompt?: string | null;
  persona_id?: string | null;
  title_source?: string;
  config?: SessionConfig;
  agent_id?: string | null;
  subagent_brief?: string | null;
  base_branch?: string | null;
  base_commit?: string | null;
  branch?: string | null;
  worktree_path?: string | null;
  linked_mcp_servers?: string[];
}

export interface ChildSessionInfo extends SessionSummary {
  running: boolean;
}

export interface GitStatusInfo {
  initialized: boolean;
  branch: string | null;
  head: string | null;
  dirty_count: number;
  has_remote: boolean;
  ahead: number;
  behind: number;
}

export interface BranchInfo {
  name: string;
  is_current: boolean;
  is_remote: boolean;
}

export interface AnchorLocalBranch {
  name: string;
  is_current: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
  can_fast_forward: boolean;
}

export interface AnchorRemoteBranch {
  remote: string;
  name: string;
  local_exists: boolean;
}

export interface AnchorBranchList {
  local: AnchorLocalBranch[];
  remote: AnchorRemoteBranch[];
}

export interface GitCommit {
  hash: string;
  author: string;
  timestamp: string;
  message: string;
}

export interface SessionGitStatus {
  branch: string | null;
  base_branch: string | null;
  base_commit: string | null;
  worktree_path: string | null;
  dirty_files: string[];
  unmerged_commits: number;
  archived: boolean;
}

export interface SessionDeleteRisk {
  dirty_files: string[];
  unmerged_commits: number;
  has_worktree: boolean;
}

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

export type TaskMode = 'auto' | 'todo' | 'dag';

export type DagNodeStatus = 'pending' | 'running' | 'completed' | 'failed' | 'skipped';

export interface DagNode {
  id: string;
  role: string;
  instruction: string;
  needs?: string[];
  status?: DagNodeStatus;
  result?: string;
  error?: string;
}

export interface DagEdge {
  from: string;
  to: string;
}

export interface TodoItem {
  id: string;
  content: string;
  status: 'pending' | 'in_progress' | 'completed';
}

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
          const { id, content, status } = item;
          if (
            typeof id !== 'string' ||
            typeof content !== 'string' ||
            typeof status !== 'string' ||
            !TODO_STATUSES.includes(status as TodoItem['status'])
          ) {
            return [];
          }
          return [{ id, content, status: status as TodoItem['status'] }];
        })
      : undefined;
    return todos === undefined ? { kind: 'todo' } : { kind: 'todo', todos };
  }

  if (raw.kind === 'dag') {
    const seenNodeIds = new Set<string>();
    const nodes = Array.isArray(raw.nodes)
      ? raw.nodes.flatMap((item): DagNode[] => {
          if (!isRecord(item)) return [];
          const { id, role, instruction, needs, status, result, error } = item;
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
          if (typeof status === 'string' && DAG_NODE_STATUSES.includes(status as DagNodeStatus)) {
            node.status = status as DagNodeStatus;
          }
          if (typeof result === 'string') node.result = result;
          if (typeof error === 'string') node.error = error;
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
  client: string;
  header_keys: string[];
  is_custom: boolean;
  configured: boolean;
  enabled?: boolean;
  base_url?: string;
  enabled_models: string[];
  available_models: ModelInfo[];
  requires_api_key: boolean;
}

export interface ProviderModelInput {
  id: string;
  name?: string;
  context_window?: number;
}

export interface ProviderSetupParams {
  provider: string;
  apiKey: string;
  baseUrl?: string;
  enabledModels?: string[];
  name?: string;
  client?: string;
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
  category: string;
  default_enabled: boolean;
}

export interface ToolApprovalRequest {
  id: string;
  tool_name: string;
  arguments: unknown;
  reason: string;
  session_id?: string;
}

export interface ClarificationOption {
  label: string;
  description?: string;
}

export interface ClarificationQuestion {
  id: string;
  header?: string;
  prompt: string;
  options: ClarificationOption[];
  multi: boolean;
  allow_freeform: boolean;
}

export interface ClarificationRequest {
  id: string;
  session_id?: string;
  title?: string;
  questions: ClarificationQuestion[];
}

export type ClarificationOutcome =
  | {
      kind: 'answered';
      answers: { question_id: string; selected: string[]; freeform?: string }[];
    }
  | { kind: 'skipped' };

export interface StreamChunk {
  content: string;
  done: boolean;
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

export type SkillScope = 'global' | 'project';

export interface CliStatus {
  available: boolean;
  cli_version?: string | null;
  node_version?: string | null;
  command?: string | null;
  error?: string | null;
}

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

export interface AgentOption {
  id: string;
  name: string;
  project_path: string;
  global_path?: string | null;
}

export interface RepoSkill {
  name: string;
  description?: string | null;
}

export interface RepoSkillPreview {
  skills: RepoSkill[];
  raw: string;
}

export interface LegacySkill {
  name: string;
  path: string;
  importable: boolean;
  reason?: string | null;
}

export interface LegacyImportFailure {
  path: string;
  error: string;
}

export interface LegacyImportResult {
  imported: string[];
  failed: LegacyImportFailure[];
}

export interface UpdateCheck {
  has_updates: boolean;
  has_failures: boolean;
  output: string;
}

export interface InstallSkillParams {
  source: string;
  skills: string[];
  agents: string[];
  scope: SkillScope;
  projectPath?: string | null;
  copy: boolean;
}

export interface MarketSkill {
  id: string;
  name: string;
  description: string;
  source: string;
  installs: number;
}

export interface WorkflowVar {
  key: string;
  value: string;
}

export interface WorkflowInfo {
  name: string;
  description: string;
  step_count: number;
  file_path: string;
  trigger: string;
  next_run_at?: string | null;
  last_run_status?: string | null;
  last_run_at?: string | null;
  paused?: boolean;
}

export interface WorkflowRunRecord {
  id: string;
  workflow_name: string;
  status: string;
  step_results?: string | null;
  step_progress?: string | null;
  error?: string | null;
  trigger_type: string;
  started_at: string;
  finished_at?: string | null;
}

export interface StepProgress {
  step_id: string;
  status: string;
  duration_ms?: number | null;
  error?: string | null;
  result_summary?: string | null;
}

export interface McpToolInfo {
  name: string;
  description: string;
  enabled: boolean;
  confirmation: string;
}

export interface ConnectionStats {
  uptime_seconds: number;
  total_calls: number;
  error_count: number;
  avg_latency_ms: number;
  last_error?: string | null;
}

export type McpConnectionStatus =
  | 'disabled'
  | 'waiting'
  | 'starting'
  | 'ready'
  | 'degraded'
  | 'stopping'
  | 'stopped'
  | 'error'
  | 'untrusted';

export interface McpLogEntry {
  timestamp: string;
  level: string;
  message: string;
}

export interface McpEnvValue {
  key: string;
  value?: string | null;
  sensitive: boolean;
}

export interface McpConnectionInfo {
  id: string;
  name: string;
  status: McpConnectionStatus;
  status_detail?: string | null;
  tool_count: number;
  tools: McpToolInfo[];
  stats: ConnectionStats;
  error?: string | null;
  server_hash?: string;
  trusted?: boolean;
  transport?: string;
  command?: string;
  args?: string[];
  url?: string | null;
  env?: McpEnvValue[];
  headers?: McpEnvValue[];
  description?: string | null;
  tags?: string[];
  source?: string | null;
}

export interface McpAuditLogRecord {
  id: string;
  server_id: string;
  server_name: string;
  tool_name: string;
  arguments_snapshot?: string | null;
  result_summary?: string | null;
  duration_ms: number;
  success: boolean;
  error_message?: string | null;
  confirmation_mode?: string | null;
  user_confirmed: boolean;
  conversation_id?: string | null;
  agent_iteration?: number | null;
  created_at: string;
}

export interface McpAuditLogFilter {
  server_id?: string;
  tool_name?: string;
  conversation_id?: string;
  since?: string;
  until?: string;
  limit?: number;
  offset?: number;
}

export interface McpTrustInfo {
  server_hash: string;
  server_name: string;
  command: string;
  args: string[];
  env: McpEnvValue[];
  tools: McpToolInfo[];
  trusted: boolean;
  trust_level?: number | null;
  first_trusted_at?: string | null;
  last_connected_at?: string | null;
}

export interface McpTrustedServer {
  server_hash: string;
  first_trusted_at: string;
  last_connected_at: string;
  trust_level: number;
}

export interface McpTemplateEnv {
  key: string;
  required: boolean;
  sensitive: boolean;
  description: string;
}

export interface McpTemplateTool {
  name: string;
  description: string;
  risk: string;
}

export interface McpTemplate {
  id: string;
  name: string;
  description: string;
  package: string;
  command: string;
  args: string[];
  tools: McpTemplateTool[];
  required_env: McpTemplateEnv[];
  source: string;
  tags: string[];
}

export interface ParsedMcpCommand {
  command: string;
  args: string[];
  suggested_name: string;
  template_id?: string | null;
  required_env: McpTemplateEnv[];
  raw_input: string;
}

export type McpTransportType = 'stdio' | 'streamable_http';

export type McpMarketSource = 'builtin' | 'smithery' | 'npm' | 'community';

export interface McpMarketItem {
  id: string;
  name: string;
  description: string;
  source: string;
  transport: McpTransportType;
  command: string;
  args: string[];
  package: string;
  url?: string | null;
  required_env: McpTemplateEnv[];
  tools: McpTemplateTool[];
  tags: string[];
  stars?: number | null;
  downloads?: number | null;
}

export interface McpMarketSearchResult {
  items: McpMarketItem[];
  total: number;
  page: number;
  page_size: number;
  source: string;
  degraded: boolean;
}

export interface UpdateMcpServerRequest {
  name?: string;
  description?: string;
  tags?: string[];
  transport?: McpTransportType;
  url?: string;
  headers?: McpEnvValue[];
  command?: string;
  args?: string[];
  env?: McpEnvValue[];
}

export interface McpTestResult {
  ok: boolean;
  transport: string;
  message?: string | null;
}

export type RuntimeType =
  | 'node'
  | 'python'
  | 'docker'
  | 'uv'
  | 'go'
  | 'rust'
  | 'java'
  | 'deno'
  | 'bun'
  | 'ruby';

export type RuntimeSource = 'system' | 'built_in' | 'none';

export interface InstalledVersion {
  version: string;
  path: string;
  installed_at: string;
  is_active: boolean;
}

export interface RuntimeInfo {
  runtime_type: RuntimeType;
  display_name: string;
  source: RuntimeSource;
  version: string | null;
  installed_versions: InstalledVersion[];
  executable_path: string | null;
  error: string | null;
  available: boolean;
}

export interface InstallProgress {
  runtime_type: RuntimeType;
  stage: string;
  progress: number;
  message: string;
}

export interface AvailableVersion {
  version: string;
  display_name: string;
  url: string;
}

export interface RuntimeSuggestion {
  runtime_type: RuntimeType | null;
  available: boolean;
  version: string | null;
  source: RuntimeSource | null;
  display_name: string | null;
  error?: string | null;
}

export type VersionLifecycle = 'latest' | 'lts' | 'active' | 'maintenance' | 'eol';

export interface RuntimeVersion {
  runtime_type: RuntimeType;
  version: string;
  display_name: string;
  url: string;
  lts: string | null;
  is_stable: boolean;
  release_date: string | null;
  file_size: number | null;
  lifecycle?: VersionLifecycle;
  lifecycle_codename?: string | null;
  lifecycle_eol_date?: string | null;
}

export interface VersionUpdate {
  runtime_type: RuntimeType;
  current_version: string;
  latest_version: string;
  reason: string;
}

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

export interface ProjectRuntimeRequirement {
  runtime_type: RuntimeType;
  version_spec: string;
  source_file: string;
  resolved_version: string | null;
}

export interface ProjectScanResult {
  project_path: string;
  project_name: string;
  requirements: ProjectRuntimeRequirement[];
  errors: string[];
}

export interface SyncResult {
  project_id: string;
  actions: SyncAction[];
  success: boolean;
  error: string | null;
}

export interface SyncAction {
  runtime_type: RuntimeType;
  action: string;
  from_version: string | null;
  to_version: string;
  success: boolean;
}

export interface HealthCheckItem {
  runtime_type: RuntimeType;
  status: 'healthy' | 'warning' | 'error';
  message: string;
  detail: string | null;
}

export interface FoundExecutable {
  path: string;
  version: string | null;
  is_active: boolean;
}

export interface PathConflict {
  runtime_type: RuntimeType;
  executables: FoundExecutable[];
  conflict: boolean;
  fix_steps: string[];
  fix_command: string | null;
}

export interface WriteVersionFileResult {
  path: string;
  created: boolean;
  runtimes: Record<string, string>;
  content: string;
}

export interface BatchInstallItem {
  runtime_type: string;
  version: string | null;
}

export interface DiskUsageItem {
  runtime_type: RuntimeType;
  display_name: string;
  size_bytes: number;
  installed_count: number;
  active_version: string | null;
}

export interface BatchInstallResult {
  runtime_type: string;
  version: string;
  success: boolean;
  error: string | null;
}

export type MemoryProviderKind = 'file' | 'mcp';

export type MemoryContentShape = 'text' | 'messages';

export interface McpRecallConfig {
  tool: string;
  query_arg: string;
  limit_arg: string | null;
  extra_args: Record<string, unknown>;
}

export interface McpRememberConfig {
  tool: string;
  content_arg: string;
  content_shape: MemoryContentShape;
  extra_args: Record<string, unknown>;
}

export interface McpMemoryConfig {
  server: string;
  recall: McpRecallConfig;
  remember: McpRememberConfig;
}

export interface MemoryConfig {
  provider: MemoryProviderKind;
  mcp: McpMemoryConfig | null;
}

export interface MemoryFilesView {
  global_path: string;
  global_content: string;
  project_path: string | null;
  project_content: string | null;
}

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

export interface PersonaProjectBinding {
  project_path: string;
  auto_select: boolean;
}

export interface ResolveResult {
  persona: PersonaInfo;
  mode: 'manual' | 'auto' | 'default';
}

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

export interface ConversationSummary {
  id: string;
  session_id: string;
  message_start_id: string;
  message_end_id: string;
  summary: string;
  key_points: string | null;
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

export interface ExecutionLogEntry {
  timestamp: string;
  level: string;
  step: string;
  message: string;
  detail?: string | null;
}

export interface AgentSummary {
  id: string;
  description: string;
  mode: string;
  source: string;
  path?: string;
  model?: string;
  skills: string[];
  mcp_servers: string[];
  hidden: boolean;
  disabled: boolean;
}

export interface AgentModelSpec {
  provider: string;
  model: string;
  variant?: string | null;
}

export interface AgentPermissionRule {
  action: string;
  resource: string;
  effect: 'allow' | 'ask' | 'deny';
}

export interface AgentFields {
  description: string;
  mode: string;
  model: AgentModelSpec | null;
  tools: string[];
  skills: string[];
  mcp_servers: string[];
  permissions: AgentPermissionRule[];
  steps: number | null;
  hidden: boolean;
  color: string | null;
  disabled: boolean;
  system: string;
}

export interface AgentDetail extends AgentFields {
  id: string;
  source: string;
  path?: string | null;
  editable: boolean;
  raw: string;
}

export type AgentSaveInput = {
  source: 'global' | 'project';
  id: string;
  original_id?: string;
  mode: 'fields' | 'raw';
  fields?: AgentFields;
  raw?: string;
};

export * from './session';
export * from './management';
