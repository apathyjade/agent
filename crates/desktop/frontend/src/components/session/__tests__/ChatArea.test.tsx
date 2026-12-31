import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ChatArea } from '../ChatArea';
import { useStore } from '../../../store';
import type { Message, Session } from '../../../types';

vi.mock('../SessionLogPanel', () => ({ SessionLogPanel: () => null }));
vi.mock('../TaskPanel', () => ({ TaskPanel: () => null }));
vi.mock('../SessionShellProcessBar', () => ({ SessionShellProcessBar: () => null }));
vi.mock('../ClarifyPrompt', () => ({ ClarifyPrompt: () => null }));
vi.mock('../ToolApprovalBar', () => ({ ToolApprovalBar: () => null }));
vi.mock('../ChatInput', () => ({ ChatInput: () => null }));

const NOW = '2026-01-01T00:00:00Z';

function makeSession(overrides: Partial<Session> = {}): Session {
  return {
    id: 's1',
    title: '主会话',
    model_id: 'm',
    created_at: NOW,
    updated_at: NOW,
    kind: 'primary',
    ...overrides,
  };
}

function userMessage(content: string): Message {
  return { id: `u-${content}`, session_id: 's1', role: 'user', content, created_at: NOW };
}

function subagentToolMessage(agent: string, childId: string): Message {
  return {
    id: `tool-${childId}`,
    session_id: 's1',
    role: 'tool',
    tool_call_id: `call-${childId}`,
    content: JSON.stringify({
      name: 'subagent',
      args: { agent, prompt: '查找入口' },
      result: JSON.stringify({ session_id: childId }),
      status: 'completed',
    }),
    created_at: NOW,
  };
}

