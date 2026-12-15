import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { SubagentPanel } from '../SubagentPanel';
import { useStore } from '../../../store';
import type { Session } from '../../../types';

function child(id: string, overrides: Partial<Session> = {}): Session {
  return {
    id,
    title: `子会话 ${id}`,
    model_id: 'm',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    parent_session_id: 'parent-1',
    kind: 'subagent',
    ...overrides,
  };
}

describe('SubagentPanel', () => {
  const fetchChildSessions = vi.fn();
  const closeSubagentPanel = vi.fn();
  const selectChildSession = vi.fn();
  const cancelChildSession = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      subagentPanelOpen: true,
      childSessions: [child('c1', { running: true }), child('c2'), child('c3', { running: true })],
      selectedChildSessionId: 'c2',
      childMessages: [
        {
          id: 'm1',
          session_id: 'c2',
          role: 'assistant',
          content: '子代理消息内容',
          created_at: '2026-01-01T00:00:00Z',
        },
      ],
      fetchChildSessions,
      closeSubagentPanel,
      selectChildSession,
      cancelChildSession,
    });
  });

  it('列出子会话与只读消息记录', () => {
    render(<SubagentPanel />);

    expect(screen.getByText('子会话 c1')).toBeTruthy();
    expect(screen.getAllByText('子会话 c2').length).toBeGreaterThan(0);
    expect(screen.getAllByText('运行中')).toHaveLength(2);
    expect(screen.getByText('已结束')).toBeTruthy();
    expect(screen.getByText('子代理消息内容')).toBeTruthy();
  });

  it('点击子会话调用选择动作', async () => {
    render(<SubagentPanel />);

    await userEvent.click(screen.getByText('子会话 c1'));

    expect(selectChildSession).toHaveBeenCalledWith('c1');
  });

  it('确认停止运行中的子会话', async () => {
    render(<SubagentPanel />);

    await userEvent.click(screen.getAllByTitle('停止任务')[0]);
    await userEvent.click(await screen.findByRole('button', { name: '停 止' }).catch(() =>
      screen.getByRole('button', { name: '停止' }),
    ));

    expect(cancelChildSession).toHaveBeenCalledWith('c1');
  });

  it('关闭按钮调用关闭动作', async () => {
    render(<SubagentPanel />);

    await userEvent.click(screen.getByTitle('关闭'));

    expect(closeSubagentPanel).toHaveBeenCalled();
  });
});
