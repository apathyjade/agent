import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen } from '@testing-library/react';
import { InstallProgressBar } from '../RuntimeManagerPage';
import { useStore } from '../../../store';
import type { InstallProgress } from '../../../types';

function progress(value: number, message = ''): InstallProgress {
  return { runtime_type: 'node', progress: value, message } as unknown as InstallProgress;
}

describe('InstallProgressBar', () => {
  const clearInstallProgress = vi.fn();
  const fetchRuntimes = vi.fn(async () => {});

  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    useStore.setState({
      installingRuntime: 'node',
      batchInstalling: false,
      installProgress: progress(0.5, '安装中'),
      clearInstallProgress,
      fetchRuntimes,
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('完成后进度消息更新不会重置完成定时器', () => {
    render(<InstallProgressBar />);

    act(() => {
      useStore.setState({ installProgress: progress(1.0, '完成') });
    });
    expect(screen.getByText('node 完成')).toBeTruthy();

    // 进度对象再次变化（例如尾部日志更新），不应重置已完成定时器
    act(() => {
      useStore.setState({ installProgress: progress(1.0, '完成，清理中') });
    });
    act(() => {
      vi.advanceTimersByTime(1500);
    });
    expect(clearInstallProgress).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(500);
    });
    expect(clearInstallProgress).toHaveBeenCalledTimes(1);
    expect(fetchRuntimes).toHaveBeenCalledTimes(1);
  });

  it('未到 100% 不触发完成清理', () => {
    render(<InstallProgressBar />);

    act(() => {
      vi.advanceTimersByTime(3000);
    });
    expect(clearInstallProgress).not.toHaveBeenCalled();
  });
});
