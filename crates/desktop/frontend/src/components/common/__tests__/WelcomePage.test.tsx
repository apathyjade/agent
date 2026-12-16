import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';

import { useStore } from '../../../store';
import { WelcomePage } from '../WelcomePage';

describe('WelcomePage Git 未初始化引导', () => {
  const createSession = vi.fn();
  const initProjectGit = vi.fn();
  const sendMessageStream = vi.fn();
  const setTaskMode = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      defaultModel: 'gpt-4o',
      pendingProjectId: 'p1',
      activeProjectId: 'p1',
      pendingTaskMode: 'auto',
      currentSession: null,
      models: [],
      providers: [],
      personas: [],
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
});
