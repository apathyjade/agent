import type { StateCreator } from 'zustand';
import type {
  Session,
  Message,
  SessionMode,
  ExecutionLogEntry,
  ToolInfo,
  SystemPrompt,
  TaskMode,
  TaskState,
} from '../types';
import type { SessionIntentState, TurnIntentOutcome } from '../api/intent';
import type {
  LlmTraceEvent,
  LlmTraceSummary,
  SessionLogEvent,
  TurnLogEntry,
  TurnLogSummary,
} from '../api/session';
import { cancelSubagent } from '../api/agents';
import * as api from '../api/tauri';
import { parseTaskState } from '../types';

export interface SessionSlice {
  sessions: Session[];
  currentSession: Session | null;
  messages: Message[];

  // Execution state
  sessionMode: SessionMode;
  executionLogs: ExecutionLogEntry[];

  // Intent domain state for the active session
  intentDomainId: string | null;
  intentDomainName: string | null;
  intentDomainMode: 'pinned' | 'none';
  /** 请求领域选择器聚焦/展开的计数器；ChatInput 拦截发送时递增。 */
  intentDomainFocusNonce: number;
  requestIntentDomainFocus: () => void;
  /** 本回合意图路由结局（`turn_intent` 事件）；`null` 表示尚未收到。 */
  currentTurnOutcome: TurnIntentOutcome | null;
  /** 当前待回复的澄清问题；非空时聊天区展示澄清卡。 */
  clarifyPrompt: { question: string; round: number; max_rounds: number } | null;

  // ── 会话日志（回合时间线）──
  /** 本回合 id；由 `beginTurn` 生成并贯穿拆解 / 流式 / 执行。 */
  activeTurnId: string | null;
  /** 当前回合实时条目（随 `session_log` 事件追加）。 */
  liveTurnLog: { turnId: string; entries: TurnLogEntry[] } | null;
  sessionLogs: TurnLogSummary[];
  sessionLogOpen: boolean;
  llmTracesByTurn: Record<string, LlmTraceSummary[]>;
  panelWidth: number;

  // ── 子代理会话（内联卡片展开查看）──
  childSessions: Session[];
  /** 已加载的子会话消息缓存，按子会话 id 索引。 */
  childMessagesBySession: Record<string, Message[]>;
  fetchChildSessions: (parentId?: string) => Promise<void>;
  fetchChildMessages: (childId: string) => Promise<void>;
  cancelChildSession: (childId: string) => Promise<void>;
  /** 当前会话的清单 / DAG；由任务工具推送填充。 */
  taskState: TaskState | null;

  beginTurn: () => string;
  appendLiveLog: (payload: SessionLogEvent) => void;
  clearLiveLog: () => void;
  fetchSessionLogs: () => Promise<void>;
  openSessionLog: () => void;
  closeSessionLog: () => void;
  setPanelWidth: (width: number) => void;
  appendLlmTrace: (payload: LlmTraceEvent) => void;
  fetchLlmTraces: (turnId: string) => Promise<void>;

  fetchSessions: () => Promise<void>;
  /** 重新拉取当前会话的消息（子代理报告到达后调用）。 */
  refreshMessages: () => Promise<void>;
  createSession: (
    title: string,
    modelId: string,
    systemPrompt?: string,
    personaId?: string,
    projectId?: string,
    provider?: string,
  ) => Promise<void>;
  selectSession: (id: string) => Promise<void>;
  deleteSession: (id: string, force?: boolean) => Promise<void>;
  updateSessionTitle: (id: string, title: string) => Promise<void>;
  updateSessionModel: (id: string, modelId: string, provider?: string) => Promise<void>;
  clearSession: () => Promise<void>;
  newChat: () => void;
  sendMessage: (content: string) => Promise<void>;
  updateSessionConfig: (id: string, config: Record<string, unknown>) => Promise<void>;
  updateSessionWorkspace: (id: string, workspacePath: string | null) => Promise<void>;
  /** 修改会话任务模式；下一回合生效。 */
  setTaskMode: (id: string, mode: TaskMode) => Promise<void>;
  /** 接收 `task_state_updated` 推送的清单或 DAG。 */
  setTaskState: (taskState: TaskState | null) => void;

