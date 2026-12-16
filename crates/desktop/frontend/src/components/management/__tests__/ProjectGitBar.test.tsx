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
import { ProjectGitBar } from '../ProjectGitBar';

const uninitializedStatus = {
  initialized: false,
  branch: null,
  head: null,
  dirty_count: 0,
  has_remote: false,
  ahead: 0,
  behind: 0,
};

const initializedStatus = {
  initialized: true,
  branch: 'main',
  head: 'abc1234',
  dirty_count: 3,
  has_remote: true,
  ahead: 1,
  behind: 2,
};

describe('ProjectGitBar', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      activeProjectId: 'p1',
      projectGitStatus: null,
      sessionGitStatus: null,
      gitBusy: false,
      gitError: null,
      archiveConflict: null,
    });
  });

  it('未初始化时展示提示，确认后调用 project.git_init', async () => {
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'project.git_status') return uninitializedStatus;
      if (method === 'project.git_init') return initializedStatus;
      return null;
    });

    render(<ProjectGitBar />);

    expect(await screen.findByText('未启用 Git 版本管理')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: '初始化 Git' }));

    expect(await screen.findByText(/git init -b main/)).toBeTruthy();
    expect(rpcMock.mock.calls.some(([method]) => method === 'project.git_init')).toBe(false);

    fireEvent.click(await screen.findByRole('button', { name: '初始化' }));

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('project.git_init', { project_id: 'p1' }),
    );
  });

  it('已初始化时展示分支与 dirty 数，推送需二次确认后才调用', async () => {
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'project.git_status') return initializedStatus;
      if (method === 'project.git_push') return 'Everything up-to-date';
      if (method === 'session.list_sessions') return [];
      return null;
    });

    render(<ProjectGitBar />);

    expect(await screen.findByText('main')).toBeTruthy();
    expect(screen.getByText(/未提交\s*3/)).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: '推送' }));
    expect(await screen.findByText('将把本地提交推送到远端仓库。')).toBeTruthy();
    expect(rpcMock.mock.calls.some(([method]) => method === 'project.git_push')).toBe(false);

    fireEvent.click(await screen.findByRole('button', { name: '确认推送' }));

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('project.git_push', { project_id: 'p1' }),
    );
  });

  it('取消推送时不调用 project.git_push', async () => {
    rpcMock.mockImplementation(async (method: string) => {
      if (method === 'project.git_status') return initializedStatus;
      return null;
    });

    render(<ProjectGitBar />);
    await screen.findByText('main');

    fireEvent.click(screen.getByRole('button', { name: '推送' }));
    await screen.findByText('将把本地提交推送到远端仓库。');
    fireEvent.click(screen.getByRole('button', { name: /取\s*消/ }));

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(rpcMock.mock.calls.some(([method]) => method === 'project.git_push')).toBe(false);
  });
});
