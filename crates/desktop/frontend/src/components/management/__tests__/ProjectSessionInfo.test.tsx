import { beforeEach, describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';

import { ProjectSessionInfo } from '../ProjectSessionInfo';
import { useStore } from '../../../store';
import type { TurnLogSummary } from '../../../types';

function log(overrides: Partial<TurnLogSummary> = {}): TurnLogSummary {
  return {
    turn_id: 'turn-1',
    session_id: 'session-1',
    status: 'completed',
    path: 'fast',
    question: '问题',
    model_id: 'model-a',
    persona_name: '助手甲',
    started_at: '2026-01-01T10:00:00Z',
    total_ms: 1200,
    entry_count: 2,
    ...overrides,
  };
}

describe('ProjectSessionInfo', () => {
  beforeEach(() => {
    useStore.setState({ currentSession: null, sessionLogs: [], fetchSessionLogs: async () => {} });
  });

  it('渲染会话基本信息与用量汇总', () => {
    useStore.setState({
      currentSession: {
        id: 'session-1',
        title: '重构右侧面板',
        model_id: 'model-a',
        task_mode: 'todo',
        created_at: '2026-01-01T10:00:00Z',
        updated_at: '2026-01-01T10:00:00Z',
      },
      sessionLogs: [log(), log({ turn_id: 'turn-2', model_id: 'model-b', total_ms: 800 })],
    });

    render(<ProjectSessionInfo />);

    expect(screen.getByText('重构右侧面板')).toBeTruthy();
    expect(screen.getAllByText('model-a').length).toBeGreaterThan(0);
    expect(screen.getByText('清单')).toBeTruthy();
    expect(screen.getByText('助手甲')).toBeTruthy();
    expect(screen.getByText('2')).toBeTruthy();
    expect(screen.getByText('2.0s')).toBeTruthy();
    expect(screen.getByText('不可得')).toBeTruthy();
  });

  it('无会话时显示空态', () => {
    render(<ProjectSessionInfo />);

    expect(screen.getByText('未选择会话')).toBeTruthy();
  });
});
