import { rpc } from './rpc';
import type {
  SkillScope,
  CliStatus,
  InstalledSkill,
  AgentOption,
  RepoSkillPreview,
  LegacySkill,
  LegacyImportResult,
  UpdateCheck,
  InstallSkillParams,
  MarketSkill,
  McpConnectionInfo,
  McpEnvValue,
  McpAuditLogRecord,
  McpAuditLogFilter,
  McpTrustInfo,
  McpTrustedServer,
  McpTemplate,
  ParsedMcpCommand,
  McpMarketItem,
  McpMarketSearchResult,
  McpMarketSource,
  McpTestResult,
  UpdateMcpServerRequest,
  ConnectionStats,
  WorkflowInfo,
  WorkflowRunRecord,
  RuntimeInfo,
  RuntimeSuggestion,
  RuntimeVersion,
  InstalledVersion,
  BoundProject,
  ProjectScanResult,
  SyncResult,
  VersionUpdate,
  PathConflict,
  HealthCheckItem,
  WriteVersionFileResult,
  BatchInstallItem,
  BatchInstallResult,
  DiskUsageItem,
  VersionManager,
  MemoryConfig,
  MemoryFilesView,
  GitStatusInfo,
  BranchInfo,
  AnchorBranchList,
  GitCommit,
  PersonaInfo,
  PersonaProjectBinding,
  CreatePersonaParams,
  UpdatePersonaParams,
  ResolveResult,
  Project,
  SessionSummary,
  ProjectFileChange,
  ProjectFilePair,
  ProjectTreeNode,
  ProjectFileMatch,
  ProjectFileContent,
} from '../types';

export async function getSkillsEnv(): Promise<CliStatus> {
  return rpc('skills.get_skills_env');
}

export async function listSkillAgents(): Promise<AgentOption[]> {
  return rpc('skills.list_skill_agents');
}

export async function listInstalledSkills(
  scope: SkillScope,
  projectPath?: string | null,
): Promise<InstalledSkill[]> {
  return rpc('skills.list_installed_skills', { scope, project_path: projectPath ?? null });
}

export async function getSkillContent(
  name: string,
  scope: SkillScope,
  projectPath?: string | null,
): Promise<string> {
  return rpc('skills.get_skill_content', { name, scope, project_path: projectPath ?? null });
}

export async function previewSkillSource(source: string): Promise<RepoSkillPreview> {
  return rpc('skills.preview_skill_source', { source });
}

export async function detectLegacySkills(): Promise<LegacySkill[]> {
  return rpc('skills.detect_legacy_skills');
}

export async function importLegacySkills(
  paths: string[],
  agents: string[],
  copy: boolean,
): Promise<LegacyImportResult> {
  return rpc('skills.import_legacy_skills', { paths, agents, copy });
}

export async function installSkills(params: InstallSkillParams): Promise<string> {
  return rpc('skills.install_skills', {
    source: params.source,
    skills: params.skills,
    agents: params.agents,
    scope: params.scope,
    project_path: params.projectPath ?? null,
    copy: params.copy,
  });
}

export async function removeSkill(
  name: string,
  scope: SkillScope,
  projectPath?: string | null,
): Promise<string> {
  return rpc('skills.remove_skill', { name, scope, project_path: projectPath ?? null });
}

export async function checkSkillUpdates(
  scope: SkillScope,
  projectPath?: string | null,
): Promise<UpdateCheck> {
  return rpc('skills.check_skill_updates', { scope, project_path: projectPath ?? null });
}

export async function updateSkills(
  scope: SkillScope,
  projectPath?: string | null,
): Promise<string> {
  return rpc('skills.update_skills', { scope, project_path: projectPath ?? null });
}

export async function listMarketTopSkills(limit?: number): Promise<MarketSkill[]> {
  return rpc('skills.list_market_top_skills', { limit });
}

export async function searchMarketSkills(query: string, limit?: number): Promise<MarketSkill[]> {
  return rpc('skills.search_market_skills', { query, limit });
}

export async function listWorkflows(): Promise<WorkflowInfo[]> {
  return rpc('workflow.list_workflows');
}

export async function runWorkflow(name: string): Promise<string> {
  return rpc('workflow.run_workflow', { name });
}

export async function listWorkflowRuns(): Promise<WorkflowRunRecord[]> {
  return rpc('workflow.list_workflow_runs');
}

export async function setWorkflowVar(key: string, value: string): Promise<void> {
  return rpc('workflow.set_workflow_var', { key, value });
}

export async function deleteWorkflowVar(key: string): Promise<void> {
  return rpc('workflow.delete_workflow_var', { key });
}

