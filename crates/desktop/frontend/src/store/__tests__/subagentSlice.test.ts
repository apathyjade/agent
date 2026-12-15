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

function parentSession() {
  return {
    id: 'parent-1',
    title: '父会话',
    model_id: 'm',
    created_at: '',
    updated_at: '',
  };
}

describe('sessionSlice 子代理会话', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('拉取当前父会话的子会话', async () => {
    apiMock.listChildSessions.mockResolvedValue([child('c1')]);
    const store = testStore();
    store.setState({ currentSession: parentSession() });

    await store.getState().fetchChildSessions();

    expect(store.getState().childSessions).toHaveLength(1);
    expect(apiMock.listChildSessions).toHaveBeenCalledWith('parent-1');
  });

  it('加载子会话消息写入缓存且不切换当前会话', async () => {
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
    store.setState({ currentSession: parentSession() });

    await store.getState().fetchChildMessages('c1');

    expect(apiMock.getMessages).toHaveBeenCalledWith('c1');
    expect(store.getState().childMessagesBySession.c1[0].content).toBe('子代理回复');
    expect(store.getState().currentSession?.id).toBe('parent-1');
  });

  it('取消子会话后刷新列表与已缓存消息', async () => {
    apiMock.listChildSessions.mockResolvedValue([child('c1', { running: false })]);
    apiMock.getMessages.mockResolvedValue([]);
    cancelMock.mockResolvedValue({ cancelled: true });
    const store = testStore();
    store.setState({
      currentSession: parentSession(),
      childSessions: [child('c1')],
      childMessagesBySession: { c1: [] },
    });

    await store.getState().cancelChildSession('c1');

    expect(cancelMock).toHaveBeenCalledWith('c1');
    expect(apiMock.listChildSessions).toHaveBeenCalledWith('parent-1');
    expect(apiMock.getMessages).toHaveBeenCalledWith('c1');
    expect(store.getState().childSessions[0].running).toBe(false);
  });
});
