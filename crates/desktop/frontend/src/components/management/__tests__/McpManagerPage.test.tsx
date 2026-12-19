import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { McpManagerPage } from '../McpManagerPage';
import { useStore } from '../../../store';

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

function setVisibilityState(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
}

function dispatchVisibilityChange(state: DocumentVisibilityState) {
  setVisibilityState(state);
  document.dispatchEvent(new Event('visibilitychange'));
}

describe('McpManagerPage 轮询可见性与错误处理', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setVisibilityState('visible');
    useStore.setState({
      mcpConnections: [],
      mcpLoading: false,
      mcpError: null,
      addMcpDialogOpen: false,
      newMcpName: '',
      newMcpCommand: '',
      newMcpArgs: '',
      mcpRuntimeSuggestion: null,
      mcpRuntimeChecking: false,
      logViewerServerId: null,
      logViewerOpen: false,
      logEntries: [],
      logLoading: false,
      fetchMcpConnections: vi.fn().mockResolvedValue(undefined),
      addMcpServer: vi.fn(),
      removeMcpServer: vi.fn(),
      connectMcpServer: vi.fn(),
      disconnectMcpServer: vi.fn(),
      restartMcpServer: vi.fn(),
      updateToolConfig: vi.fn(),
      openLogViewer: vi.fn(),
      closeLogViewer: vi.fn(),
      clearMcpError: vi.fn(),
      setNewMcpName: vi.fn(),
      setNewMcpCommand: vi.fn(),
      setNewMcpArgs: vi.fn(),
      setAddMcpDialogOpen: vi.fn(),
      setCurrentView: vi.fn(),
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    setVisibilityState('visible');
  });

  it('hidden 时不发起轮询，切回 visible 后恢复，再 hidden 时暂停', async () => {
    vi.useFakeTimers();
    const fetchMcpConnections = vi.fn().mockResolvedValue(undefined);
    useStore.setState({ fetchMcpConnections });
    setVisibilityState('hidden');

    render(<McpManagerPage />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(12000);
    });
    expect(fetchMcpConnections).not.toHaveBeenCalled();

    await act(async () => {
      dispatchVisibilityChange('visible');
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(2);

    await act(async () => {
      dispatchVisibilityChange('hidden');
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(12000);
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(2);

    await act(async () => {
      dispatchVisibilityChange('visible');
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(3);
  });

  it('visible 时按 5 秒轮询，卸载后清理定时器', async () => {
    vi.useFakeTimers();
    const fetchMcpConnections = vi.fn().mockResolvedValue(undefined);
    useStore.setState({ fetchMcpConnections });

    const { unmount } = render(<McpManagerPage />);
    expect(fetchMcpConnections).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(2);

    unmount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15000);
    });
    expect(fetchMcpConnections).toHaveBeenCalledTimes(2);
  });

  it('轮询失败不产生未处理 rejection，展示错误状态并在下次成功后恢复', async () => {
    vi.useFakeTimers();
    const fetchMcpConnections = vi
      .fn()
      .mockRejectedValueOnce(new Error('boom'))
      .mockResolvedValue(undefined);
    useStore.setState({ fetchMcpConnections });

    render(<McpManagerPage />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    // 若拒绝未被捕获，vitest 会以 Unhandled Rejection 使本用例失败。
    expect(screen.getByText(/自动刷新失败/)).toBeTruthy();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(screen.queryByText(/自动刷新失败/)).toBeNull();
  });
});
