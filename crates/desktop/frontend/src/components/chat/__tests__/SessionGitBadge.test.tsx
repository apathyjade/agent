import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';

const rpcMock = vi.fn();

vi.mock('../../../api/rpc', () => ({
  rpc: (...args: unknown[]) => rpcMock(...args),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
}));

import { useStore } from '../../../store';
import { SessionGitBadge } from '../SessionGitBadge';
import type { Session, SessionGitStatus } from '../../../types';

const NOW = '2026-01-01T00:00:00Z';
const SESSION_ID = '12345678-abcd-ef00-0000-000000000001';

const session: Session = {
  id: SESSION_ID,
  title: '会话标题',
  model_id: 'm',
  created_at: NOW,
  updated_at: NOW,
  project_id: 'p1',
  branch: `ai/${SESSION_ID}`,
  base_branch: 'main',
  base_commit: 'base123',
};

const sessionStatus: SessionGitStatus = {
  branch: `ai/${SESSION_ID}`,
  base_branch: 'main',
  base_commit: 'base123',
  worktree_path: '/w',
  dirty_files: [],
  unmerged_commits: 0,
  archived: false,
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

interface RpcOverrides {
  archive?: unknown;
  risk?: unknown;
  gitStatus?: unknown;
}

function mockRpc(overrides: RpcOverrides = {}) {
  rpcMock.mockImplementation(async (method: string) => {
    switch (method) {
      case 'session.git_status':
        return overrides.gitStatus ?? sessionStatus;
      case 'project.git_status':
        return projectStatus;
      case 'session.archive_session':
        return overrides.archive ?? { status: 'nothing_to_merge', target_branch: 'main' };
      case 'session.delete_preflight':
        return overrides.risk ?? { dirty_files: [], unmerged_commits: 0, has_worktree: true };
      case 'session.list_sessions':
        return [session];
      default:
        return null;
    }
  });
}

describe('SessionGitBadge', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      activeProjectId: 'p1',
      currentSession: session,
      sessions: [session],
      sessionGitStatus: null,
      projectGitStatus: null,
      archiveConflict: null,
      gitBusy: false,
      gitError: null,
      loading: false,
    });
  });

  it('展示会话分支与锚点分支', async () => {
    mockRpc();

    render(<SessionGitBadge />);

    expect(await screen.findByText(/ai\/12345678/)).toBeTruthy();
    expect(screen.getByTitle(`ai/${SESSION_ID} ← main`)).toBeTruthy();
    expect(screen.getByText(/←\s*main/)).toBeTruthy();
  });

  it('归档成功提示回显合并目标分支', async () => {
    mockRpc({
      archive: {
        status: 'merged',
        target_branch: 'develop',
        base_commit: 'base123',
        merge_commit: 'merge456',
        changed_paths: ['src/a.ts'],
      },
    });

    render(<SessionGitBadge />);
    await screen.findByText(/ai\/12345678/);
    fireEvent.click(screen.getByRole('button', { name: '归档并合并' }));
    fireEvent.click(await screen.findByRole('button', { name: '确认归档' }));

    expect(await screen.findByText(/已归档.*develop/)).toBeTruthy();
  });

  it('归档弹窗中修改提交信息后调用 session.archive 携带 commit_message', async () => {
    mockRpc({
      archive: {
        status: 'merged',
        target_branch: 'main',
        base_commit: 'base123',
        merge_commit: 'merge456',
        changed_paths: ['src/a.ts'],
      },
    });

    render(<SessionGitBadge />);
    await screen.findByText(/ai\/12345678/);

    fireEvent.click(screen.getByRole('button', { name: '归档并合并' }));
    const input = await screen.findByLabelText('提交信息');
    expect((input as HTMLInputElement).value).toBe(`session: 会话标题 (${SESSION_ID})`);

    fireEvent.change(input, { target: { value: 'feat: custom message' } });
    fireEvent.click(await screen.findByRole('button', { name: '确认归档' }));

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('session.archive_session', {
        id: SESSION_ID,
        commit_message: 'feat: custom message',
      }),
    );
  });

  it('归档返回 conflict 时展示冲突 Alert、目标分支与路径', async () => {
    mockRpc({
      archive: {
        status: 'conflict',
        paths: ['src/a.ts', 'src/b.ts'],
        message: "合并冲突（目标分支 'main'），已回滚该分支；会话分支与 worktree 保留",
      },
    });

    render(<SessionGitBadge />);
    await screen.findByText(/ai\/12345678/);

    fireEvent.click(screen.getByRole('button', { name: '归档并合并' }));
    fireEvent.click(await screen.findByRole('button', { name: '确认归档' }));

    expect(await screen.findByText('src/a.ts')).toBeTruthy();
    expect(screen.getByText('src/b.ts')).toBeTruthy();
    expect(screen.getByText(/目标分支 main 已回滚/)).toBeTruthy();
    expect(screen.getByText(/目标分支 'main'/)).toBeTruthy();
    expect(useStore.getState().archiveConflict).not.toBeNull();
  });

  it('dirty 会话放弃时弹窗列出文件，确认后调用 session.delete 带 force: true', async () => {
    mockRpc({
      risk: {
        dirty_files: ['src/a.ts', 'src/b.ts'],
        unmerged_commits: 2,
        has_worktree: true,
      },
    });

    render(<SessionGitBadge />);
    await screen.findByText(/ai\/12345678/);

    fireEvent.click(screen.getByRole('button', { name: '放弃会话' }));

    expect(await screen.findByText('src/a.ts')).toBeTruthy();
    expect(screen.getByText('src/b.ts')).toBeTruthy();
    expect(screen.getByText(/2 个未合并提交/)).toBeTruthy();
    expect(rpcMock.mock.calls.some(([method]) => method === 'session.delete_session')).toBe(false);

    fireEvent.click(screen.getByRole('button', { name: '仍要放弃' }));

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('session.delete_session', {
        id: SESSION_ID,
        force: true,
      }),
    );
  });

  it('放弃弹窗取消时不调用 session.delete', async () => {
    mockRpc({
      risk: {
        dirty_files: ['src/a.ts'],
        unmerged_commits: 0,
        has_worktree: true,
      },
    });

    render(<SessionGitBadge />);
    await screen.findByText(/ai\/12345678/);

    fireEvent.click(screen.getByRole('button', { name: '放弃会话' }));
    await screen.findByText('src/a.ts');

    fireEvent.click(screen.getByRole('button', { name: /取\s*消/ }));

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(rpcMock.mock.calls.some(([method]) => method === 'session.delete_session')).toBe(false);
  });
});
