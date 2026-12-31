import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { SubagentDetailView } from '../SubagentDetailView';
import { useStore } from '../../../store';
import type { TimelineSubagentItem } from '../sessionTimeline';
import type { ChildSessionInfo, Message } from '../../../types';

const { listChildSessionsMock } = vi.hoisted(() => ({ listChildSessionsMock: vi.fn() }));
vi.mock('../../../api/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../../api/tauri')>();
  return { ...actual, listChildSessions: listChildSessionsMock };
});

function makeItem(overrides: Partial<TimelineSubagentItem> = {}): TimelineSubagentItem {
  return {
    kind: 'subagent',
    id: 'subagent-call-1',
    callId: 'call-1',
    agent: 'explorer',
    goal: '定位入口',
    prompt: '查找入口',
    status: 'completed',
    childSessionId: 'c1',
    childSession: null,
    report: null,
    createdAt: '2026-01-01T00:00:00Z',
    ...overrides,
  };
}

function assistantMessage(content: string): Message {
  return {
    id: `m-${content}`,
    session_id: 'c1',
    role: 'assistant',
    content,
    created_at: '2026-01-01T00:00:00Z',
  };
}

function subagentMessage(): Message {
  return {
    id: 'm-sub',
    session_id: 'c1',
    role: 'tool',
    tool_call_id: 'call-sub',
    content: JSON.stringify({
      name: 'subagent',
      args: { agent: 'fixer', prompt: '修改代码' },
      result: JSON.stringify({ session_id: 'c2' }),
      status: 'completed',
    }),
    created_at: '2026-01-01T00:00:00Z',
  };
}

