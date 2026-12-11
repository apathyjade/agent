import { rpc } from './rpc';
import { listen } from '@tauri-apps/api/event';
import type { Session, SessionSummary, Message, StreamChunk, PlanDetail, TaskMode, SessionTaskRecord } from '../types';

export async function createSession(
  title: string,
  modelId: string,
  systemPrompt?: string,
  personaId?: string,
  projectId?: string,
  provider?: string,
): Promise<Session> {
  return rpc('session.create_session', {
    title,
    model_id: modelId,
    provider,
    system_prompt: systemPrompt,
    persona_id: personaId,
    project_id: projectId,
  });
}

export async function listSessions(
  includeArchived?: boolean,
  projectId?: string,
): Promise<Session[]> {
  return rpc('session.list_sessions', { include_archived: includeArchived, project_id: projectId });
}

export async function getSession(id: string): Promise<Session | null> {
  return rpc('session.get_session', { id });
}

export async function deleteSession(id: string): Promise<void> {
  return rpc('session.delete_session', { id });
}

export async function updateSessionTitle(id: string, title: string): Promise<void> {
  return rpc('session.update_session_title', { id, title });
}

export async function updateSessionModel(
  id: string,
  modelId: string,
  provider?: string,
): Promise<void> {
  return rpc('session.update_session_model', { id, model_id: modelId, provider });
}

export async function clearSession(sessionId: string): Promise<void> {
  return rpc('session.clear_session', { session_id: sessionId });
}

export async function updateSessionConfig(id: string, config: string): Promise<void> {
  return rpc('session.update_session_config', { id, config });
}

export async function updateSessionTaskMode(
  id: string,
  mode: TaskMode,
): Promise<void> {
  return rpc('session.update_session_task_mode', { id, mode });
}

/** 读取会话当前任务状态；没有记录返回 null。 */
export async function getSessionTaskState(sessionId: string): Promise<SessionTaskRecord | null> {
  return rpc('session.get_session_task_state', { session_id: sessionId });
}

export async function sendMessage(
  sessionId: string,
  content: string,
  toolsEnabled?: boolean,
  activePersonaId?: string,
): Promise<Message> {
  return rpc('session.send_message', {
    session_id: sessionId,
    content,
    tools_enabled: toolsEnabled,
    active_persona_id: activePersonaId ?? null,
  });
}

export async function sendMessageStream(
  sessionId: string,
  content: string,
  onChunk: (chunk: StreamChunk) => void,
  toolsEnabled?: boolean,
  activePersonaId?: string,
  planId?: string,
  turnId?: string,
): Promise<string> {
  const unlisten = await listen<StreamChunk>('stream_chunk', (event) => {
    onChunk(event.payload);
  });

  try {
    const result = await rpc<string>('session.send_message_stream', {
      session_id: sessionId,
      content,
      tools_enabled: toolsEnabled,
      active_persona_id: activePersonaId ?? null,
      plan_id: planId ?? null,
      turn_id: turnId ?? null,
    });
    return result;
  } finally {
    unlisten();
  }
}

/**
 * 执行一条已落库的待确认计划（`execution.execute_plan`），并转发流式分片。
 * 与 `sendMessageStream` 一样监听 `stream_chunk`，`finally` 里必定解绑。
 */
export async function executePlanStream(
  sessionId: string,
  planId: string,
  onChunk: (chunk: StreamChunk) => void,
): Promise<string> {
  const unlisten = await listen<StreamChunk>('stream_chunk', (event) => {
    onChunk(event.payload);
  });

  try {
    const result = await rpc<string>('execution.execute_plan', {
      session_id: sessionId,
      plan_id: planId,
    });
    return result;
  } finally {
    unlisten();
  }
}

export async function getMessages(sessionId: string): Promise<Message[]> {  return rpc('session.get_messages', { session_id: sessionId });
}

export async function getRequestContext(sessionId: string): Promise<string | null> {
  return rpc('session.get_request_context', { session_id: sessionId });
}

export async function getSessionSummaries(sessionId: string): Promise<SessionSummary[]> {
  return rpc('lifecycle.get_session_summaries', { session_id: sessionId });
}

