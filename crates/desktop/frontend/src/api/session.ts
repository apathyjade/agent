import { rpc } from './rpc';
import { listen } from '@tauri-apps/api/event';
import type {
  ChildSessionInfo,
  ConversationSummary,
  Message,
  Session,
  SessionConfig,
  SessionSummary,
  StreamChunk,
  TaskMode,
  SessionTaskRecord,
  ArchiveOutcome,
  SessionGitStatus,
  SessionDeleteRisk,
  TurnLogSummary,
  TurnLogRecord,
  LlmTraceSummary,
  LlmTraceRecord,
} from '../types';

export async function createSession(
  title: string,
  modelId: string,
  systemPrompt?: string,
  personaId?: string,
  projectId?: string,
  provider?: string,
  anchorBranch?: string,
): Promise<Session> {
  return rpc('session.create_session', {
    title,
    model_id: modelId,
    provider,
    system_prompt: systemPrompt,
    persona_id: personaId,
    project_id: projectId,
    anchor_branch: anchorBranch,
  });
}

export async function listSessions(
  includeArchived?: boolean,
  projectId?: string,
): Promise<SessionSummary[]> {
  return rpc('session.list_sessions', { include_archived: includeArchived, project_id: projectId });
}

export async function listChildSessions(sessionId: string): Promise<ChildSessionInfo[]> {
  return rpc('session.list_children', { session_id: sessionId });
}

export async function getSession(id: string): Promise<Session | null> {
  return rpc('session.get_session', { id });
}

export async function deleteSession(id: string, force = false): Promise<void> {
  return rpc('session.delete_session', { id, force });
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

export async function updateSessionConfig(id: string, config: SessionConfig): Promise<void> {
  return rpc('session.update_session_config', { id, config });
}

export async function updateSessionTaskMode(id: string, mode: TaskMode): Promise<void> {
  return rpc('session.update_session_task_mode', { id, mode });
}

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
      turn_id: turnId ?? null,
    });
    return result;
  } finally {
    unlisten();
  }
}

export async function getMessages(sessionId: string): Promise<Message[]> {
  return rpc('session.get_messages', { session_id: sessionId });
}

export async function getRequestContext(sessionId: string): Promise<string | null> {
  return rpc('session.get_request_context', { session_id: sessionId });
}

export async function getSessionSummaries(sessionId: string): Promise<ConversationSummary[]> {
  return rpc('lifecycle.get_session_summaries', { session_id: sessionId });
}

export async function forceGenerateSummary(sessionId: string): Promise<ConversationSummary> {
  return rpc('lifecycle.force_generate_summary', { session_id: sessionId });
}

export async function archiveSession(id: string, commitMessage?: string): Promise<ArchiveOutcome> {
  return rpc('session.archive_session', { id, commit_message: commitMessage });
}

export async function unarchiveSession(id: string): Promise<void> {
  return rpc('session.unarchive_session', { id });
}

export async function listArchivedSessions(): Promise<SessionSummary[]> {
  return rpc('session.list_archived_sessions', {});
}

export async function getSessionGitStatus(sessionId: string): Promise<SessionGitStatus> {
  return rpc('session.git_status', { session_id: sessionId });
}

export async function getSessionDeleteRisk(sessionId: string): Promise<SessionDeleteRisk> {
  return rpc('session.delete_preflight', { session_id: sessionId });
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