export async function listWorkflowVars(): Promise<Record<string, string>> {
  return rpc('workflow.list_workflow_vars');
}

export async function setWorkflowSecret(key: string, value: string): Promise<void> {
  return rpc('workflow.set_workflow_secret', { key, value });
}

export async function deleteWorkflowSecret(key: string): Promise<void> {
  return rpc('workflow.delete_workflow_secret', { key });
}

export async function listWorkflowSecrets(): Promise<string[]> {
  return rpc('workflow.list_workflow_secrets');
}

export async function generateWorkflow(description: string): Promise<string> {
  return rpc('workflow.generate_workflow', { description });
}

export async function pauseWorkflowSchedule(name: string): Promise<void> {
  return rpc('workflow.pause_workflow_schedule', { name });
}

export async function resumeWorkflowSchedule(name: string): Promise<void> {
  return rpc('workflow.resume_workflow_schedule', { name });
}

export async function getWorkflowRunDetail(id: string): Promise<WorkflowRunRecord> {
  return rpc('workflow.get_workflow_run_detail', { id });
}

export async function listMcpConnections(): Promise<McpConnectionInfo[]> {
  return rpc('mcp.list_mcp_connections');
}

export async function addMcpServer(
  name: string,
  command: string,
  args: string[],
  runtime?: string,
): Promise<McpConnectionInfo> {
  return rpc('mcp.add_mcp_server', { name, command, args, runtime: runtime ?? '' });
}

export async function removeMcpServer(id: string): Promise<void> {
  return rpc('mcp.remove_mcp_server', { id });
}

export async function connectMcpServer(id: string): Promise<void> {
  return rpc('mcp.connect_mcp_server', { id });
}

export async function disconnectMcpServer(id: string): Promise<void> {
  return rpc('mcp.disconnect_mcp_server', { id });
}

export async function updateMcpToolConfig(
  connectionId: string,
  toolName: string,
  enabled: boolean,
  confirmation: string,
): Promise<void> {
  return rpc('mcp.update_mcp_tool_config', {
    connection_id: connectionId,
    tool_name: toolName,
    enabled,
    confirmation,
  });
}

export async function getMcpConnectionStats(id: string): Promise<ConnectionStats> {
  return rpc('mcp.get_mcp_connection_stats', { id });
}

export async function restartMcpServer(id: string): Promise<void> {
  return rpc('mcp.restart_mcp_server', { id });
}

export async function getMcpServerLogs(id: string): Promise<string[]> {
  return rpc('mcp.get_mcp_server_logs', { id });
}

export async function updateMcpStartupPolicy(
  id: string,
  options: {
    launchOnStartup?: boolean;
    launchOnDemand?: boolean;
    priority?: number;
    maxRetries?: number;
    healthCheckIntervalMs?: number;
  },
): Promise<void> {
  return rpc('mcp.update_mcp_startup_policy', {
    id,
    launch_on_startup: options.launchOnStartup,
    launch_on_demand: options.launchOnDemand,
    priority: options.priority,
    max_retries: options.maxRetries,
    health_check_interval_ms: options.healthCheckIntervalMs,
  });
}

export async function getMcpAuditLogs(filter: McpAuditLogFilter): Promise<McpAuditLogRecord[]> {
  return rpc('mcp.get_mcp_audit_logs', { ...filter });
}

export async function exportMcpAuditLogs(
  filter: McpAuditLogFilter,
  format: 'csv' | 'json',
): Promise<string> {
  return rpc('mcp.export_mcp_audit_logs', { ...filter, format });
}

export async function clearMcpAuditLogs(olderThanDays?: number): Promise<number> {
  return rpc('mcp.clear_mcp_audit_logs', {
    older_than_days: olderThanDays,
  });
}

export async function updateMcpEnv(
  id: string,
  env: McpEnvValue[],
  remove: string[],
): Promise<McpEnvValue[]> {
  return rpc('mcp.update_mcp_env', { id, env, remove });
}

export async function getMcpTrustInfo(id: string): Promise<McpTrustInfo> {
  return rpc('mcp.get_mcp_trust_info', { id });
}

export async function trustMcpServer(id: string, trustLevel?: number): Promise<McpConnectionInfo> {
  return rpc('mcp.trust_mcp_server', { id, trust_level: trustLevel });
}

export async function revokeMcpTrust(serverHash: string): Promise<void> {
  return rpc('mcp.revoke_mcp_trust', { server_hash: serverHash });
}

