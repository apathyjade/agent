import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { SubagentCard } from '../SubagentCard';
import { useStore } from '../../../store';
import type { TimelineSubagentItem } from '../sessionTimeline';
import type { Session } from '../../../types';

function makeItem(overrides: Partial<TimelineSubagentItem> = {}): TimelineSubagentItem {
  const child: Session = {
    id: 'c1',
    title: '子会话 c1',
    model_id: 'm',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    parent_session_id: 'parent-1',
    kind: 'subagent',
    running: true,
  };
  return {
    kind: 'subagent',
    id: 'subagent-call-1',
    callId: 'call-1',
    agent: 'explorer',
    goal: '定位入口',
    prompt: '查找入口',
    status: 'running',
    childSessionId: 'c1',
    childSession: child,
    report: null,
    createdAt: '2026-01-01T00:00:00Z',
    ...overrides,
  };
}

describe('SubagentCard', () => {
  const fetchChildMessages = vi.fn();
  const cancelChildSession = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      childMessagesBySession: {},
      fetchChildMessages,
      cancelChildSession,
    });
  });

  it('展示 agent、目标和运行状态，运行中可停止', () => {
    render(<SubagentCard item={makeItem()} />);
    expect(screen.getByText('explorer')).toBeTruthy();
    expect(screen.getByText('定位入口')).toBeTruthy();
    expect(screen.getByText('运行中')).toBeTruthy();
    expect(screen.getByTitle('停止任务')).toBeTruthy();
  });

  it('展开时加载子会话消息并展示最终回报', async () => {
    useStore.setState({
      childMessagesBySession: {
        c1: [
          {
            id: 'm1',
            session_id: 'c1',
            role: 'assistant',
            content: '子代理回复',
            created_at: '2026-01-01T00:00:00Z',
          },
        ],
      },
    });
    const user = userEvent.setup();
    render(<SubagentCard item={makeItem({ report: '[explorer] 最终结果', status: 'completed' })} />);

    await user.click(screen.getByRole('button', { name: /展开子会话/ }));

    expect(fetchChildMessages).not.toHaveBeenCalled();
    expect(screen.getByText('最终结果')).toBeTruthy();
    expect(screen.getByText('子代理回复')).toBeTruthy();
  });

  it('未缓存消息时展开触发拉取', async () => {
    const user = userEvent.setup();
    render(<SubagentCard item={makeItem()} />);

    await user.click(screen.getByRole('button', { name: /展开子会话/ }));

    expect(fetchChildMessages).toHaveBeenCalledWith('c1');
  });
});
