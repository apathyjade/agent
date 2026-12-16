import { rpc } from './rpc';
import type { DecomposedIntentPayload, ScopePayload } from './plan';

// ── Intent Types ──

/** A domain of intents. Wire shape mirrors the backend `IntentDomainInfo`. */
export interface IntentDomainInfo {
  id: string;
  name: string;
  description: string;
  is_active: boolean;
  source: string;
  version: number;
  created_at: string;
  updated_at: string;
}

/** An intent. Wire shape mirrors the backend `IntentInfo`; arrays are real. */
export interface IntentInfo {
  id: string;
  domain_id: string;
  name: string;
  description: string;
  examples: string[];
  workflow: string;
  allowed_tools: string[];
  /** Intent-bound installed skill ids; sourced from `resource_scopes(owner=intent)`. */
  skills: string[];
  /** Intent-bound MCP server names; sourced from `resource_scopes(owner=intent)`. */
  mcp_servers: string[];
  default_agent: string;
  scope: string;
  enabled: boolean;
  version: number;
  confidence_threshold: number;
  fallback_intent: string;
  path: string;
  system_prompt_appendix: string;
  model_id: string;
  max_iterations: number | null;
  /** 偏好角色名；空数组表示不按角色收窄工具与轮数。 */
  preferred_roles: string[];
  /** 角色配置的模型覆盖；空字符串表示沿用 `model_id`。 */
  model_override: string;
  /** 角色配置的轮数上限；`null` 表示沿用 `max_iterations`。 */
  budget_cap: number | null;
  sort_order: number;
  created_at: string;
  updated_at: string;
}

/** Session-level intent domain state returned by the backend. */
export interface SessionIntentState {
  domain_id: string | null;
  domain_name: string | null;
  /** `'none'` = 通用（不绑定领域）；`'pinned'` = 绑定到指定领域。 */
  mode: 'pinned' | 'none';
}

/** One candidate considered while routing. */
export interface IntentCandidate {
  intent_id: string;
  name: string;
  domain_id: string;
  score: number;
  signal: 'embedding' | 'llm' | 'rule' | 'probe' | 'fallback';
}

/** One intent produced by a decomposition. */
export interface DecomposedIntentInfo {
  intent_id: string;
  intent_name: string;
  instruction: string;
  confidence: number;
  uncertain: boolean;
}

/**
 * 本回合意图路由的结局。后端 `TurnIntentOutcome` 以 `kind` 做 serde 标签，
 * `task` 分支的 `intents` / `scope` 与 `DecomposeMessageResult` 同形。
 */
export type TurnIntentOutcome =
  | { kind: 'chat' }
  | {
      kind: 'clarify';
      clarification_id: string;
      question: string;
      round: number;
      max_rounds: number;
    }
  | {
      kind: 'task';
      plan_id: string;
      intents: DecomposedIntentPayload[];
      scope: ScopePayload | null;
    }
  | { kind: 'unavailable' };

/** Payload of the `turn_intent` Tauri event. */
export interface TurnIntentEvent {
  session_id: string;
  outcome: TurnIntentOutcome;
}

/** Payload of the `intent_resolved` Tauri event. */
export interface IntentResolvedEvent {
  session_id: string;
  domain_id: string;
  domain_name: string;
  /** Ordered intents produced by this decomposition; empty = zero intents. */
  intents: DecomposedIntentInfo[];
  confidence: number;
  uncertain: boolean;
  source: 'embedding' | 'llm' | 'rule' | 'probe' | 'fallback';
  candidates: IntentCandidate[];
  elapsed_ms: number;
  llm_calls: number;
  probe_used: boolean;
}

/** One intent recorded in a route trace. */
export interface TraceIntent {
  intent_id: string;
  intent_name: string;
  instruction: string;
  confidence: number;
  uncertain: boolean;
}

/** 第二级收窄摘要；`skipped` 非空表示未收窄及其原因。 */
export interface ScopeTrace {
  catalog_size: number;
  selected: number;
  cached: boolean;
  skipped: string | null;
}

/** One row returned by the read-only route trace IPC. */
export interface RouteTrace {
  at: string;
  session_id: string;
  message_excerpt: string;
  intents: TraceIntent[];
  candidates: IntentCandidate[];
  confidence: number;
  uncertain: boolean;
  source: 'embedding' | 'llm' | 'rule' | 'probe' | 'fallback';
  elapsed_ms: number;
  llm_calls: number;
  probe_used: boolean;
  /** 旧后端不返回该字段时为 `null`。 */
  scope: ScopeTrace | null;
}

/**
 * Editable intent fields. Every field is optional: absent on create means the
 * schema default, absent on update means "keep the stored value". To clear a
 * string send `""`, to clear a list send `[]`, to clear `max_iterations` or
 * `budget_cap` send `null`.
 */
export type IntentInput = Partial<
  Omit<IntentInfo, 'id' | 'domain_id' | 'version' | 'created_at' | 'updated_at'>
>;

// ── Intent Domain Commands ──

