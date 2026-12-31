import type { StateCreator } from 'zustand';
import type { AppState } from './index';
import type {
  Session,
  Message,
  SessionMode,
  ExecutionLogEntry,
  ToolInfo,
  SystemPrompt,
  TaskMode,
  TaskState,
  LlmTraceEvent,
  LlmTraceSummary,
  SessionLogEvent,
  TurnLogEntry,
  TurnLogSummary,
} from '../types';
import { cancelSubagent } from '../api/agents';
import * as api from '../api/tauri';
import { parseTaskState } from '../types';

export interface SessionSlice {
  sessions: Session[];
  currentSession: Session | null;
  messages: Message[];

  sessionMode: SessionMode;
  executionLogs: ExecutionLogEntry[];

  clarifyPrompt: { question: string; round: number; max_rounds: number } | null;

  activeTurnId: string | null;
  liveTurnLog: { turnId: string; entries: TurnLogEntry[] } | null;
  sessionLogs: TurnLogSummary[];
  sessionLogOpen: boolean;
  llmTracesByTurn: Record<string, LlmTraceSummary[]>;
  panelWidth: number;

  childSessions: Session[];
  childMessagesBySession: Record<string, Message[]>;
  fetchChildSessions: (parentId?: string) => Promise<void>;
  fetchChildMessages: (childId: string) => Promise<void>;
  cancelChildSession: (childId: string) => Promise<void>;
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
  refreshMessages: () => Promise<void>;
  createSession: (
    title: string,
    modelId: string,
    systemPrompt?: string,
    personaId?: string,
    projectId?: string,
    provider?: string,
    anchorBranch?: string,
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
  updateSessionMcpBindings: (id: string, servers: string[]) => Promise<boolean>;
  setTaskMode: (id: string, mode: TaskMode) => Promise<void>;
  setTaskState: (taskState: TaskState | null) => void;

  setSessionMode: (mode: SessionMode) => void;
  addExecutionLog: (entry: ExecutionLogEntry) => void;
  clearExecutionLogs: () => void;

  tools: ToolInfo[];
  fetchTools: () => Promise<void>;
  toggleTool: (name: string, enabled: boolean) => Promise<void>;

  systemPrompts: SystemPrompt[];
  fetchSystemPrompts: () => Promise<void>;
  createSystemPrompt: (name: string, content: string, isDefault: boolean) => Promise<void>;
  deleteSystemPrompt: (id: string) => Promise<void>;
  setDefaultSystemPrompt: (id: string) => Promise<void>;
}

export const createSessionSlice: StateCreator<AppState, [], [], SessionSlice> = (set, get) => {
  let selectSeq = 0;
  return {
    sessions: [],
    currentSession: null,
    messages: [],
    tools: [],
    systemPrompts: [],
    sessionMode: 'chat',
    executionLogs: [],
    taskState: null,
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

    createSession: async (title, modelId, systemPrompt, personaId, projectId, provider, anchorBranch) => {
      get().setLoading(true);
      try {
        const conv = await api.createSession(
          title,
          modelId,
          systemPrompt,
          personaId,
          projectId,
          provider,
          anchorBranch,
        );

        set((state) => ({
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
        throw err;
      }
    },

    selectSession: async (id) => {
      const requestId = ++selectSeq;
      const isStale = () => requestId !== selectSeq;
      const isNotCurrent = () => isStale() || get().currentSession?.id !== id;
      get().setLoading(true);
      try {
        const conv = await api.getSession(id);
        if (isStale()) return;
        if (conv) {
          const messages = await api.getMessages(id);
          if (isStale()) return;
          const ctxJson = await api.getRequestContext(id);
          if (isStale()) return;
          if (ctxJson) {
            try {
              get().setSessionMessages(JSON.parse(ctxJson));
            } catch (err) {
              console.error('Failed to parse session messages:', err);
            }
          }
          if (isStale()) return;
          set({
            currentSession: conv,
            messages,
            clarifyPrompt: null,
            childSessions: [],
            childMessagesBySession: {},
            loading: false,
            isStreaming: false,
            streamingContent: '',
            activeToolCalls: [],
            currentPhase: null,
          });
          void get().fetchChildSessions(id);
          try {
            const record = await api.getSessionTaskState(id);
            if (isNotCurrent()) return;
            const task = record ? parseTaskState(record.payload) : null;
            set({ taskState: task });
          } catch (err) {
            if (isNotCurrent()) return;
            console.error('Failed to fetch session task state:', err);
            set({ taskState: null });
          }
          try {
            const pending = await api.getPendingClarification(id);
            if (isNotCurrent()) return;
            set({
              clarifyPrompt: pending
                ? {
                    question: pending.question,
                    round: pending.round,
                    max_rounds: pending.max_rounds,
                  }
                : null,
            });
          } catch (err) {
            if (isNotCurrent()) return;
            console.error('Failed to fetch pending clarification:', err);
            set({ clarifyPrompt: null });
          }
        }
      } catch (err) {
        if (isStale()) return;
        set({ error: String(err), loading: false });
      }
    },

    deleteSession: async (id, force = false) => {
      get().setLoading(true);
      try {
        await api.deleteSession(id, force);
        const isCurrent = get().currentSession?.id === id;
        set((state) => ({
          sessions: state.sessions.filter((c: Session) => c.id !== id),
          currentSession: isCurrent ? null : state.currentSession,
          messages: isCurrent ? [] : state.messages,
          loading: false,
        }));
        if (isCurrent) {
          get().newChat();
        }
      } catch (err) {
        set({ error: String(err), loading: false });
      }
    },

    updateSessionTitle: async (id, title) => {
      try {
        await api.updateSessionTitle(id, title);
        set((state) => ({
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
        set((state) => ({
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
      selectSeq += 1;
      set({
        currentSession: null,
        messages: [],
        taskState: null,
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

      set((state) => ({
        messages: [...state.messages, userMessage],
        loading: true,
        error: null,
      }));

      try {
        const assistantMsg = await api.sendMessage(currentSession.id, content);
        set((state) => ({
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
        set((state) => ({
          sessions: state.sessions.map((s) => (s.id === id ? { ...s, config: configStr } : s)),
          currentSession:
            state.currentSession?.id === id
              ? { ...state.currentSession, config: configStr }
              : state.currentSession,
        }));
      } catch (err) {
        console.error('Failed to update session config:', err);
      }
    },

    updateSessionMcpBindings: async (id, servers) => {
      try {
        const normalized = await api.updateConversationMcp(id, servers);
        set((state) => ({
          sessions: state.sessions.map((s) =>
            s.id === id ? { ...s, linked_mcp_servers: normalized } : s,
          ),
          currentSession:
            state.currentSession?.id === id
              ? { ...state.currentSession, linked_mcp_servers: normalized }
              : state.currentSession,
        }));
        return true;
      } catch (err) {
        set({ error: String(err) });
        return false;
      }
    },

    setTaskMode: async (id, mode) => {
      try {
        await api.updateSessionTaskMode(id, mode);
        set((state) => {
          const isCurrent = state.currentSession?.id === id;
          return {
            sessions: state.sessions.map((s) => (s.id === id ? { ...s, task_mode: mode } : s)),
            currentSession:
              state.currentSession?.id === id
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

    beginTurn: () => {
      const turnId =
        typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
          ? crypto.randomUUID()
          : `turn-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
      set({ activeTurnId: turnId, liveTurnLog: { turnId, entries: [] } });
      return turnId;
    },

    appendLiveLog: (payload) => {
      if (payload.session_id !== get().currentSession?.id) return;
      set((state) => {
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

    fetchChildSessions: async (parentId) => {
      const id = parentId ?? get().currentSession?.id;
      if (!id) return;
      try {
        const childSessions = await api.listChildSessions(id);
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
      } catch {}
    },

    appendLlmTrace: (payload) => {
      if (payload.session_id !== get().currentSession?.id) return;
      set((state) => {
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
        set((state) => ({
          llmTracesByTurn: {
            ...state.llmTracesByTurn,
            [turnId]: traces,
          },
        }));
      } catch (err) {
        console.error('Failed to fetch LLM traces:', err);
      }
    },

    setSessionMode: (mode) => set({ sessionMode: mode }),

    addExecutionLog: (entry) => {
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
        set((state) => ({
          tools: state.tools.map((t) => (t.name === name ? { ...t, enabled } : t)),
        }));
      } catch (err) {
        set({ error: String(err) });
      }
    },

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
        set((state) => ({
          systemPrompts: [prompt, ...state.systemPrompts],
        }));
      } catch (err) {
        set({ error: String(err) });
      }
    },

    deleteSystemPrompt: async (id) => {
      try {
        await api.deleteSystemPrompt(id);
        set((state) => ({
          systemPrompts: state.systemPrompts.filter((p) => p.id !== id),
        }));
      } catch (err) {
        set({ error: String(err) });
      }
    },

    setDefaultSystemPrompt: async (id) => {
      try {
        await api.setDefaultSystemPrompt(id);
        set((state) => ({
          systemPrompts: state.systemPrompts.map((p) => ({
            ...p,
            is_default: p.id === id,
          })),
        }));
      } catch (err) {
        set({ error: String(err) });
      }
    },
  };
};