export async function listMcpTrustedServers(): Promise<McpTrustedServer[]> {
  return rpc('mcp.list_mcp_trusted_servers');
}

export async function listMcpTemplates(): Promise<McpTemplate[]> {
  return rpc('mcp.list_mcp_templates');
}

export async function parseMcpCommand(input: string): Promise<ParsedMcpCommand> {
  return rpc('mcp.parse_mcp_command', { input });
}

export async function installMcpTemplate(
  templateId: string,
  name: string | undefined,
  env: McpEnvValue[],
): Promise<McpConnectionInfo> {
  return rpc('mcp.install_mcp_template', { template_id: templateId, name, env });
}

export async function addMcpServerFromCommand(
  input: string,
  name: string | undefined,
  env: McpEnvValue[],
): Promise<McpConnectionInfo> {
  return rpc('mcp.add_mcp_server_from_command', { input, name, env });
}

export async function searchMcpMarket(
  query: string,
  source: McpMarketSource,
  page = 1,
  pageSize = 20,
): Promise<McpMarketSearchResult> {
  return rpc('mcp.search_mcp_market', { query, source, page, page_size: pageSize });
}

export async function getMcpMarketDetail(
  serverId: string,
  source: McpMarketSource = 'builtin',
): Promise<McpMarketItem> {
  return rpc('mcp.get_mcp_market_detail', { server_id: serverId, source });
}

export async function installMcpFromMarket(
  serverId: string,
  name: string | undefined,
  env: McpEnvValue[],
  headers: McpEnvValue[] = [],
): Promise<McpConnectionInfo> {
  return rpc('mcp.install_mcp_from_market', { server_id: serverId, name, env, headers });
}

export async function updateMcpServer(
  id: string,
  request: UpdateMcpServerRequest,
): Promise<McpConnectionInfo> {
  return rpc('mcp.update_mcp_server', { id, ...request });
}

export async function testMcpConnection(id: string): Promise<McpTestResult> {
  return rpc('mcp.test_mcp_connection', { id });
}

export async function updateConversationMcp(
  sessionId: string,
  linkedMcpServers: string[],
): Promise<string[]> {
  return rpc('mcp.update_conversation_mcp', {
    session_id: sessionId,
    linked_mcp_servers: linkedMcpServers,
  });
}

export async function listRuntimes(): Promise<RuntimeInfo[]> {
  return rpc('toolchain.list_runtimes');
}

export async function getCachedRuntimes(): Promise<RuntimeInfo[]> {
  return rpc('toolchain.get_cached_runtimes');
}

export async function validateRuntime(runtimeType: string): Promise<string> {
  return rpc('toolchain.validate_runtime', { runtime_type: runtimeType });
}

export async function installRuntime(runtimeType: string, version?: string): Promise<RuntimeInfo> {
  return rpc('toolchain.install_runtime', { runtime_type: runtimeType, version: version ?? null });
}

export async function refreshRuntime(runtimeType: string): Promise<RuntimeInfo> {
  return rpc('toolchain.refresh_runtime', { runtime_type: runtimeType });
}

export async function suggestRuntimeForCommand(command: string): Promise<RuntimeSuggestion> {
  return rpc('toolchain.suggest_runtime_for_command', { command });
}

export async function listAvailableVersions(runtimeType: string): Promise<RuntimeVersion[]> {
  return rpc('toolchain.list_available_versions', { runtime_type: runtimeType });
}

export async function listInstalledVersions(runtimeType: string): Promise<InstalledVersion[]> {
  return rpc('toolchain.list_installed_versions', { runtime_type: runtimeType });
}

export async function switchRuntimeVersion(
  runtimeType: string,
  version: string,
): Promise<RuntimeInfo> {
  return rpc('toolchain.switch_runtime_version', { runtime_type: runtimeType, version });
}

export async function uninstallRuntimeVersion(
  runtimeType: string,
  version: string,
): Promise<RuntimeInfo> {
  return rpc('toolchain.uninstall_runtime_version', { runtime_type: runtimeType, version });
}

export async function getRuntimeInstallDir(): Promise<string> {
  return rpc('toolchain.get_runtime_install_dir');
}

export async function openVersionDirectory(runtimeType: string, version: string): Promise<string> {
  return rpc('toolchain.open_version_directory', { runtime_type: runtimeType, version });
}

export async function setRuntimeInstallDir(dir: string): Promise<string> {
  return rpc('toolchain.set_runtime_install_dir', { dir });
}

export async function refreshVersionCache(runtimeType: string): Promise<RuntimeVersion[]> {
  return rpc('toolchain.refresh_version_cache', { runtime_type: runtimeType });
}

