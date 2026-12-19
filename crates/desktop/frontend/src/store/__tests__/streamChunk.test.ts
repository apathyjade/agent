import { describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';
import { applyStreamChunk } from '../streamChunk';
import type { AppState } from '../index';
import type { Message, Session } from '../../types';

const session: Session = {
  id: 's1',
  title: '会话',
  model_id: 'm',
  created_at: '',
  updated_at: '',
};

function setup(initialMessages: Message[] = []) {
  const store = create<Partial<AppState>>((set, get) => ({
    currentSession: session,
    messages: initialMessages,
    streamingContent: '',
    activeToolCalls: [],
    currentPhase: null,
    loading: true,
    isStreaming: true,
    fetchSummaries: vi.fn(),
    setState: set,
    getState: get,
  }));
  // 用真实 set/get 驱动；把缺省字段补齐为可选访问所需形态。
  return {
    store,
    apply: (chunk: Parameters<typeof applyStreamChunk>[2]) =>
      applyStreamChunk(
        store.setState as never,
        store.getState as never,
        chunk,
        { id: session.id },
      ),
  };
}

describe('applyStreamChunk 正文与工具顺序', () => {
  it('工具调用分片到达前先落已流式正文', () => {
    const { store, apply } = setup();

    apply({ content: '先说明一下', done: false });
    apply({
      content: '',
      done: false,
      tool_calls: [
        {
          id: 't1',
          name: 'calculator',
          status: 'completed',
          result: '42',
        },
      ],
    });

    const messages = store.getState().messages ?? [];
    expect(messages).toHaveLength(2);
    expect(messages[0].role).toBe('assistant');
    expect(messages[0].content).toBe('先说明一下');
    expect(messages[1].role).toBe('tool');
    expect(store.getState().streamingContent).toBe('');
  });

  it('工具之后的新正文在 done 时追加在工具消息之后', () => {
    const { store, apply } = setup();

    apply({ content: '正文A', done: false });
    apply({
      content: '',
      done: false,
      tool_calls: [{ id: 't1', name: 'calculator', status: 'completed', result: '42' }],
    });
    apply({ content: '正文B', done: false });
    apply({ content: '', done: true });

    const roles = (store.getState().messages ?? []).map((m) => m.role);
    expect(roles).toEqual(['assistant', 'tool', 'assistant']);
    expect(store.getState().messages?.[2].content).toBe('正文B');
  });
});

describe('applyStreamChunk 会话过滤', () => {
  it('异会话分片完全不改变 state', () => {
    const { store, apply } = setup();

    apply({
      content: '别的会话',
      done: true,
      phase: 'thinking',
      session_id: 'other',
      tool_calls: [{ id: 't1', name: 'read', status: 'completed', result: 'x' }],
    });

    const state = store.getState();
    expect(state.streamingContent).toBe('');
    expect(state.activeToolCalls).toEqual([]);
    expect(state.messages).toEqual([]);
    expect(state.currentPhase).toBeNull();
    expect(state.isStreaming).toBe(true);
  });

  it('匹配 session_id 的分片正常处理', () => {
    const { store, apply } = setup();

    apply({ content: '正文', done: false, session_id: session.id });

    expect(store.getState().streamingContent).toBe('正文');
  });

  it('缺 session_id 的分片仍正常处理', () => {
    const { store, apply } = setup();

    apply({ content: '正文', done: false, phase: 'tool' });

    expect(store.getState().streamingContent).toBe('正文');
    expect(store.getState().currentPhase).toBe('tool');
  });

  it('流式中切走会话后旧会话分片（含 done）不改写当前会话状态', () => {
    const { store, apply } = setup();
    const bMessage: Message = {
      id: 'b-msg',
      session_id: 's2',
      role: 'assistant',
      content: 'B 已有消息',
      created_at: '',
    };
    // 模拟已切到会话 s2：B 正在展示自己的流式内容。
    store.setState({
      currentSession: { ...session, id: 's2' },
      messages: [bMessage],
      streamingContent: 'B 正文',
      isStreaming: true,
      loading: true,
    });

    apply({ content: '旧会话追加', done: false, phase: 'tool', session_id: 's1' });
    apply({ content: '旧会话结尾', done: true, session_id: 's1' });

    const state = store.getState();
    expect(state.messages).toEqual([bMessage]);
    expect(state.streamingContent).toBe('B 正文');
    expect(state.isStreaming).toBe(true);
    expect(state.loading).toBe(true);
    expect(state.currentPhase).toBeNull();
    expect(state.activeToolCalls).toEqual([]);
    expect(state.fetchSummaries).not.toHaveBeenCalled();
  });
});