export async function listIntentDomains(): Promise<IntentDomainInfo[]> {
  return rpc('intent.list_intent_domains');
}

export async function getActiveIntentDomain(): Promise<IntentDomainInfo | null> {
  return rpc('intent.get_active_intent_domain');
}

export async function createIntentDomain(
  name: string,
  description: string,
): Promise<IntentDomainInfo> {
  return rpc('intent.create_intent_domain', { name, description });
}

export async function updateIntentDomain(
  id: string,
  name: string,
  description: string,
): Promise<IntentDomainInfo> {
  return rpc('intent.update_intent_domain', { id, name, description });
}

export async function deleteIntentDomain(id: string): Promise<void> {
  return rpc('intent.delete_intent_domain', { id });
}

export async function setActiveIntentDomain(id: string): Promise<void> {
  return rpc('intent.set_active_intent_domain', { id });
}

// ── Intent Commands ──

export async function listIntents(domainId: string): Promise<IntentInfo[]> {
  return rpc('intent.list_intents', { domain_id: domainId });
}

export async function getIntent(id: string): Promise<IntentInfo> {
  return rpc('intent.get_intent', { id });
}

export async function createIntent(domainId: string, intent: IntentInput): Promise<IntentInfo> {
  return rpc('intent.create_intent', { domain_id: domainId, intent });
}

export async function updateIntent(id: string, intent: IntentInput): Promise<IntentInfo> {
  return rpc('intent.update_intent', { id, intent });
}

export async function deleteIntent(id: string): Promise<void> {
  return rpc('intent.delete_intent', { id });
}

export async function setIntentEnabled(id: string, enabled: boolean): Promise<void> {
  return rpc('intent.set_intent_enabled', { id, enabled });
}

// ── Intent Import / Export Commands ──

export async function importIntentDomain(json: string, name: string): Promise<IntentDomainInfo> {
  return rpc('intent.import_intent_domain', { json, name });
}

export async function exportIntentDomain(domainId: string): Promise<string> {
  return rpc('intent.export_intent_domain', { domain_id: domainId });
}

// ── Session Intent Domain Commands ──

export async function getSessionIntentState(sessionId: string): Promise<SessionIntentState> {
  return rpc('intent.get_session_intent_state', { session_id: sessionId });
}

export async function setSessionIntentDomain(
  sessionId: string,
  domainId: string | null,
): Promise<SessionIntentState> {
  return rpc('intent.set_session_intent_domain', { session_id: sessionId, domain_id: domainId });
}

/** Read the most recent routing decisions (debug panel only). */
export async function getRecentRouteTraces(): Promise<RouteTrace[]> {
  return rpc('intent.get_recent_route_traces');
}

/** 最近轨迹的收窄汇总；空样本时全部为 0。 */
export interface ScopeMetrics {
  samples: number;
  attempted: number;
  applied: number;
  cached: number;
  skipped: number;
  not_requested: number;
  selected_total: number;
  catalog_total: number;
  catalog_tokens_total: number;
  selected_tokens_total: number;
  avg_elapsed_ms: number;
  avg_llm_calls: number;
  applied_rate: number;
  cache_rate: number;
  skip_rate: number;
  selected_ratio: number;
  token_saving_rate: number;
}

/** Read the aggregated scope metrics of the recent traces (debug panel only). */
export async function getScopeMetrics(): Promise<ScopeMetrics> {
  return rpc('intent.get_scope_metrics');
}

/** 单个工具的资源使用情况与收缩建议。 */
export interface ToolUsage {
  tool: string;
  scoped_times: number;
  used_times: number;
  suggested_removal: boolean;
}

/** Read the aggregated tool usage feedback (debug panel only). */
export async function getScopeUsage(): Promise<ToolUsage[]> {
  return rpc('intent.get_scope_usage');
}

// ── 路由配置 / 待答澄清 ──

/** 每轮意图路由的全局配置。 */
export interface RoutingConfig {
  /** 是否按每轮消息自动路由意图。 */
  per_turn_routing: boolean;
  /** 是否启用三级路由中的编排（默认关闭，关闭时行为不变）。 */
  orchestrate: boolean;
  /** 单次澄清最多追问轮数（1–10）。 */
  clarify_max_rounds: number;
  /** 路由超时毫秒数（100–60000）。 */
  route_timeout_ms: number;
}

/** 读取路由配置。 */
export async function getRoutingConfig(): Promise<RoutingConfig> {
  return rpc('intent.get_routing_config');
}

/** 保存路由配置的部分字段，返回更新后的完整配置。 */
export async function setRoutingConfig(
  config: Partial<RoutingConfig>,
): Promise<RoutingConfig> {
  return rpc('intent.set_routing_config', config);
}

/** 待回答的澄清问题。 */
export interface PendingClarification {
  question: string;
  round: number;
  max_rounds: number;
}

/** 读取会话当前待回答的澄清问题；无则返回 null。 */
export async function getPendingClarification(
  sessionId: string,
): Promise<PendingClarification | null> {
  return rpc('intent.get_pending_clarification', { session_id: sessionId });
}