export async function scanProject(path: string): Promise<ProjectScanResult> {
  return rpc('project_env.scan_project', { path });
}

export async function addBoundProject(path: string): Promise<BoundProject> {
  return rpc('project_env.add_bound_project', { path });
}

export async function listBoundProjects(): Promise<BoundProject[]> {
  return rpc('project_env.list_bound_projects');
}

export async function removeBoundProject(id: string): Promise<void> {
  return rpc('project_env.remove_bound_project', { id });
}

export async function syncProject(id: string): Promise<SyncResult> {
  return rpc('project_env.sync_project', { id });
}

export async function setRuntimeDefault(runtimeType: string, version: string): Promise<void> {
  return rpc('toolchain.set_runtime_default', { runtime_type: runtimeType, version });
}

export async function getRuntimeDefault(runtimeType: string): Promise<string | null> {
  return rpc('toolchain.get_runtime_default', { runtime_type: runtimeType });
}

export async function resolveVersion(runtimeType: string, versionSpec: string): Promise<string> {
  return rpc('toolchain.resolve_version', { runtime_type: runtimeType, version_spec: versionSpec });
}

export async function checkRuntimeUpdates(): Promise<VersionUpdate[]> {
  return rpc('toolchain.check_runtime_updates');
}

export async function detectPathConflicts(): Promise<PathConflict[]> {
  return rpc('toolchain.detect_path_conflicts');
}

export async function runtimeHealthCheck(): Promise<HealthCheckItem[]> {
  return rpc('toolchain.runtime_health_check');
}

export async function writeRuntimeVersionFile(path: string): Promise<WriteVersionFileResult> {
  return rpc('project_env.write_runtime_version_file', { path });
}

export async function batchInstallRuntimes(
  installs: BatchInstallItem[],
): Promise<BatchInstallResult[]> {
  return rpc('toolchain.batch_install_runtimes', { installs });
}

export async function getVersionManagers(runtimeType: string): Promise<VersionManager[]> {
  return rpc('toolchain.get_version_managers', { runtime_type: runtimeType });
}

export async function setActiveManager(runtimeType: string, managerId: string): Promise<void> {
  return rpc('toolchain.set_active_manager', { runtime_type: runtimeType, manager_id: managerId });
}

export async function getActiveManager(runtimeType: string): Promise<string | null> {
  return rpc('toolchain.get_active_manager', { runtime_type: runtimeType });
}

export async function installManagerTool(managerId: string, downloadUrl: string): Promise<string> {
  return rpc('toolchain.install_manager_tool', {
    manager_id: managerId,
    download_url: downloadUrl,
  });
}

export async function getRuntimesDiskUsage(): Promise<DiskUsageItem[]> {
  return rpc('toolchain.get_runtime_disk_usage');
}

export async function createPersona(params: CreatePersonaParams): Promise<PersonaInfo> {
  return rpc('persona.create_persona', { params });
}

export async function listPersonas(): Promise<PersonaInfo[]> {
  return rpc('persona.list_personas');
}

export async function getPersona(id: string): Promise<PersonaInfo> {
  return rpc('persona.get_persona', { id });
}

export async function updatePersona(id: string, params: UpdatePersonaParams): Promise<PersonaInfo> {
  return rpc('persona.update_persona', { id, params });
}

export async function deletePersona(id: string): Promise<void> {
  return rpc('persona.delete_persona', { id });
}

export async function resolvePersona(
  message: string,
  projectPath?: string,
  activePersonaId?: string,
): Promise<ResolveResult> {
  return rpc('persona.resolve_persona', {
    message,
    project_path: projectPath ?? null,
    active_persona_id: activePersonaId ?? null,
  });
}

export async function bindPersonaProject(
  personaId: string,
  projectPath: string,
  autoSelect?: boolean,
): Promise<void> {
  return rpc('persona.bind_persona_project', {
    persona_id: personaId,
    project_path: projectPath,
    auto_select: autoSelect ?? null,
  });
}

export async function unbindPersonaProject(personaId: string, projectPath: string): Promise<void> {
  return rpc('persona.unbind_persona_project', {
    persona_id: personaId,
    project_path: projectPath,
  });
}

export async function listPersonaProjects(personaId: string): Promise<PersonaProjectBinding[]> {
  return rpc('persona.list_persona_projects', { persona_id: personaId });
}

export async function getMemoryConfig(): Promise<MemoryConfig> {
  return rpc('memory.get_memory_config');
}