export async function forceGenerateSummary(sessionId: string): Promise<void> {
  return rpc('lifecycle.force_generate_summary', { session_id: sessionId });
}

export async function archiveSession(id: string): Promise<void> {
  return rpc('session.archive_session', { id });
}

export async function unarchiveSession(id: string): Promise<void> {
  return rpc('session.unarchive_session', { id });
}

// ── Execution Commands ──

export async function executePlan(
  sessionId: string,
  planJson: string,
  turnId?: string,
): Promise<void> {
  return rpc('execution.execute_plan', {
    session_id: sessionId,
    plan_json: planJson,
    turn_id: turnId ?? null,
  });
}

export async function pauseExecution(sessionId: string): Promise<void> {
  return rpc('execution.pause_execution', { session_id: sessionId });
}

export async function resumeExecution(sessionId: string): Promise<void> {
  return rpc('execution.resume_execution', { session_id: sessionId });
}

export async function cancelExecution(sessionId: string): Promise<void> {
  return rpc('execution.cancel_execution', { session_id: sessionId });
}

export async function getExecutionStatus(sessionId: string): Promise<string | null> {
  return rpc('execution.get_execution_status', { session_id: sessionId });
}

export async function getPlanDetail(planId: string): Promise<PlanDetail | null> {
  return rpc('execution.get_plan_detail', { plan_id: planId });
}

// ── Turn log ──

export type TurnLogStage =
  | 'question'
  | 'understand'
  | 'plan'
  | 'confirm'
  | 'route'
  | 'prepare'
  | 'execute'
  | 'review'
  | 'answer'
  | 'notice';

export type TurnLogLevel = 'info' | 'warn' | 'error';

export interface TurnLogEntry {
  seq: number;
  at: string;
  stage: TurnLogStage;
  level: TurnLogLevel;
  title: string;
  summary: string;
  elapsed_ms: number | null;
  detail?: unknown;
}

export interface TurnLogSummary {
  turn_id: string;
  session_id: string;
  status: 'completed' | 'failed' | 'cancelled';
  path: 'fast' | 'deep' | 'planned' | 'autonomous' | 'unknown';
  question: string;
  model_id: string | null;
  persona_name: string | null;
  started_at: string;
  total_ms: number | null;
  entry_count: number;
}

export type TurnLogRecord = TurnLogSummary & {
  finished_at: string | null;
  entries: TurnLogEntry[];
};

export interface LlmTraceSummary {
  id: string;
  turn_id: string;
  session_id: string;
  seq: number;
  stage: string;
  round: number | null;
  model_id: string | null;
  started_at: string;
  elapsed_ms: number | null;
  request_tokens: number | null;
  response_tokens: number | null;
  is_truncated: boolean;
  is_error: boolean;
  error: string | null;
}

export interface LlmTraceRecord extends LlmTraceSummary {
  request_json: string;
  response_json: string;
}

export interface LlmTraceEvent {
  session_id: string;
  turn_id: string;
  trace: LlmTraceSummary;
}

/** 实时推送的 session_log 事件负载（detail 为空）。 */
export interface SessionLogEvent {
  session_id: string;
  turn_id: string;
  entry: TurnLogEntry;
}

/** 回合结束时推送的 session_log_done 事件负载。 */
export interface SessionLogDoneEvent {
  session_id: string;
  turn_id: string;
  status: TurnLogRecord['status'];
}

export async function getSessionTurnLogs(sessionId: string): Promise<TurnLogSummary[]> {
  return rpc('session.get_session_turn_logs', { session_id: sessionId });
}

export async function getSessionTurnLog(turnId: string): Promise<TurnLogRecord | null> {
  return rpc('session.get_session_turn_log', { turn_id: turnId });
}

export async function getSessionLlmTraces(turnId: string): Promise<LlmTraceSummary[]> {
  return rpc('session.get_session_llm_traces', { turn_id: turnId });
}

export async function getSessionLlmTrace(id: string): Promise<LlmTraceRecord | null> {
  return rpc('session.get_session_llm_trace', { id });
}
