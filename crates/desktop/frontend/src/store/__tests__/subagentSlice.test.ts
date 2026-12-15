import { beforeEach, describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';

vi.mock('../../api/tauri', () => ({
  listChildSessions: vi.fn(),
  getMessages: vi.fn(),
}));
vi.mock('../../api/agents', () => ({
  cancelSubagent: vi.fn(),
}));

import * as api from '../../api/tauri';
import { cancelSubagent } from '../../api/agents';
import { createSessionSlice } from '../sessionSlice';
import type { SessionSlice } from '../sessionSlice';

const apiMock = vi.mocked(api);
const cancelMock = vi.mocked(cancelSubagent);

function testStore() {
  return create<SessionSlice>((...args) => ({
    ...createSessionSlice(...(args as Parameters<typeof createSessionSlice>)),
  }));
}

function child(id: string, overrides: Record<string, unknown> = {}) {
  return {
    id,
    title: id,
    model_id: 'm',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    parent_session_id: 'parent-1',
    kind: 'subagent',
    running: true,
    ...overrides,
  };
}

describe('sessionSlice 子代理会话', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('打开抽屉时拉取当前父会话的子会话', async () => {
    apiMock.listChildSessions.mockResolvedValue([child('c1')]);
    const store = testStore();
    store.setState({
      currentSession: {
        id: 'parent-1',
        title: '父会话',
        model_id: 'm',
        created_at: '',
        updated_at: '',
      },
    });

    store.getState().openSubagentPanel();

    expect(store.getState().subagentPanelOpen).toBe(true);
    await vi.waitFor(() => expect(store.getState().childSessions).toHaveLength(1));
    expect(apiMock.listChildSessions).toHaveBeenCalledWith('parent-1');
  });

  it('选择子会话时只读加载其消息且不切换当前会话', async () => {
    apiMock.getMessages.mockResolvedValue([
      {
        id: 'm1',
        session_id: 'c1',
        role: 'assistant',
        content: '子代理回复',
        created_at: '2026-01-01T00:00:00Z',
      },
    ]);
    const store = testStore();
    store.setState({
      currentSession: {
        id: 'parent-1',
        title: '父会话',
        model_id: 'm',
        created_at: '',
        updated_at: '',
      },
    });

    await store.getState().selectChildSession('c1');

    expect(apiMock.getMessages).toHaveBeenCalledWith('c1');
    expect(store.getState().selectedChildSessionId).toBe('c1');
    expect(store.getState().childMessages[0].content).toBe('子代理回复');
    expect(store.getState().currentSession?.id).toBe('parent-1');
  });

  it('取消子会话后刷新列表', async () => {
    apiMock.listChildSessions.mockResolvedValue([child('c1', { running: false })]);
    cancelMock.mockResolvedValue({ cancelled: true });
    const store = testStore();
    store.setState({
      currentSession: {
        id: 'parent-1',
        title: '父会话',
        model_id: 'm',
        created_at: '',
        updated_at: '',
      },
      childSessions: [child('c1')],
    });

    await store.getState().cancelChildSession('c1');

    expect(cancelMock).toHaveBeenCalledWith('c1');
    expect(apiMock.listChildSessions).toHaveBeenCalledWith('parent-1');
    expect(store.getState().childSessions[0].running).toBe(false);
  });

  it('关闭抽屉清空选中与消息', () => {
    const store = testStore();
    store.setState({
      subagentPanelOpen: true,
      selectedChildSessionId: 'c1',
      childMessages: [
        {
          id: 'm1',
          session_id: 'c1',
          role: 'assistant',
          content: 'x',
          created_at: '',
        },
      ],
    });

    store.getState().closeSubagentPanel();

    expect(store.getState().subagentPanelOpen).toBe(false);
    expect(store.getState().selectedChildSessionId).toBeNull();
    expect(store.getState().childMessages).toEqual([]);
  });
});