export async function updateMemoryConfig(config: MemoryConfig): Promise<MemoryConfig> {
  return rpc('memory.update_memory_config', { config });
}

export async function readMemoryFile(workspace?: string): Promise<MemoryFilesView> {
  return rpc('memory.read_memory_file', workspace ? { workspace } : {});
}

export async function writeMemoryFile(
  scope: 'project' | 'global',
  content: string,
  workspace?: string,
): Promise<{ path: string }> {
  return rpc('memory.write_memory_file', {
    scope,
    content,
    ...(workspace ? { workspace } : {}),
  });
}

export async function listProjects(): Promise<Project[]> {
  return rpc('project.list_projects');
}

export async function createProject(name: string, path: string): Promise<Project> {
  return rpc('project.create_project', { name, path });
}

export async function deleteProject(id: string): Promise<void> {
  return rpc('project.delete_project', { id });
}

export async function getProjectSessions(projectId: string): Promise<SessionSummary[]> {
  return rpc('project.get_project_sessions', { project_id: projectId });
}

export async function listProjectFiles(
  projectId: string,
): Promise<Array<{ name: string; path: string; is_dir: boolean; size: number }>> {
  return rpc('project.list_project_files', { project_id: projectId });
}

export async function getProjectChanges(projectId: string): Promise<ProjectFileChange[]> {
  return rpc('project.get_project_changes', { project_id: projectId });
}

export async function getProjectDiff(projectId: string, path: string): Promise<string> {
  return rpc('project.get_project_diff', { project_id: projectId, path });
}

export async function getProjectFilePair(
  projectId: string,
  path: string,
): Promise<ProjectFilePair> {
  return rpc('project.get_project_file_pair', { project_id: projectId, path });
}

export async function getProjectTree(
  projectId: string,
  maxDepth?: number,
): Promise<ProjectTreeNode[]> {
  return rpc('project.get_project_tree', { project_id: projectId, max_depth: maxDepth ?? null });
}

export async function searchProjectFiles(
  projectId: string,
  query: string,
  limit?: number,
): Promise<ProjectFileMatch[]> {
  return rpc('project.search_project_files', {
    project_id: projectId,
    query,
    limit: limit ?? null,
  });
}

export async function readProjectFile(
  projectId: string,
  path: string,
): Promise<ProjectFileContent> {
  return rpc('project.read_project_file', { project_id: projectId, path });
}

export async function getProjectGitStatus(projectId: string): Promise<GitStatusInfo> {
  return rpc('project.git_status', { project_id: projectId });
}

export async function initProjectGit(projectId: string): Promise<GitStatusInfo> {
  return rpc('project.git_init', { project_id: projectId });
}

export async function getProjectGitBranches(projectId: string): Promise<BranchInfo[]> {
  return rpc('project.git_branches', { project_id: projectId });
}

export async function getProjectGitLog(projectId: string, limit?: number): Promise<GitCommit[]> {
  return rpc('project.git_log', { project_id: projectId, limit: limit ?? null });
}

export async function commitProjectGit(projectId: string, message: string): Promise<string | null> {
  return rpc('project.git_commit', { project_id: projectId, message });
}

export async function createProjectGitBranch(projectId: string, name: string): Promise<void> {
  return rpc('project.git_branch_create', { project_id: projectId, name });
}

export async function switchProjectGitBranch(projectId: string, name: string): Promise<void> {
  return rpc('project.git_branch_switch', { project_id: projectId, name });
}

export async function deleteProjectGitBranch(projectId: string, name: string): Promise<void> {
  return rpc('project.git_branch_delete', { project_id: projectId, name });
}

export async function pullProjectGit(projectId: string): Promise<string> {
  return rpc('project.git_pull', { project_id: projectId });
}

export async function pushProjectGit(projectId: string): Promise<string> {
  return rpc('project.git_push', { project_id: projectId });
}

export async function getProjectGitAnchorBranches(projectId: string): Promise<AnchorBranchList> {
  return rpc('project.git_anchor_branches', { project_id: projectId });
}

export async function fetchProjectGit(projectId: string): Promise<string> {
  return rpc('project.git_fetch', { project_id: projectId });
}

export async function createProjectGitBranchFromRemote(
  projectId: string,
  remote: string,
  branch: string,
): Promise<void> {
  return rpc('project.git_branch_create_from_remote', {
    project_id: projectId,
    remote,
    branch,
  });
}

export async function fastForwardProjectGitBranch(
  projectId: string,
  localBranch: string,
): Promise<string> {
  return rpc('project.git_branch_fast_forward', {
    project_id: projectId,
    local_branch: localBranch,
  });
}
