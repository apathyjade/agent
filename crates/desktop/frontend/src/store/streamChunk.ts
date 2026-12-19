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
  // 来源会话 id：优先分片自带的 session_id，缺失时回退到发送时闭包会话。
  const sourceId = chunk.session_id || currentSession.id;
  // 异会话分片（如子代理流）整体忽略，避免污染当前会话状态。
  if (currentSession.id && sourceId !== currentSession.id) return;
  // 发送后已切走：丢弃旧会话实时分片，不得写入新会话可见状态或触发其刷新。
  if (get().currentSession?.id !== sourceId) return;
  if (chunk.content) {
    set((state) => ({
      streamingContent: state.streamingContent + chunk.content,
    }));
  }
  if (chunk.tool_calls) {
    // 工具调用到达前先把已流出的正文落为助手消息，保证「正文 → 工具 → 正文」顺序。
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
    // Refresh summaries after stream completes
    get().fetchSummaries(currentSession.id);
  }
}
