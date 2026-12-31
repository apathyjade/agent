import { create } from 'zustand';
import type { StreamChunk, Message, PersonaInfo, ConversationSummary, TaskMode } from '../types';
import * as api from '../api/tauri';
import { applyStreamChunk } from './streamChunk';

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
import { type GitSlice, createGitSlice } from './gitSlice';
import { type PromptSlice, createPromptSlice } from './promptSlice';
import { type ShellProcessSlice, createShellProcessSlice } from './shellProcessSlice';
import { type ApprovalSlice, createApprovalSlice } from './approvalSlice';
import { type ProjectSlice, createProjectSlice } from './projectSlice';

export type { Toast } from './uiSlice';

export interface StreamSlice {
  sendMessageStream: (
    content: string,
    toolsEnabled?: boolean,
    activePersonaId?: string,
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
  GitSlice &
  PromptSlice &
  ShellProcessSlice &
  ApprovalSlice &
  ProjectSlice &
  StreamSlice & {
    summaries: ConversationSummary[];
    fetchSummaries: (sessionId: string) => Promise<void>;
    activePersonaId: string | null;
    activePersonaInfo: PersonaInfo | null;
    setActivePersona: (info: PersonaInfo | null) => void;
    pendingProjectId: string | null;
    setPendingProjectId: (id: string | null) => void;
    pendingTaskMode: TaskMode;
    setPendingTaskMode: (mode: TaskMode) => void;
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
  ...createGitSlice(set, get, store),
  ...createPromptSlice(set, get, store),
  ...createShellProcessSlice(set, get, store),
  ...createApprovalSlice(set, get, store),
  ...createProjectSlice(set, get, store),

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

  pendingTaskMode: 'auto',
  setPendingTaskMode: (mode: TaskMode) => {
    set({ pendingTaskMode: mode });
  },

  sendMessageStream: async (content: string, toolsEnabled?: boolean, activePersonaId?: string) => {
    const { currentSession } = get();
    if (!currentSession) return;
    const sendSessionId = currentSession.id;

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
      clarifyPrompt: null,
    });

    try {
      await api.sendMessageStream(
        sendSessionId,
        content,
        (chunk: StreamChunk) => applyStreamChunk(set, get, chunk, { id: sendSessionId }),
        toolsEnabled,
        activePersonaId,
        turnId,
      );

      if (get().currentSession?.id === sendSessionId) {
        set({ activeTurnId: null, liveTurnLog: null });
      }
    } catch (err) {
      if (get().currentSession?.id === sendSessionId) {
        set({
          error: String(err),
          loading: false,
          isStreaming: false,
          activeTurnId: null,
          liveTurnLog: null,
        });
      }
    }
  },
}));
