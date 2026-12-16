import { create } from 'zustand';
import type { StreamChunk, Message, PersonaInfo, SessionSummary, TaskMode } from '../types';
import { listen } from '@tauri-apps/api/event';
import type { TurnIntentEvent } from '../api/intent';
import { buildPlanConfirmIntents } from '../api/plan';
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

export type { Toast } from './uiSlice';

// Cross-slice method for streaming (spans messages + UI state)
export interface StreamSlice {
  sendMessageStream: (
    content: string,
    toolsEnabled?: boolean,
    activePersonaId?: string,
    planId?: string,
    skipUserMessage?: boolean,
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
  StreamSlice & {
    summaries: SessionSummary[];
    fetchSummaries: (sessionId: string) => Promise<void>;
    activePersonaId: string | null;
    activePersonaInfo: PersonaInfo | null;
    setActivePersona: (info: PersonaInfo | null) => void;
    pendingProjectId: string | null;
    setPendingProjectId: (id: string | null) => void;
    /** 欢迎页（无会话）选中的任务模式，建会话时生效。 */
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

  // sendMessageStream spans both conversation and UI state
  sendMessageStream: async (
    content: string,
    toolsEnabled?: boolean,
    activePersonaId?: string,
    planId?: string,
    skipUserMessage?: boolean,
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
      // 拆解阶段已落库并显示过这条消息时不再重复追加。
      ...(skipUserMessage ? { messages: get().messages } : { messages: [...get().messages, userMessage] }),
      loading: true,
      error: null,
      isStreaming: true,
      streamingContent: '',
      activeToolCalls: [],
      currentTurnIntent: null,
      currentTurnOutcome: null,
      clarifyPrompt: null,
      // 普通聊天开启新一轮时清掉上一条已结束的计划展示；确认的计划保留。
      ...(planId
        ? {}
        : { activePlan: null, executionStatus: { type: 'idle' as const }, planProgress: null }),
    });

    // 本回合的意图路由结局；仅在当前会话的事件时记录。
    let outcome: TurnIntentEvent | null = null;
    // 用函数读取，避免 TS 把闭包里的赋值判成「始终为 null」。
    const readOutcome = (): TurnIntentEvent | null => outcome;
    const unlistenIntent = await listen<TurnIntentEvent>('turn_intent', (event) => {
      if (event.payload.session_id !== currentSession.id) return;
      outcome = event.payload;
    });

    try {
      await api.sendMessageStream(
        currentSession.id,
        content,
        (chunk: StreamChunk) => applyStreamChunk(set, get, chunk, currentSession),
        toolsEnabled,
        activePersonaId,
        planId,
        turnId,
      );

      // 回合结束：实时区收起，事件侧（session_log_done）负责刷新历史列表。
      set({ activeTurnId: null, liveTurnLog: null });

      // 仅在成功结束后按路由结局分派 UI。
      const resolved = readOutcome()?.outcome;
      if (resolved?.kind === 'task') {
        let detail: Awaited<ReturnType<typeof api.getPlanDetail>> = null;
        try {
          detail = await api.getPlanDetail(resolved.plan_id);
        } catch (err) {
          console.error('Failed to load plan detail:', err);
        }
        const intents = resolved.intents;
        set({
          currentSession: { ...currentSession, active_plan_id: resolved.plan_id },
          planId: resolved.plan_id,
          planDraftContent: content,
          planPayloadIntents: intents,
          planScope: resolved.scope ?? null,
          planIntents: buildPlanConfirmIntents(detail?.plan ?? null, intents),
          pendingPlan: detail?.plan ?? null,
          planConfirmOpen: true,
          currentTurnOutcome: resolved,
        });
      } else if (resolved?.kind === 'clarify') {
        set({
          currentTurnOutcome: resolved,
          clarifyPrompt: {
            question: resolved.question,
            round: resolved.round,
            max_rounds: resolved.max_rounds,
          },
        });
      } else if (resolved?.kind === 'unavailable') {
        set({
          currentTurnOutcome: resolved,
          error: '意图路由暂时不可用，本条已按普通聊天处理。',
        });
      } else {
        set({ currentTurnOutcome: resolved ?? null });
      }
    } catch (err) {
      set({
        error: String(err),
        loading: false,
        isStreaming: false,
        activeTurnId: null,
        liveTurnLog: null,
      });
    } finally {
      unlistenIntent();
    }
  },
}));