  // Intent domain actions
  fetchSessionIntentState: (sessionId: string) => Promise<void>;
  setSessionIntentDomain: (sessionId: string, domainId: string | null) => Promise<void>;

  // Execution actions
  setSessionMode: (mode: SessionMode) => void;
  addExecutionLog: (entry: ExecutionLogEntry) => void;
  clearExecutionLogs: () => void;

  // ── Tools state (merged from toolSlice) ──
  tools: ToolInfo[];
  fetchTools: () => Promise<void>;
  toggleTool: (name: string, enabled: boolean) => Promise<void>;

  // ── System prompts state (merged from promptSlice) ──
  systemPrompts: SystemPrompt[];
  fetchSystemPrompts: () => Promise<void>;
  createSystemPrompt: (name: string, content: string, isDefault: boolean) => Promise<void>;
  deleteSystemPrompt: (id: string) => Promise<void>;
  setDefaultSystemPrompt: (id: string) => Promise<void>;
}

export const createSessionSlice: StateCreator<any, [], [], SessionSlice> = (set, get) => ({
  sessions: [],
  currentSession: null,
  messages: [],
  tools: [],
  systemPrompts: [],
  sessionMode: 'chat',
  executionLogs: [],
  taskState: null,
  intentDomainId: null,
  intentDomainName: null,
  intentDomainMode: 'none',
  intentDomainFocusNonce: 0,
  currentTurnOutcome: null,
  clarifyPrompt: null,
  activeTurnId: null,
  liveTurnLog: null,
  sessionLogs: [],
  sessionLogOpen: false,
  childSessions: [],
  childMessagesBySession: {},
  llmTracesByTurn: {},
  panelWidth: (() => {
    try {
      const saved = Number(localStorage.getItem('session-log-panel-width'));
      return Number.isFinite(saved) && saved >= 360 && saved <= 900 ? saved : 480;
    } catch {
      return 480;
    }
  })(),

  fetchSessions: async () => {
    get().setLoading(true);
    try {
      const sessions = await api.listSessions(true);
      set({ sessions, loading: false });
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  refreshMessages: async () => {
    const id = get().currentSession?.id;
    if (!id) return;
    try {
      const messages = await api.getMessages(id);
      set({ messages });
    } catch (err) {
      console.error('Failed to refresh messages:', err);
    }
  },

  createSession: async (title, modelId, systemPrompt, personaId, projectId, provider) => {
    get().setLoading(true);
    try {
      const conv = await api.createSession(
        title,
        modelId,
        systemPrompt,
        personaId,
        projectId,
        provider,
      );
      await get().fetchSessionIntentState(conv.id);

      set((state: any) => ({
        sessions: [conv, ...state.sessions],
        currentSession: conv,
        messages: [],
        taskState: null,
        childSessions: [],
        childMessagesBySession: {},
        loading: false,
        error: null,
      }));
    } catch (err) {
      set({ error: String(err), loading: false });
      // 把失败抛给调用方（如欢迎页），由页面决定是否引导初始化 Git 或提示。
      throw err;
    }
  },

  selectSession: async (id) => {
    get().setLoading(true);
    try {
      const conv = await api.getSession(id);
      if (conv) {
        const messages = await api.getMessages(id);
        // Load persisted request context for this session
        const ctxJson = await api.getRequestContext(id);
        if (ctxJson) {
          try {
            get().setSessionMessages(JSON.parse(ctxJson));
          } catch (err) {
            console.error('Failed to parse session messages:', err);
          }
        }
        set({
          currentSession: conv,
          messages,
          clarifyPrompt: null,
          childSessions: [],
          childMessagesBySession: {},
          loading: false,
        });
        await get().fetchSessionIntentState(id);
        void get().fetchChildSessions(id);
        // 恢复上次落库的清单 / DAG；解析失败按无状态处理，不影响聊天。
        try {
          const record = await api.getSessionTaskState(id);
          const task = record ? parseTaskState(record.payload) : null;
          set({ taskState: task });
        } catch (err) {
          console.error('Failed to fetch session task state:', err);
          set({ taskState: null });
        }
        // 刷新 / 切换会话后，从后端回填仍然待回答的澄清问题。
        try {
          const pending = await api.getPendingClarification(id);
          set({
            clarifyPrompt: pending
              ? { question: pending.question, round: pending.round, max_rounds: pending.max_rounds }
              : null,
          });
        } catch (err) {
          console.error('Failed to fetch pending clarification:', err);
          set({ clarifyPrompt: null });
        }
      }
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  deleteSession: async (id, force = false) => {
    get().setLoading(true);
    try {
      await api.deleteSession(id, force);
      const isCurrent = get().currentSession?.id === id;
      set((state: any) => ({
        sessions: state.sessions.filter((c: Session) => c.id !== id),
        currentSession: isCurrent ? null : state.currentSession,
        messages: isCurrent ? [] : state.messages,
        intentDomainId: isCurrent ? null : state.intentDomainId,
        intentDomainName: isCurrent ? null : state.intentDomainName,
        intentDomainMode: isCurrent ? 'none' : state.intentDomainMode,
        loading: false,
      }));
      if (isCurrent) {
        // 删除当前会话后切换到会话初始页
        get().newChat();
      }
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  updateSessionTitle: async (id, title) => {
    try {
      await api.updateSessionTitle(id, title);
      set((state: any) => ({
        sessions: state.sessions.map((c: Session) => (c.id === id ? { ...c, title } : c)),
        currentSession:
          state.currentSession?.id === id
            ? { ...state.currentSession, title }
            : state.currentSession,
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  updateSessionModel: async (id, modelId, provider) => {
    try {
      await api.updateSessionModel(id, modelId, provider);
      set((state: any) => ({
        sessions: state.sessions.map((c: Session) =>
          c.id === id ? { ...c, model_id: modelId, provider: provider ?? c.provider } : c,
        ),
        currentSession:
          state.currentSession?.id === id
            ? {
                ...state.currentSession,
                model_id: modelId,
                provider: provider ?? state.currentSession.provider,
              }
            : state.currentSession,
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  clearSession: async () => {
    const { currentSession } = get();
    if (!currentSession) return;
    try {
      await api.clearSession(currentSession.id);
      set({ messages: [] });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  newChat: () => {
    set({
      currentSession: null,
      messages: [],
      taskState: null,
      intentDomainId: null,
      intentDomainName: null,
      intentDomainMode: 'none',
      clarifyPrompt: null,
      childSessions: [],
      childMessagesBySession: {},
    });
  },

  sendMessage: async (content) => {
    const { currentSession } = get();
    if (!currentSession) return;

    const userMessage: Message = {
      id: Date.now().toString(),
      session_id: currentSession.id,
      role: 'user',
      content,
      created_at: new Date().toISOString(),
    };

    set((state: any) => ({
      messages: [...state.messages, userMessage],
      loading: true,
      error: null,
    }));

    try {
      const assistantMsg = await api.sendMessage(currentSession.id, content);
      set((state: any) => ({
        messages: [...state.messages, assistantMsg],
        loading: false,
      }));
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  updateSessionConfig: async (id, config) => {
    try {
      const configStr = JSON.stringify(config);
      await api.updateSessionConfig(id, configStr);
      set((state: any) => ({
        sessions: state.sessions.map((s: any) => (s.id === id ? { ...s, config: configStr } : s)),
        currentSession:
          state.currentSession?.id === id
            ? { ...state.currentSession, config: configStr }
            : state.currentSession,
      }));
    } catch (err) {
      console.error('Failed to update session config:', err);
    }
  },

  setTaskMode: async (id, mode) => {
    try {
      await api.updateSessionTaskMode(id, mode);
      // 切模式只影响下一回合；旧模式的清单/DAG 不再适用，清空面板。
      set((state: any) => {
        const isCurrent = state.currentSession?.id === id;
        return {
          sessions: state.sessions.map((s: any) => (s.id === id ? { ...s, task_mode: mode } : s)),
          currentSession: isCurrent
            ? { ...state.currentSession, task_mode: mode }
            : state.currentSession,
          ...(isCurrent ? { taskState: null } : {}),
        };
      });
    } catch (err) {
      console.error('Failed to update session task mode:', err);
    }
  },

  setTaskState: (taskState) => set({ taskState }),

  // ── Intent Domain Actions ──

  fetchSessionIntentState: async (sessionId) => {
    try {
      const state: SessionIntentState = await api.getSessionIntentState(sessionId);
      set({
        intentDomainId: state.domain_id,
        intentDomainName: state.domain_name,
        intentDomainMode: state.mode,
      });
    } catch (err) {
      console.error('Failed to fetch session intent state:', err);
    }
  },

  setSessionIntentDomain: async (sessionId, domainId) => {
    try {
      const state: SessionIntentState = await api.setSessionIntentDomain(sessionId, domainId);
      set({
        intentDomainId: state.domain_id,
        intentDomainName: state.domain_name,
        intentDomainMode: state.mode,
      });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  requestIntentDomainFocus: () =>
    set((state: any) => ({ intentDomainFocusNonce: state.intentDomainFocusNonce + 1 })),

  // ── 会话日志 ──

  beginTurn: () => {
    const turnId =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID()
        : `turn-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    set({ activeTurnId: turnId, liveTurnLog: { turnId, entries: [] } });
    return turnId;
  },

  appendLiveLog: (payload) => {
    // 跨会话事件直接丢弃：抽屉只看当前会话。
    if (payload.session_id !== get().currentSession?.id) return;
    set((state: any) => {
      const live = state.liveTurnLog;
      const entries =
        live && live.turnId === payload.turn_id
          ? [...live.entries, payload.entry]
          : [payload.entry];
      return { liveTurnLog: { turnId: payload.turn_id, entries } };
    });
  },

  clearLiveLog: () => set({ liveTurnLog: null }),

  fetchSessionLogs: async () => {
    const sessionId = get().currentSession?.id;
    if (!sessionId) return;
    try {
      const logs = await api.getSessionTurnLogs(sessionId);
      set({ sessionLogs: logs });
    } catch (err) {
      console.error('Failed to fetch session turn logs:', err);
    }
  },

  openSessionLog: () => {
    set({ sessionLogOpen: true });
    void get().fetchSessionLogs();
  },

  closeSessionLog: () => set({ sessionLogOpen: false }),

  // ── 子代理会话 ──

  fetchChildSessions: async (parentId) => {
    const id = parentId ?? get().currentSession?.id;
    if (!id) return;
    try {
      const childSessions = await api.listChildSessions(id);
      // 会话已切换：丢弃过期结果，避免把别的父会话子列表写进当前视图。
      if (get().currentSession?.id !== id) return;
      set({ childSessions });
    } catch (err) {
      console.error('Failed to fetch child sessions:', err);
    }
  },

  fetchChildMessages: async (childId) => {
    try {
      const messages = await api.getMessages(childId);
      set((state: Pick<SessionSlice, 'childMessagesBySession'>) => ({
        childMessagesBySession: { ...state.childMessagesBySession, [childId]: messages },
      }));
    } catch (err) {
      console.error('Failed to fetch child session messages:', err);
    }
  },

  cancelChildSession: async (childId) => {
    try {
      await cancelSubagent(childId);
      await get().fetchChildSessions();
      if (get().childMessagesBySession[childId]) {
        await get().fetchChildMessages(childId);
      }
    } catch (err) {
      console.error('Failed to cancel child session:', err);
    }
  },

  setPanelWidth: (width) => {
    const panelWidth = Math.min(900, Math.max(360, Math.round(width)));
    set({ panelWidth });
    try {
      localStorage.setItem('session-log-panel-width', String(panelWidth));
    } catch {
      // 本地存储不可用时仍保留当前会话内宽度。
    }
  },

  appendLlmTrace: (payload) => {
    if (payload.session_id !== get().currentSession?.id) return;
    set((state: any) => {
      const current = state.llmTracesByTurn[payload.turn_id] ?? [];
      if (current.some((trace: LlmTraceSummary) => trace.seq === payload.trace.seq)) return {};
      return {
        llmTracesByTurn: {
          ...state.llmTracesByTurn,
          [payload.turn_id]: [...current, payload.trace].sort(
            (left: LlmTraceSummary, right: LlmTraceSummary) => left.seq - right.seq,
          ),
        },
      };
    });
  },

  fetchLlmTraces: async (turnId) => {
    try {
      const traces = await api.getSessionLlmTraces(turnId);
      set((state: any) => ({
        llmTracesByTurn: {
          ...state.llmTracesByTurn,
          [turnId]: traces,
        },
      }));
    } catch (err) {
      console.error('Failed to fetch LLM traces:', err);
    }
  },

  // ── Execution Actions ──

  setSessionMode: (mode) => set({ sessionMode: mode }),

  addExecutionLog: (entry) => {
    // Add execution log as a visible message in the chat
    const sessionId = get().currentSession?.id;
    if (!sessionId) return;
    const logMsg: Message = {
      id: `exec-log-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      session_id: sessionId,
      role: 'tool',
      content: `[${entry.step}] ${entry.message}`,
      created_at: entry.timestamp,
    };
    set((state: SessionSlice) => ({
      executionLogs: [...state.executionLogs, entry].slice(-200),
      messages: [...state.messages, logMsg],
    }));
  },

  updateSessionWorkspace: async (id, workspacePath) => {
    const state: SessionSlice = get();
    const session = state.sessions.find((s) => s.id === id);
    if (!session) return;
    let config: Record<string, unknown> = {};
    const rawConfig = session.config;
    if (rawConfig) {
      try {
        config = JSON.parse(rawConfig);
      } catch {
        config = {};
      }
    }
    if (workspacePath) {
      config.workspace_path = workspacePath;
    } else {
      delete config.workspace_path;
    }
    await get().updateSessionConfig(id, config);
  },

  clearExecutionLogs: () => set({ executionLogs: [] }),

  // ── Tools (merged from toolSlice) ──

  fetchTools: async () => {
    try {
      const tools = await api.listTools();
      set({ tools });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  toggleTool: async (name, enabled) => {
    try {
      await api.toggleTool(name, enabled);
      set((state: any) => ({
        tools: state.tools.map((t: any) => (t.name === name ? { ...t, enabled } : t)),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  // ── System prompts (merged from promptSlice) ──

  fetchSystemPrompts: async () => {
    try {
      const prompts = await api.listSystemPrompts();
      set({ systemPrompts: prompts });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  createSystemPrompt: async (name, content, isDefault) => {
    try {
      const prompt = await api.createSystemPrompt(name, content, isDefault);
      set((state: any) => ({
        systemPrompts: [prompt, ...state.systemPrompts],
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  deleteSystemPrompt: async (id) => {
    try {
      await api.deleteSystemPrompt(id);
      set((state: any) => ({
        systemPrompts: state.systemPrompts.filter((p: any) => p.id !== id),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  setDefaultSystemPrompt: async (id) => {
    try {
      await api.setDefaultSystemPrompt(id);
      set((state: any) => ({
        systemPrompts: state.systemPrompts.map((p: any) => ({
          ...p,
          is_default: p.id === id,
        })),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },
});
