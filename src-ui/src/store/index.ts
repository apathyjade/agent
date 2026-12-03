import { create } from 'zustand';
import type { StreamChunk, Message, PersonaInfo, SessionSummary } from '../types';
import * as api from '../api/tauri';

import { type UISlice, createUISlice } from './uiSlice';
import { type SessionSlice, createSessionSlice } from './sessionSlice';
import { type ModelSlice, createModelSlice } from './modelSlice';
import { type SkillSlice, createSkillSlice } from './skillSlice';
import { type McpSlice, createMcpSlice } from './mcpSlice';
import { type MemorySlice, createMemorySlice } from './memorySlice';
import { type PersonaSlice, createPersonaSlice } from './personaSlice';
import { type RuntimeSlice, createRuntimeSlice } from './runtimeSlice';
import { type WorkflowSlice, createWorkflowSlice } from './workflowSlice';
import { type LifecycleSlice, createLifecycleSlice } from './lifecycleSlice';

export type { Toast } from './uiSlice';

// Cross-slice method for streaming (spans messages + UI state)
export interface StreamSlice {
  sendMessageStream: (
    content: string,
    toolsEnabled?: boolean,
    activePersonaId?: string,
    planId?: string,
  ) => Promise<void>;
}

export type AppState = UISlice &
  SessionSlice &
  ModelSlice &
  SkillSlice &
  McpSlice &
  MemorySlice &
  PersonaSlice &
  RuntimeSlice &
  WorkflowSlice &
  LifecycleSlice &
  StreamSlice & {
    summaries: SessionSummary[];
    fetchSummaries: (sessionId: string) => Promise<void>;
    activePersonaId: string | null;
    activePersonaInfo: PersonaInfo | null;
    setActivePersona: (info: PersonaInfo | null) => void;
    pendingProjectId: string | null;
    setPendingProjectId: (id: string | null) => void;
  };

export const useStore = create<AppState>()((set, get, store) => ({
  ...createUISlice(set, get, store),
  ...createSessionSlice(set, get, store),
  ...createModelSlice(set, get, store),
  ...createSkillSlice(set, get, store),
  ...createMcpSlice(set, get, store),
  ...createMemorySlice(set, get, store),
  ...createPersonaSlice(set, get, store),
  ...createRuntimeSlice(set, get, store),
  ...createWorkflowSlice(set, get, store),
  ...createLifecycleSlice(set, get, store),

  summaries: [],

  fetchSummaries: async (sessionId: string) => {
    try {
      const summaries = await api.getSessionSummaries(sessionId);
      set({ summaries });
    } catch (err) {
      console.error('Failed to fetch summaries:', err);
    }
  },

  activePersonaId: null,
  activePersonaInfo: null,
  setActivePersona: (info: PersonaInfo | null) => {
    set({
      activePersonaId: info?.id ?? null,
      activePersonaInfo: info,
    });
  },

  pendingProjectId: null,
  setPendingProjectId: (id: string | null) => {
    set({ pendingProjectId: id });
  },

  // sendMessageStream spans both conversation and UI state
  sendMessageStream: async (
    content: string,
    toolsEnabled?: boolean,
    activePersonaId?: string,
    planId?: string,
  ) => {
    const { currentSession } = get();
    if (!currentSession) return;

    const turnId = get().activeTurnId ?? get().beginTurn();

    const userMessage: Message = {
      id: Date.now().toString(),
      session_id: currentSession.id,
      role: 'user',
      content,
      created_at: new Date().toISOString(),
    };

    set({
      messages: [...get().messages, userMessage],
      loading: true,
      error: null,
      isStreaming: true,
      streamingContent: '',
      activeToolCalls: [],
      currentTurnIntent: null,
      // 普通聊天开启新一轮时清掉上一条已结束的计划展示；确认的计划保留。
      ...(planId
        ? {}
        : { activePlan: null, executionStatus: { type: 'idle' as const }, planProgress: null }),
    });

    try {
      await api.sendMessageStream(
        currentSession.id,
        content,
        (chunk: StreamChunk) => {
          if (chunk.content) {
            set((state) => ({
              streamingContent: state.streamingContent + chunk.content,
            }));
          }
          if (chunk.tool_calls) {
            // 并行调用按 id 合并：后到的结果不能把同轮其它调用从列表里挤掉。
            set((state) => {
              const byId = new Map(state.activeToolCalls.map((tc) => [tc.id, tc]));
              for (const tc of chunk.tool_calls ?? []) {
                byId.set(tc.id, tc);
              }
              return { activeToolCalls: Array.from(byId.values()) };
            });

            // Persist completed/failed tool calls as visible messages in the flow
            const { currentSession } = get();
            const finished = chunk.tool_calls.filter(
              (tc) => tc.status === 'completed' || tc.status === 'failed',
            );
            if (finished.length > 0) {
              set((state) => {
                const existing = new Set(state.messages.map((m) => m.id));
                const rows = finished
                  .filter((tc) => !existing.has(`tool-${tc.id}`))
                  .map((tc) => ({
                    id: `tool-${tc.id}`,
                    session_id: currentSession?.id || '',
                    role: 'tool' as const,
                    content: JSON.stringify({
                      name: tc.name,
                      args: tc.arguments ? JSON.stringify(tc.arguments) : '',
                      result: tc.result || '',
                      status: tc.status,
                    }),
                    created_at: new Date().toISOString(),
                  }));
                return rows.length > 0 ? { messages: [...state.messages, ...rows] } : {};
              });
            }
          }
          if (chunk.phase !== undefined) {
            set({ currentPhase: chunk.phase ?? null });
          }
          if (chunk.done) {
            const s = get();
            if (s.streamingContent) {
              const assistantMsg: Message = {
                id: Date.now().toString(),
                session_id: currentSession.id,
                role: 'assistant',
                content: s.streamingContent,
                created_at: new Date().toISOString(),
              };
              set((state) => ({
                messages: [...state.messages, assistantMsg],
              }));
            }
            set({
              loading: false,
              isStreaming: false,
              streamingContent: '',
              activeToolCalls: [],
              currentPhase: null,
            });
            // Refresh summaries after stream completes
            get().fetchSummaries(currentSession.id);
          }
        },
        toolsEnabled,
        activePersonaId,
        planId,
        turnId,
      );
      // 回合结束：实时区收起，事件侧（session_log_done）负责刷新历史列表。
      set({ activeTurnId: null, liveTurnLog: null });
    } catch (err) {
      set({
        error: String(err),
        loading: false,
        isStreaming: false,
        activeTurnId: null,
        liveTurnLog: null,
      });
    }
  },
}));
