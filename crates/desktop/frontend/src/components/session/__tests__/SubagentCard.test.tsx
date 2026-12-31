import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { SubagentCard } from '../SubagentCard';
import { useStore } from '../../../store';
import type { TimelineSubagentItem } from '../sessionTimeline';
import type { ChildSessionInfo } from '../../../types';

function makeItem(overrides: Partial<TimelineSubagentItem> = {}): TimelineSubagentItem {
  const child: ChildSessionInfo = {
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
  const cancelChildSession = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      childMessagesBySession: {},
      cancelChildSession,
    });
  });

  it('默认只展示单行执行状态，不暴露目标、回报与子会话内容', () => {
    render(
      <SubagentCard
        item={makeItem({ report: '[explorer] 最终结果', status: 'completed' })}
        onOpen={vi.fn()}
      />,
    );
    expect(screen.getByText('explorer')).toBeTruthy();
    expect(screen.getByText('已完成')).toBeTruthy();
    expect(screen.getByText('查看')).toBeTruthy();
    expect(screen.queryByText('定位入口')).toBeNull();
    expect(screen.queryByText('最终结果')).toBeNull();
    expect(screen.queryByText('子会话记录')).toBeNull();
  });

  it('运行中可停止', () => {
    render(<SubagentCard item={makeItem()} onOpen={vi.fn()} />);
    expect(screen.getByText('运行中')).toBeTruthy();
    expect(screen.getByTitle('停止任务')).toBeTruthy();
  });

  it('点击状态条触发 onOpen', async () => {
    const onOpen = vi.fn();
    const item = makeItem();
    const user = userEvent.setup();
    render(<SubagentCard item={item} onOpen={onOpen} />);

    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));

    expect(onOpen).toHaveBeenCalledWith(item);
  });
});
