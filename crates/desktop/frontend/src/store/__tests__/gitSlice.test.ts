import { beforeEach, describe, expect, it, vi } from 'vitest';

const rpcMock = vi.fn();

vi.mock('../../api/rpc', () => ({
  rpc: (...args: unknown[]) => rpcMock(...args),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}));

import { listen } from '@tauri-apps/api/event';
import { useStore } from '../index';
import type { Session } from '../../types';

const NOW = '2026-01-01T00:00:00Z';

const baseSession: Session = {
  id: 's1',
  title: '会话标题',
  model_id: 'm',
  created_at: NOW,
  updated_at: NOW,
  project_id: 'p1',
  branch: 'ai/s1',
  base_branch: 'main',
  base_commit: 'base123',
};

const projectStatus = {
  initialized: true,
  branch: 'main',
  head: 'head123',
  dirty_count: 0,
  has_remote: false,
  ahead: 0,
  behind: 0,
};

const sessionStatus = {
  branch: 'ai/s1',
  base_branch: 'main',
  base_commit: 'base123',
  worktree_path: '/w',
  dirty_files: [],
  unmerged_commits: 0,
  archived: true,
};

function mockRpc(overrides: Record<string, unknown> = {}) {
  rpcMock.mockImplementation(async (method: string) => {
    if (Object.prototype.hasOwnProperty.call(overrides, method)) {
      return overrides[method];
    }
    switch (method) {
      case 'project.git_status':
        return projectStatus;
      case 'session.git_status':
        return sessionStatus;
      case 'session.archive_session':
        return { status: 'nothing_to_merge', target_branch: 'main' };
      case 'session.list_sessions':
        return [baseSession];
      default:
        return null;
    }
  });
}

describe('gitSlice', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.getState().disposeGitListeners?.();
    useStore.setState({
      activeProjectId: 'p1',
      currentSession: baseSession,
      sessions: [baseSession],
      projectGitStatus: null,
      sessionGitStatus: null,
      gitBusy: false,
      gitError: null,
      archiveConflict: null,
      loading: false,
    });
  });

  it('archiveActiveSession 携带 commit_message 并移除活跃会话', async () => {
    mockRpc();

    await useStore.getState().archiveActiveSession('feat: my change');

    expect(rpcMock).toHaveBeenCalledWith('session.archive_session', {
      id: 's1',
      commit_message: 'feat: my change',
    });
    expect(useStore.getState().currentSession).toBeNull();
    expect(useStore.getState().sessions[0].archived).toBe(true);
  });

  it('deleteSession 透传 force 参数', async () => {
    mockRpc();

    await useStore.getState().deleteSession('s1', true);

    expect(rpcMock).toHaveBeenCalledWith('session.delete_session', { id: 's1', force: true });
  });

  it('pushProjectGit 仅在显式调用时触发', async () => {
    mockRpc({ 'project.git_push': 'Everything up-to-date' });

    await useStore.getState().refreshGit();
    await useStore.getState().refreshProjectGitStatus('p1');

    expect(rpcMock.mock.calls.some(([method]) => method === 'project.git_push')).toBe(false);

    await useStore.getState().pushProjectGit();

    expect(rpcMock).toHaveBeenCalledWith('project.git_push', { project_id: 'p1' });
  });

  it('ensureGitListeners 幂等、可清理并可重新注册', async () => {
    const unlisten = vi.fn();
    vi.mocked(listen).mockImplementation(async () => unlisten);
    useStore.getState().disposeGitListeners?.();
    vi.mocked(listen).mockClear();

    const firstCleanup = useStore.getState().ensureGitListeners();
    const secondCleanup = useStore.getState().ensureGitListeners();

    expect(secondCleanup).toBe(firstCleanup);
    expect(listen).toHaveBeenCalledTimes(1);
    expect(listen).toHaveBeenCalledWith('branch_merged', expect.any(Function));

    await new Promise((resolve) => setTimeout(resolve, 0));
    firstCleanup();
    expect(unlisten).toHaveBeenCalledTimes(1);
    firstCleanup();
    expect(unlisten).toHaveBeenCalledTimes(1);

    useStore.getState().ensureGitListeners();
    expect(listen).toHaveBeenCalledTimes(2);
    useStore.getState().disposeGitListeners();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(unlisten).toHaveBeenCalledTimes(2);
  });

  it('loadAnchorBranches 读取锚点列表，失败时保留本地列表', async () => {
    const list = {
      local: [
        {
          name: 'main',
          is_current: true,
          upstream: 'origin/main',
          ahead: 0,
          behind: 0,
          can_fast_forward: false,
        },
      ],
      remote: [{ remote: 'origin', name: 'topic', local_exists: false }],
    };
    mockRpc({ 'project.git_anchor_branches': list });

    const loaded = await useStore.getState().loadAnchorBranches('p1');
    expect(loaded).toEqual(list);
    expect(useStore.getState().anchorBranches).toEqual(list);
    expect(rpcMock).toHaveBeenCalledWith('project.git_anchor_branches', { project_id: 'p1' });

    rpcMock.mockRejectedValueOnce(new Error('boom'));
    await useStore.getState().loadAnchorBranches('p1');
    expect(useStore.getState().anchorBranches).toEqual(list);
    expect(useStore.getState().anchorBranchesError).toContain('boom');
  });

  it('fetchAnchorBranches 先 fetch 再刷新列表', async () => {
    mockRpc({
      'project.git_fetch': '',
      'project.git_anchor_branches': { local: [], remote: [] },
    });

    await useStore.getState().fetchAnchorBranches('p1');

    const methods = rpcMock.mock.calls.map(([method]) => method);
    expect(methods).toContain('project.git_fetch');
    expect(methods).toContain('project.git_anchor_branches');
    expect(rpcMock).toHaveBeenCalledWith('project.git_fetch', { project_id: 'p1' });
  });

  it('createAnchorBranchFromRemote 与 fastForwardAnchorBranch 透传参数并刷新', async () => {
    mockRpc({
      'project.git_branch_create_from_remote': null,
      'project.git_branch_fast_forward': 'abc123',
      'project.git_anchor_branches': { local: [], remote: [] },
    });

    await useStore.getState().createAnchorBranchFromRemote('origin', 'topic', 'p1');
    expect(rpcMock).toHaveBeenCalledWith('project.git_branch_create_from_remote', {
      project_id: 'p1',
      remote: 'origin',
      branch: 'topic',
    });

    const sha = await useStore.getState().fastForwardAnchorBranch('topic', 'p1');
    expect(sha).toBe('abc123');
    expect(rpcMock).toHaveBeenCalledWith('project.git_branch_fast_forward', {
      project_id: 'p1',
      local_branch: 'topic',
    });
  });
});
