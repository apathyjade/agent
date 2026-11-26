import { beforeEach, describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';

import { ProjectOutputSection } from '../ProjectOutputSection';
import { useStore } from '../../../store';
import type { ExecutionLogEntry } from '../../../types';

function entry(index: number): ExecutionLogEntry {
  return {
    timestamp: new Date(Date.UTC(2026, 0, 1, 10, 0, index)).toISOString(),
    level: 'info',
    step: 'execution',
    message: `日志 ${index}`,
    detail: null,
  };
}

describe('ProjectOutputSection', () => {
  beforeEach(() => {
    useStore.setState({ executionLogs: [], liveTurnLog: null });
  });

  it('渲染输出行与实时执行条目', () => {
    useStore.setState({
      executionLogs: [entry(1)],
      liveTurnLog: {
        turnId: 'turn-1',
        entries: [
          {
            seq: 1,
            at: '2026-01-01T10:00:02Z',
            stage: 'execute',
            level: 'warn',
            title: '执行步骤',
            summary: '实时摘要',
            elapsed_ms: 30,
          },
          {
            seq: 2,
            at: '2026-01-01T10:00:03Z',
            stage: 'plan',
            level: 'info',
            title: '规划',
            summary: '不应显示',
            elapsed_ms: 10,
          },
        ],
      },
    });

    render(<ProjectOutputSection />);

    expect(screen.getByText('日志 1')).toBeTruthy();
    expect(screen.getByText('实时摘要')).toBeTruthy();
    expect(screen.queryByText('不应显示')).toBeNull();
  });

  it('超过上限时提示仅显示最近 100 条', () => {
    useStore.setState({ executionLogs: Array.from({ length: 120 }, (_, i) => entry(i)) });

    render(<ProjectOutputSection />);

    expect(screen.getByText('仅显示最近 100 条')).toBeTruthy();
  });

  it('无输出时显示空态', () => {
    render(<ProjectOutputSection />);

    expect(screen.getByText('暂无执行输出')).toBeTruthy();
  });
});
