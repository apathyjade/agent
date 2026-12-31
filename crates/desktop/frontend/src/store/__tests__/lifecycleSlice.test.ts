import { beforeEach, describe, expect, it, vi } from 'vitest';

const rpcMock = vi.fn();

vi.mock('../../api/rpc', () => ({
  rpc: (...args: unknown[]) => rpcMock(...args),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}));

import { useStore } from '../index';
import type { Session } from '../../types';

const NOW = '2026-01-01T00:00:00Z';

const activeSession: Session = {
  id: 'a1',
  title: '活跃会话',
  model_id: 'm',
  created_at: NOW,
  updated_at: NOW,
  archived: false,
};

const archivedSession: Session = {
  id: 'z1',
  title: '已归档会话',
  model_id: 'm',
  created_at: NOW,
  updated_at: NOW,
  archived: true,
};

describe('lifecycleSlice', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      sessions: [activeSession],
      archivedSessions: [],
      currentSession: null,
      activeProjectId: null,
    });
  });

  it('fetchArchivedSessions loads archived sessions from rpc', async () => {
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'session.list_archived_sessions') {
        return [archivedSession];
      }
      return null;
    });

    await useStore.getState().fetchArchivedSessions();

    expect(rpcMock).toHaveBeenCalledWith('session.list_archived_sessions', {});
    expect(useStore.getState().archivedSessions).toEqual([archivedSession]);
  });

  it('unarchiveSession restores session and updates local lists', async () => {
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'session.unarchive_session') {
        return null;
      }
      return null;
    });
    useStore.setState({
      sessions: [activeSession, archivedSession],
      archivedSessions: [archivedSession],
    });

    await useStore.getState().unarchiveSession('z1');

    expect(rpcMock).toHaveBeenCalledWith('session.unarchive_session', { id: 'z1' });
    expect(useStore.getState().archivedSessions).toEqual([]);
    expect(useStore.getState().sessions.find((s) => s.id === 'z1')?.archived).toBe(false);
  });

  it('forceGenerateSummary calls lifecycle rpc with session id', async () => {
    const summary = {
      id: 'sum1',
      session_id: 'a1',
      message_start_id: 'm1',
      message_end_id: 'm2',
      summary: 'short',
      key_points: null,
      original_token_count: 10,
      summary_token_count: 2,
      model_used: 'm',
      created_at: NOW,
    };
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'lifecycle.force_generate_summary') {
        return summary;
      }
      return null;
    });

    await useStore.getState().forceGenerateSummary('a1');

    expect(rpcMock).toHaveBeenCalledWith('lifecycle.force_generate_summary', {
      session_id: 'a1',
    });
  });
});
