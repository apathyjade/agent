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
import { WelcomePage } from '../WelcomePage';
import type { AnchorBranchList, AnchorLocalBranch } from '../../../types';

const mainLocal: AnchorLocalBranch = {
  name: 'main',
  is_current: true,
  upstream: 'origin/main',
  ahead: 0,
  behind: 0,
  can_fast_forward: false,
};

const defaultAnchors: AnchorBranchList = {
  local: [mainLocal],
  remote: [],
};

describe('WelcomePage Git 未初始化引导', () => {
  const createSession = vi.fn();
  const initProjectGit = vi.fn();
  const sendMessageStream = vi.fn();
  const setTaskMode = vi.fn();
  let hasRemote = true;
  let initialized = true;
  let head: string | null = 'abc123';
  let anchorList: AnchorBranchList = defaultAnchors;
  let fetchError: Error | null = null;

  const openAnchorPanel = async () => {
    fireEvent.click(await screen.findByRole('button', { name: /锚点分支/ }));
    return (await screen.findByLabelText('锚点分支')) as HTMLSelectElement;
  };

  beforeEach(() => {
    vi.clearAllMocks();
    hasRemote = true;
    initialized = true;
    head = 'abc123';
    anchorList = defaultAnchors;
    fetchError = null;
    rpcMock.mockImplementation(async (method: string) => {
      switch (method) {
        case 'project.git_status':
          return {
            initialized,
            branch: initialized ? 'main' : null,
            head,
            dirty_count: 0,
            has_remote: hasRemote,
            ahead: 0,
            behind: 0,
          };
        case 'project.git_anchor_branches':
          return anchorList;
        case 'project.git_fetch':
          if (fetchError) throw fetchError;
          return '';
        case 'project.git_branch_create_from_remote':
          anchorList = {
            local: [
              ...anchorList.local,
              {
                name: 'topic',
                is_current: false,
                upstream: 'origin/topic',
                ahead: 0,
                behind: 0,
                can_fast_forward: false,
              },
            ],
            remote: anchorList.remote.map((item) =>
              item.name === 'topic' ? { ...item, local_exists: true } : item,
            ),
          };
          return null;
        case 'project.git_branch_fast_forward':
          anchorList = {
            ...anchorList,
            local: anchorList.local.map((item) =>
              item.name === 'main'
                ? { ...item, behind: 0, can_fast_forward: false }
                : item,
            ),
          };
          return 'newsha123';
        default:
          return null;
      }
    });
    useStore.setState({
      defaultModel: 'gpt-4o',
      pendingProjectId: 'p1',
      activeProjectId: 'p1',
      pendingTaskMode: 'auto',
      currentSession: null,
      models: [],
      providers: [],
      personas: [],
      projectGitStatus: null,
      anchorBranches: { local: [], remote: [] },
      anchorBranchesLoading: false,
      anchorBranchesError: null,
      createSession,
      initProjectGit,
      sendMessageStream,
      setTaskMode,
      fetchPersonas: vi.fn(),
      fetchProviders: vi.fn(),
    });
  });

  it('Git 未初始化时弹确认，确认后初始化并重试创建会话与发送', async () => {
    let attempts = 0;
    createSession.mockImplementation(async () => {
      attempts += 1;
      if (attempts === 1) {
        throw new Error('project git not initialized; run project.git_init first');
      }
      useStore.setState({
        currentSession: { id: 's1', title: '你好', model_id: 'gpt-4o' } as never,
      });
    });
    initProjectGit.mockResolvedValue({ initialized: true });

    render(<WelcomePage />);
    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    fireEvent.click(screen.getByLabelText('发送'));

    expect(await screen.findByText('项目尚未完成 Git 初始化')).toBeTruthy();
    expect(initProjectGit).not.toHaveBeenCalled();
    expect(sendMessageStream).not.toHaveBeenCalled();

    fireEvent.click(await screen.findByRole('button', { name: '初始化并继续' }));

    await waitFor(() => expect(initProjectGit).toHaveBeenCalledWith('p1'));
    await waitFor(() => expect(createSession).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(sendMessageStream).toHaveBeenCalledWith('你好'), {
      timeout: 2000,
    });
  });

  it('仓库无任何提交时同样引导初始化并重试', async () => {
    let attempts = 0;
    createSession.mockImplementation(async () => {
      attempts += 1;
      if (attempts === 1) {
        throw new Error('Workspace error: repository has no commits');
      }
      useStore.setState({
        currentSession: { id: 's2', title: '你好', model_id: 'gpt-4o' } as never,
      });
    });
    initProjectGit.mockResolvedValue({ initialized: true });

    render(<WelcomePage />);
    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    fireEvent.click(screen.getByLabelText('发送'));

    expect(await screen.findByText('项目尚未完成 Git 初始化')).toBeTruthy();
    fireEvent.click(await screen.findByRole('button', { name: '初始化并继续' }));

    await waitFor(() => expect(initProjectGit).toHaveBeenCalledWith('p1'));
    await waitFor(() => expect(createSession).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(sendMessageStream).toHaveBeenCalledWith('你好'), {
      timeout: 2000,
    });
  });

  it('其他错误提示用户且不发送消息', async () => {
    createSession.mockRejectedValue(new Error('boom failure'));

    render(<WelcomePage />);
    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    fireEvent.click(screen.getByLabelText('发送'));

    expect(await screen.findByText(/boom failure/)).toBeTruthy();
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(sendMessageStream).not.toHaveBeenCalled();
  });

  it('锚点面板默认收起，点击触发器展开', async () => {
    render(<WelcomePage />);
    const trigger = await screen.findByRole('button', { name: /锚点分支/ });
    expect(screen.queryByLabelText('锚点分支')).toBeNull();
    fireEvent.click(trigger);
    expect(await screen.findByLabelText('锚点分支')).toBeTruthy();
  });

  it('默认选中当前分支并在创建会话时透传锚点', async () => {
    render(<WelcomePage />);
    const select = await openAnchorPanel();
    await waitFor(() => expect(select.value).toBe('main'));
    expect(screen.getByRole('button', { name: /锚点分支/ }).textContent).toContain('main');

    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    fireEvent.click(screen.getByLabelText('发送'));
    await waitFor(() => expect(createSession).toHaveBeenCalled());
    expect(createSession.mock.calls[0][6]).toBe('main');
  });

  it('detached HEAD 或无当前分支时不预选，必须显式选择后才能创建', async () => {
    anchorList = {
      local: [{ ...mainLocal, name: 'feature', is_current: false, upstream: null }],
      remote: [],
    };
    render(<WelcomePage />);

    const select = await openAnchorPanel();
    await waitFor(() => expect((screen.getByLabelText('发送') as HTMLButtonElement).disabled).toBe(true));
    expect(select.value).toBe('');
    expect(screen.getByText(/请选择锚点分支/)).toBeTruthy();

    fireEvent.change(select, { target: { value: 'feature' } });
    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    fireEvent.click(screen.getByLabelText('发送'));
    await waitFor(() => expect(createSession).toHaveBeenCalled());
    expect(createSession.mock.calls[0][6]).toBe('feature');
  });

  it('无可用本地分支时禁用创建并提示', async () => {
    anchorList = { local: [], remote: [] };
    render(<WelcomePage />);

    expect(await screen.findByText(/没有可用的本地锚点分支/)).toBeTruthy();
    await waitFor(() =>
      expect((screen.getByLabelText('发送') as HTMLButtonElement).disabled).toBe(true),
    );
  });

  it('项目未初始化 Git 时保持可发送并提示初始化', async () => {
    initialized = false;
    head = null;
    anchorList = { local: [], remote: [] };
    render(<WelcomePage />);

    expect(await screen.findByText(/尚未初始化 Git 或无提交/)).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText('有什么可以帮你的？'), {
      target: { value: '你好' },
    });
    expect((screen.getByLabelText('发送') as HTMLButtonElement).disabled).toBe(false);
  });

  it('同步远程调用 project.git_fetch 并刷新列表', async () => {
    anchorList = {
      local: [mainLocal],
      remote: [{ remote: 'origin', name: 'topic', local_exists: false }],
    };
    render(<WelcomePage />);
    await openAnchorPanel();

    fireEvent.click(await screen.findByRole('button', { name: '同步远程' }));
    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('project.git_fetch', { project_id: 'p1' }),
    );
    expect(
      rpcMock.mock.calls.filter(([method]) => method === 'project.git_anchor_branches').length,
    ).toBeGreaterThanOrEqual(2);
  });

  it('同步远程失败时提示错误且本地分支列表仍可用', async () => {
    fetchError = new Error('network down');
    render(<WelcomePage />);
    const select = await openAnchorPanel();
    await waitFor(() => expect(select.value).toBe('main'));

    fireEvent.click(await screen.findByRole('button', { name: '同步远程' }));
    expect(await screen.findByText(/同步远程失败.*network down/)).toBeTruthy();
    expect(select.value).toBe('main');
  });

  it('无 remote 时禁用同步远程并提示', async () => {
    hasRemote = false;
    render(<WelcomePage />);
    await openAnchorPanel();
    const button = (await screen.findByRole('button', { name: '同步远程' })) as HTMLButtonElement;
    await waitFor(() => expect(button.disabled).toBe(true));
    expect(screen.getByText(/未配置 remote/)).toBeTruthy();
  });

  it('选择不存在的远程分支时创建本地跟踪分支并选为锚点', async () => {
    anchorList = {
      local: [mainLocal],
      remote: [{ remote: 'origin', name: 'topic', local_exists: false }],
    };
    render(<WelcomePage />);
    await openAnchorPanel();
    const remoteButton = await screen.findByRole('button', { name: /origin\/topic/ });
    fireEvent.click(remoteButton);

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('project.git_branch_create_from_remote', {
        project_id: 'p1',
        remote: 'origin',
        branch: 'topic',
      }),
    );
    const select = (await screen.findByLabelText('锚点分支')) as HTMLSelectElement;
    await waitFor(() => expect(select.value).toBe('topic'));
  });

  it('可快进分支提供快进同步操作', async () => {
    anchorList = {
      local: [{ ...mainLocal, behind: 1, can_fast_forward: true }],
      remote: [{ remote: 'origin', name: 'main', local_exists: true }],
    };
    render(<WelcomePage />);
    await openAnchorPanel();
    const button = await screen.findByRole('button', { name: '快进同步' });
    fireEvent.click(button);

    await waitFor(() =>
      expect(rpcMock).toHaveBeenCalledWith('project.git_branch_fast_forward', {
        project_id: 'p1',
        local_branch: 'main',
      }),
    );
  });

  it('被 worktree 检出的落后分支不提供快进并引导项目拉取', async () => {
    anchorList = {
      local: [{ ...mainLocal, behind: 1, can_fast_forward: false }],
      remote: [{ remote: 'origin', name: 'main', local_exists: true }],
    };
    render(<WelcomePage />);
    await openAnchorPanel();
    expect(await screen.findByText(/正被 worktree 检出.*项目拉取/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: '快进同步' })).toBeNull();
  });
});