describe('ChatArea 子代理子页面切换', () => {
  const fetchChildMessages = vi.fn();
  const cancelChildSession = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    Element.prototype.scrollIntoView = vi.fn();
    useStore.setState({
      currentSession: makeSession(),
      messages: [userMessage('主会话内容'), subagentToolMessage('explorer', 'c1')],
      loading: false,
      error: null,
      isStreaming: false,
      streamingContent: '',
      activeToolCalls: [],
      currentPhase: null,
      personas: [],
      summaries: [],
      clarifyPrompt: null,
      childSessions: [
        {
          ...makeSession({ id: 'c1', kind: 'subagent', parent_session_id: 's1' }),
          running: false,
        },
      ],
      childMessagesBySession: {
        c1: [
          {
            id: 'c1-m1',
            session_id: 'c1',
            role: 'assistant',
            content: '子代理回复',
            created_at: NOW,
          },
        ],
      },
      fetchSummaries: vi.fn(),
      fetchChildSessions: vi.fn(),
      fetchChildMessages,
      cancelChildSession,
      openSessionLog: vi.fn(),
    });
  });

  it('点击子代理状态条进入子页面，返回后恢复主会话与滚动位置', async () => {
    const user = userEvent.setup();
    render(<ChatArea />);

    expect(screen.getByText('主会话内容')).toBeTruthy();
    const scroller = document.querySelector('.overflow-y-auto') as HTMLElement;
    scroller.scrollTop = 120;

    await user.click(screen.getByRole('button', { name: /本轮活动/ }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));

    expect(screen.getByRole('button', { name: '返回主会话' })).toBeTruthy();
    expect(screen.getByText('子代理回复')).toBeTruthy();
    expect(screen.queryByText('主会话内容')).toBeNull();
    expect(fetchChildMessages).not.toHaveBeenCalled();

    scroller.scrollTop = 0;
    await user.click(screen.getByRole('button', { name: '返回主会话' }));

    await waitFor(() => expect(screen.getByText('主会话内容')).toBeTruthy());
    expect(screen.queryByRole('button', { name: '返回主会话' })).toBeNull();
    expect(scroller.scrollTop).toBe(120);

    Element.prototype.scrollIntoView = vi.fn(() => {
      scroller.scrollTop = 999;
    });
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(scroller.scrollTop).toBe(120);
  });

  it('切换会话时丢弃上次保存的滚动位置', async () => {
    const user = userEvent.setup();
    render(<ChatArea />);
    const scroller = document.querySelector('.overflow-y-auto') as HTMLElement;
    scroller.scrollTop = 120;

    await user.click(screen.getByRole('button', { name: /本轮活动/ }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));
    scroller.scrollTop = 0;

    useStore.setState({
      currentSession: makeSession({ id: 's2' }),
      childSessions: [],
      messages: [userMessage('另一个会话')],
    });

    await waitFor(() => expect(screen.getByText('另一个会话')).toBeTruthy());
    expect(scroller.scrollTop).toBe(0);
  });

  it('子代理子页面随主时间线刷新状态与回报', async () => {
    useStore.setState({
      messages: [userMessage('主会话内容'), subagentToolMessage('explorer', 'c1')],
      childSessions: [
        {
          ...makeSession({ id: 'c1', kind: 'subagent', parent_session_id: 's1' }),
          running: true,
        },
      ],
    });
    const user = userEvent.setup();
    render(<ChatArea />);

    await user.click(screen.getByRole('button', { name: /本轮活动/ }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));
    expect(screen.getByText('运行中')).toBeTruthy();

    useStore.setState({
      messages: [
        userMessage('主会话内容'),
        subagentToolMessage('explorer', 'c1'),
        {
          id: 'm-report',
          session_id: 's1',
          role: 'assistant',
          tool_name: 'subagent_report',
          tool_call_id: 'c1',
          content: '[explorer] 完成回报',
          created_at: NOW,
        },
      ],
      childSessions: [
        {
          ...makeSession({ id: 'c1', kind: 'subagent', parent_session_id: 's1' }),
          running: false,
        },
      ],
    });

    await waitFor(() => expect(screen.getByText('已完成')).toBeTruthy());
    expect(screen.getByText('完成回报')).toBeTruthy();
  });

  it('嵌套子代理返回上一级而非直接回主会话', async () => {
    useStore.setState({
      childMessagesBySession: {
        c1: [
          {
            id: 'c1-sub',
            session_id: 'c1',
            role: 'tool',
            tool_call_id: 'call-c2',
            content: JSON.stringify({
              name: 'subagent',
              args: { agent: 'fixer', prompt: '修改代码' },
              result: JSON.stringify({ session_id: 'c2' }),
              status: 'completed',
            }),
            created_at: NOW,
          },
        ],
        c2: [
          {
            id: 'c2-m1',
            session_id: 'c2',
            role: 'assistant',
            content: '深层回复',
            created_at: NOW,
          },
        ],
      },
    });
    const user = userEvent.setup();
    render(<ChatArea />);

    await user.click(screen.getByRole('button', { name: /本轮活动/ }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：fixer' }));

    expect(screen.getByText('深层回复')).toBeTruthy();
    expect(screen.getByRole('button', { name: '返回上一级' })).toBeTruthy();

    await user.click(screen.getByRole('button', { name: '返回上一级' }));
    expect(screen.getByRole('button', { name: '返回主会话' })).toBeTruthy();
  });

  it('嵌套子代理页面随父会话消息刷新回报', async () => {
    const c1Subagent: Message = {
      id: 'c1-sub',
      session_id: 'c1',
      role: 'tool',
      tool_call_id: 'call-c2',
      content: JSON.stringify({
        name: 'subagent',
        args: { agent: 'fixer', prompt: '修改代码' },
        result: JSON.stringify({ session_id: 'c2' }),
        status: 'completed',
      }),
      created_at: NOW,
    };
    useStore.setState({
      childMessagesBySession: {
        c1: [c1Subagent],
        c2: [
          {
            id: 'c2-m1',
            session_id: 'c2',
            role: 'assistant',
            content: '深层回复',
            created_at: NOW,
          },
        ],
      },
    });
    const user = userEvent.setup();
    render(<ChatArea />);

    await user.click(screen.getByRole('button', { name: /本轮活动/ }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：explorer' }));
    await user.click(screen.getByRole('button', { name: '子代理调用记录：fixer' }));
    expect(screen.queryByText('修复完成')).toBeNull();

    useStore.setState({
      childMessagesBySession: {
        c1: [
          c1Subagent,
          {
            id: 'c1-report',
            session_id: 'c1',
            role: 'assistant',
            tool_name: 'subagent_report',
            tool_call_id: 'c2',
            content: '[fixer] 修复完成',
            created_at: NOW,
          },
        ],
        c2: [
          {
            id: 'c2-m1',
            session_id: 'c2',
            role: 'assistant',
            content: '深层回复',
            created_at: NOW,
          },
        ],
      },
    });

    await waitFor(() => expect(screen.getByText('修复完成')).toBeTruthy());
  });

  it('一轮内展示活动摘要并默认隐藏工具细节', async () => {
    useStore.setState({
      messages: [
        userMessage('开始任务'),
        {
          id: 'tool-s1',
          session_id: 's1',
          role: 'tool',
          tool_call_id: 'call-s1',
          content: JSON.stringify({
            name: 'shell',
            args: { cmd: 'echo a.txt' },
            result: '秘密结果',
            status: 'completed',
          }),
          created_at: NOW,
        },
        {
          id: 'tool-s2',
          session_id: 's1',
          role: 'tool',
          tool_call_id: 'call-s2',
          content: JSON.stringify({
            name: 'shell',
            args: { cmd: 'ls a.txt' },
            result: '秘密结果2',
            status: 'completed',
          }),
          created_at: NOW,
        },
        {
          id: 'a-final',
          session_id: 's1',
          role: 'assistant',
          content: '最终回复',
          created_at: NOW,
        },
      ],
      childSessions: [],
    });
    const user = userEvent.setup();
    render(<ChatArea />);

    expect(screen.getByText('最终回复')).toBeTruthy();
    expect(screen.queryByText(/a\.txt/)).toBeNull();
    expect(screen.queryByText(/秘密结果/)).toBeNull();
    const header = screen.getByRole('button', { name: /本轮活动/ });
    expect(header.textContent).toContain('2 个步骤');
    expect(header.textContent).toContain('shell ×2');

    await user.click(header);
    expect(screen.getByText('工具调用 2 步')).toBeTruthy();
    expect(screen.queryByText(/秘密结果/)).toBeNull();
  });
});

describe('ChatArea 长会话窗口化渲染', () => {
  const history: Message[] = Array.from({ length: 300 }, (_, i) => [
    {
      id: `u-${i}`,
      session_id: 's1',
      role: 'user',
      content: `提问 ${i}`,
      created_at: NOW,
    } as Message,
    {
      id: `a-${i}`,
      session_id: 's1',
      role: 'assistant',
      content: `回答 ${i}`,
      created_at: NOW,
    } as Message,
  ]).flat();

  beforeEach(() => {
    vi.clearAllMocks();
    Element.prototype.scrollIntoView = vi.fn();
    useStore.setState({
      currentSession: makeSession(),
      messages: history,
      loading: false,
      error: null,
      isStreaming: false,
      streamingContent: '',
      activeToolCalls: [],
      currentPhase: null,
      personas: [],
      summaries: [],
      clarifyPrompt: null,
      childSessions: [],
      childMessagesBySession: {},
      fetchSummaries: vi.fn(),
      fetchChildSessions: vi.fn(),
      openSessionLog: vi.fn(),
      refreshSessionGitStatus: vi.fn(),
    });
  });

  it('300 条消息只渲染末尾窗口子集，末尾消息可见，可加载更早消息', async () => {
    const user = userEvent.setup();
    render(<ChatArea />);

    expect(screen.getByText('回答 299')).toBeTruthy();
    expect(screen.getByText('提问 299')).toBeTruthy();
    expect(screen.queryByText('提问 0')).toBeNull();
    expect(screen.queryByText('回答 0')).toBeNull();
    expect(screen.getAllByText(/^回答 \d+$/).length).toBeLessThanOrEqual(50);
    expect(screen.getAllByText(/^提问 \d+$/).length).toBeLessThanOrEqual(50);

    await user.click(screen.getByRole('button', { name: /加载更早消息/ }));
    expect(screen.getByText('提问 200')).toBeTruthy();
    expect(screen.queryByText('提问 0')).toBeNull();
    expect(screen.getAllByText(/^提问 \d+$/).length).toBeGreaterThan(50);
  });
});
