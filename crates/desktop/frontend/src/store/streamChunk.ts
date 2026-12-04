import type { StoreApi } from 'zustand';
import type { Message, Session, StreamChunk } from '../types';
import type { AppState } from './index';

/**
 * 处理一个流式分片：追加内容、合并工具调用、落已完成工具消息、更新阶段，
 * 并在 `done` 时把累积内容落为一条 assistant 消息并复位流式状态。
 *
 * 独立成模块是为了让 `sessionSlice`（确认执行计划）与 `index`（普通发送）
 * 共用同一套行为，而不形成 store 内部的循环依赖。
 */
export function applyStreamChunk(
  set: StoreApi<AppState>['setState'],
  get: StoreApi<AppState>['getState'],
  chunk: StreamChunk,
  currentSession: Pick<Session, 'id'>,
): void {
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

    // 已完成/失败的工具调用落为可见消息。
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
        return rows.length > 0 ? { messages: [...state.messages, ...rows] } : {};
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
    // Refresh summaries after stream completes
    get().fetchSummaries(currentSession.id);
  }
}
