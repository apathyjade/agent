import type { StoreApi } from 'zustand';
import type { Message, Session, StreamChunk } from '../types';
import type { AppState } from './index';

export function applyStreamChunk(
  set: StoreApi<AppState>['setState'],
  get: StoreApi<AppState>['getState'],
  chunk: StreamChunk,
  currentSession: Pick<Session, 'id'>,
): void {
  const sourceId = chunk.session_id || currentSession.id;
  if (currentSession.id && sourceId !== currentSession.id) return;
  if (get().currentSession?.id !== sourceId) return;
  if (chunk.content) {
    set((state) => ({
      streamingContent: state.streamingContent + chunk.content,
    }));
  }
  if (chunk.tool_calls) {
    const pending = get().streamingContent;
    const flushed: Message | null = pending.trim()
      ? {
          id: `assistant-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
          session_id: currentSession.id,
          role: 'assistant',
          content: pending,
          created_at: new Date().toISOString(),
        }
      : null;
    if (flushed) {
      set({ streamingContent: '' });
    }

    set((state) => {
      const byId = new Map(state.activeToolCalls.map((tc) => [tc.id, tc]));
      for (const tc of chunk.tool_calls ?? []) {
        byId.set(tc.id, tc);
      }
      return { activeToolCalls: Array.from(byId.values()) };
    });

    const finished = chunk.tool_calls.filter(
      (tc) => tc.status === 'completed' || tc.status === 'failed',
    );
    if (flushed || finished.length > 0) {
      set((state) => {
        const existing = new Set(state.messages.map((m) => m.id));
        const rows = finished
          .filter((tc) => !existing.has(`tool-${tc.id}`))
          .map((tc) => ({
            id: `tool-${tc.id}`,
            session_id: currentSession.id,
            role: 'tool' as const,
            content: JSON.stringify({
              name: tc.name,
              args: tc.arguments ? JSON.stringify(tc.arguments) : '',
              result: tc.result || '',
              status: tc.status,
            }),
            created_at: new Date().toISOString(),
          }));
        const additions = [...(flushed ? [flushed] : []), ...rows];
        return additions.length > 0 ? { messages: [...state.messages, ...additions] } : {};
      });
    }
  }
  if (chunk.phase !== undefined) {
    set({ currentPhase: chunk.phase ?? null });
  }
  if (chunk.done) {
    const state = get();
    if (state.streamingContent) {
      const assistantMsg: Message = {
        id: Date.now().toString(),
        session_id: currentSession.id,
        role: 'assistant',
        content: state.streamingContent,
        created_at: new Date().toISOString(),
      };
      set((current) => ({
        messages: [...current.messages, assistantMsg],
      }));
    }
    set({
      loading: false,
      isStreaming: false,
      streamingContent: '',
      activeToolCalls: [],
      currentPhase: null,
    });
    get().fetchSummaries(currentSession.id);
  }
}