describe('SubagentDetailView', () => {
  const fetchChildMessages = vi.fn();
  const cancelChildSession = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    listChildSessionsMock.mockResolvedValue([]);
    fetchChildMessages.mockResolvedValue(undefined);
    useStore.setState({
      childMessagesBySession: {},
      fetchChildMessages,
      cancelChildSession,
    });
  });

  it('展示任务目标、子会话时间线（工具折叠）、最终回报，并可返回', async () => {
    useStore.setState({
      childMessagesBySession: {
        c1: [
          assistantMessage('子代理回复'),
          {
            id: 'm-tool',
            session_id: 'c1',
            role: 'tool',
            tool_call_id: 'call-tool',
            content: JSON.stringify({
              name: 'read_file',
              args: { path: 'a.txt' },
              result: '秘密结果',
              status: 'completed',
            }),
            created_at: '2026-01-01T00:00:00Z',
          },
        ],
      },
    });
    const onBack = vi.fn();
    const user = userEvent.setup();
    render(
      <SubagentDetailView
        item={makeItem({ report: '[explorer] 最终结果' })}
        backLabel="返回主会话"
        onBack={onBack}
        onOpenSubagent={vi.fn()}
      />,
    );

    expect(screen.getByText('返回主会话')).toBeTruthy();
    expect(screen.getByText('定位入口')).toBeTruthy();
    expect(screen.getByText('最终结果')).toBeTruthy();
    expect(screen.getByText('子代理回复')).toBeTruthy();
    expect(screen.getByText('工具调用 1 步')).toBeTruthy();
    expect(screen.queryByText('read_file')).toBeNull();
    expect(screen.queryByText('秘密结果')).toBeNull();

    await user.click(screen.getByRole('button', { name: /工具调用 1 步/ }));
    expect(screen.getByText('read_file')).toBeTruthy();
    expect(screen.queryByText('秘密结果')).toBeNull();

    await user.click(screen.getByRole('button', { name: '返回主会话' }));
    expect(onBack).toHaveBeenCalled();
  });

  it('未缓存消息时触发拉取并显示加载中', () => {
    render(
      <SubagentDetailView
        item={makeItem()}
        backLabel="返回主会话"
        onBack={vi.fn()}
        onOpenSubagent={vi.fn()}
      />,
    );

    expect(fetchChildMessages).toHaveBeenCalledWith('c1');
    expect(screen.getByText('加载中...')).toBeTruthy();
  });

  it('无子会话时显示空态且不拉取', () => {
    render(
      <SubagentDetailView
        item={makeItem({ childSessionId: null })}
        backLabel="返回主会话"
        onBack={vi.fn()}
        onOpenSubagent={vi.fn()}
      />,
    );

    expect(screen.getByText('子会话尚未创建')).toBeTruthy();
    expect(fetchChildMessages).not.toHaveBeenCalled();
  });

  it('嵌套子代理点击触发 onOpenSubagent', async () => {
    useStore.setState({
      childMessagesBySession: { c1: [subagentMessage()] },
    });
    const onOpenSubagent = vi.fn();
    const user = userEvent.setup();
    render(
      <SubagentDetailView
        item={makeItem()}
        backLabel="返回主会话"
        onBack={vi.fn()}
        onOpenSubagent={onOpenSubagent}
      />,
    );

    await user.click(screen.getByRole('button', { name: '子代理调用记录：fixer' }));
    expect(onOpenSubagent).toHaveBeenCalledTimes(1);
    expect(onOpenSubagent.mock.calls[0][0].agent).toBe('fixer');
  });

  it('嵌套子代理结合子会话列表展示运行态与停止按钮', async () => {
    const nested: ChildSessionInfo = {
      id: 'c2',
      title: '子会话 c2',
      model_id: 'm',
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
      parent_session_id: 'c1',
      kind: 'subagent',
      running: true,
    };
    listChildSessionsMock.mockResolvedValue([nested]);
    useStore.setState({ childMessagesBySession: { c1: [subagentMessage()] } });
    render(
      <SubagentDetailView
        item={makeItem()}
        backLabel="返回主会话"
        onBack={vi.fn()}
        onOpenSubagent={vi.fn()}
      />,
    );

    await waitFor(() => expect(listChildSessionsMock).toHaveBeenCalledWith('c1'));
    await waitFor(() => expect(screen.getByText('运行中')).toBeTruthy());
    expect(screen.getByTitle('停止任务')).toBeTruthy();
  });

  it('拉取失败时不崩溃且仍可返回', async () => {
    fetchChildMessages.mockRejectedValue(new Error('boom'));
    const onBack = vi.fn();
    const user = userEvent.setup();
    render(
      <SubagentDetailView
        item={makeItem()}
        backLabel="返回主会话"
        onBack={onBack}
        onOpenSubagent={vi.fn()}
      />,
    );

    await waitFor(() => expect(fetchChildMessages).toHaveBeenCalledWith('c1'));
    await user.click(screen.getByRole('button', { name: '返回主会话' }));
    expect(onBack).toHaveBeenCalled();
  });

  it('运行中每 2000ms 轮询子会话消息', async () => {
    vi.useFakeTimers();
    try {
      useStore.setState({
        childMessagesBySession: { c1: [assistantMessage('子代理回复')] },
      });
      render(
        <SubagentDetailView
          item={makeItem({ status: 'running' })}
          backLabel="返回主会话"
          onBack={vi.fn()}
          onOpenSubagent={vi.fn()}
        />,
      );
      expect(fetchChildMessages).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(2000);
      expect(fetchChildMessages).toHaveBeenCalledWith('c1');
    } finally {
      vi.useRealTimers();
    }
  });

  it('已完成时不轮询子会话消息', async () => {
    vi.useFakeTimers();
    try {
      useStore.setState({
        childMessagesBySession: { c1: [assistantMessage('子代理回复')] },
      });
      render(
        <SubagentDetailView
          item={makeItem({ status: 'completed' })}
          backLabel="返回主会话"
          onBack={vi.fn()}
          onOpenSubagent={vi.fn()}
        />,
      );
      await vi.advanceTimersByTimeAsync(4000);
      expect(fetchChildMessages).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});
