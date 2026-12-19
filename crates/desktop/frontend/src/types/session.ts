/** 回合日志阶段。 */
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
