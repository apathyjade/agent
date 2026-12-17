import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { TurnActivity } from '../TurnActivity';
import type {
  TimelineMessageItem,
  TimelineSubagentItem,
  TimelineToolGroupItem,
  TimelineToolItem,
  TurnActivityItem,
} from '../sessionTimeline';

const NOW = '2026-01-01T00:00:00Z';

function makeShellTool(id: string): TimelineToolItem {
  return {
    kind: 'tool',
    id,
    callId: `call-${id}`,
    name: 'shell',
    args: JSON.stringify({ cmd: 'dir a.txt' }),
    result: '秘密结果',
    status: 'completed',
    createdAt: NOW,
  };
}

function makeItems(): TurnActivityItem[] {
  const messageItem: TimelineMessageItem = {
    kind: 'message',
    message: {
      id: 'm-note',
      session_id: 's1',
      role: 'assistant',
      content: '中间说明',
      created_at: NOW,
    },
  };
  const group: TimelineToolGroupItem = {
    kind: 'tool-group',
    id: 'g1',
    calls: [makeShellTool('t1'), makeShellTool('t2')],
    counts: [{ name: 'shell', count: 2 }],
    status: 'completed',
  };
  const subagent: TimelineSubagentItem = {
    kind: 'subagent',
    id: 'sub-1',
    callId: 'call-sub-1',
    agent: 'explorer',
    goal: '查找入口',
    prompt: '查找入口',
    status: 'completed',
    childSessionId: 'c1',
    childSession: null,
    report: null,
    createdAt: NOW,
  };
  return [messageItem, group, subagent];
}

describe('TurnActivity', () => {
  it('默认折叠只展示摘要，展开后显示消息、工具组与子代理', async () => {
    const user = userEvent.setup();
    const onOpenSubagent = vi.fn();
    render(<TurnActivity items={makeItems()} onOpenSubagent={onOpenSubagent} />);

    const header = screen.getByRole('button', { name: /本轮活动/ });
    expect(header.getAttribute('aria-expanded')).toBe('false');
    expect(header.textContent).toContain('2 个步骤');
    expect(header.textContent).toContain('shell ×2');
    expect(header.textContent).toContain('subagent ×1');
    expect(screen.queryByText('中间说明')).toBeNull();
    expect(screen.queryByText('工具调用 2 步')).toBeNull();
    expect(screen.queryByRole('button', { name: '子代理调用记录：explorer' })).toBeNull();

    await user.click(header);
    expect(header.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText('中间说明')).toBeTruthy();
    expect(screen.getByText('工具调用 2 步')).toBeTruthy();
    expect(screen.getByRole('button', { name: '子代理调用记录：explorer' })).toBeTruthy();
  });

  it('active 时 header 显示传入的 activeLabel', () => {
    render(
      <TurnActivity
        items={[makeShellTool('t1')]}
        active
        activeLabel="规划中…"
        onOpenSubagent={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: /规划中…/ })).toBeTruthy();
  });

  it('存在失败工具时 header 显示本轮有失败步骤', () => {
    render(
      <TurnActivity
        items={[{ ...makeShellTool('t1'), status: 'failed' }]}
        onOpenSubagent={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: /本轮有失败步骤/ })).toBeTruthy();
  });
});
