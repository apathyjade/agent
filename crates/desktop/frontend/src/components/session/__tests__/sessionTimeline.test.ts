import { describe, expect, it } from 'vitest';
import { buildSessionTimeline } from '../sessionTimeline';
import type { Message, Session } from '../../../types';

function msg(overrides: Partial<Message>): Message {
  return {
    id: 'm1',
    session_id: 'parent',
    role: 'assistant',
    content: '',
    created_at: '2026-01-01T00:00:00Z',
    ...overrides,
  };
}

function child(id: string, overrides: Partial<Session> = {}): Session {
  return {
    id,
    title: id,
    model_id: 'm',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    parent_session_id: 'parent',
    kind: 'subagent',
    ...overrides,
  };
}

describe('buildSessionTimeline', () => {
  it('跳过仅承载 tool_calls 的空助手行并按顺序保留消息与工具', () => {
    const messages: Message[] = [
      msg({ id: 'u1', role: 'user', content: '帮我看看' }),
      msg({
        id: 'a1',
        role: 'assistant',
        content: '',
        tool_calls: JSON.stringify([
          { id: 'call-1', function: { name: 'calculator', arguments: '{"x":1}' } },
        ]),
      }),
      msg({
        id: 't1',
        role: 'tool',
        tool_call_id: 'call-1',
        tool_name: 'calculator',
        content: '2',
        created_at: '2026-01-01T00:00:01Z',
      }),
      msg({ id: 'a2', role: 'assistant', content: '结果是 2' }),
    ];

    const timeline = buildSessionTimeline(messages);

    expect(timeline.map((item) => item.kind)).toEqual(['message', 'tool', 'message']);
    const tool = timeline[1];
    expect(tool.kind).toBe('tool');
    if (tool.kind === 'tool') {
      expect(tool.name).toBe('calculator');
      expect(tool.args).toBe('{"x":1}');
      expect(tool.result).toBe('2');
      expect(tool.status).toBe('completed');
    }
  });

  it('兼容实时工具 envelope 并提取子代理会话 id', () => {
    const messages: Message[] = [
      msg({
        id: 't1',
        role: 'tool',
        content: JSON.stringify({
          name: 'subagent',
          args: JSON.stringify({ agent: 'explorer', prompt: '查找入口', brief: { goal: '定位入口' } }),
          result: JSON.stringify({ task_id: 'task-1', session_id: 'c1' }),
          status: 'completed',
        }),
      }),
    ];

    const timeline = buildSessionTimeline(messages, [child('c1', { running: true })]);

    expect(timeline).toHaveLength(1);
    const item = timeline[0];
    expect(item.kind).toBe('subagent');
    if (item.kind === 'subagent') {
      expect(item.agent).toBe('explorer');
      expect(item.goal).toBe('定位入口');
      expect(item.childSessionId).toBe('c1');
      expect(item.status).toBe('running');
    }
  });

  it('标记回报归属子代理卡片且不再作为独立助手消息出现', () => {
    const messages: Message[] = [
      msg({
        id: 'a1',
        role: 'assistant',
        content: '',
        tool_calls: JSON.stringify([
          { id: 'call-1', function: { name: 'subagent', arguments: '{"agent":"explorer","prompt":"查找"}' } },
        ]),
      }),
      msg({
        id: 't1',
        role: 'tool',
        tool_call_id: 'call-1',
        tool_name: 'subagent',
        content: JSON.stringify({ task_id: 'task-1', session_id: 'c1' }),
      }),
      msg({
        id: 'r1',
        role: 'assistant',
        content: '[explorer] 找到了入口',
        tool_name: 'subagent_report',
        tool_call_id: 'c1',
      }),
    ];

    const timeline = buildSessionTimeline(messages, [child('c1', { running: false })]);

    expect(timeline).toHaveLength(1);
    const item = timeline[0];
    expect(item.kind).toBe('subagent');
    if (item.kind === 'subagent') {
      expect(item.report).toBe('[explorer] 找到了入口');
      expect(item.status).toBe('completed');
    }
  });

  it('摘要按 message_end_id 插到对应消息之后，而不是固定堆在末尾', () => {
    const messages: Message[] = [
      msg({ id: 'u1', role: 'user', content: '第一轮' }),
      msg({ id: 'a1', role: 'assistant', content: '第一轮回复' }),
      msg({ id: 'u2', role: 'user', content: '第二轮' }),
      msg({ id: 'a2', role: 'assistant', content: '第二轮回复' }),
    ];
    const summaries = [
      {
        id: 's1',
        session_id: 'parent',
        message_start_id: 'u1',
        message_end_id: 'a1',
        summary: '第一轮摘要',
        key_points: null,
        original_token_count: 120,
        summary_token_count: 20,
        model_used: null,
        created_at: '2026-01-01T00:00:02Z',
      },
    ];

    const timeline = buildSessionTimeline(messages, [], summaries);

    expect(timeline.map((item) => item.kind)).toEqual([
      'message',
      'message',
      'summary',
      'message',
      'message',
    ]);
  });

  it('旧数据无标记回报按 agent 前缀回退匹配', () => {
    const messages: Message[] = [
      msg({
        id: 'a1',
        role: 'assistant',
        content: '',
        tool_calls: JSON.stringify([
          {
            id: 'call-1',
            function: { name: 'subagent', arguments: '{"agent":"explorer","prompt":"查找"}' },
          },
        ]),
      }),
      msg({
        id: 't1',
        role: 'tool',
        tool_call_id: 'call-1',
        tool_name: 'subagent',
        content: JSON.stringify({ task_id: 'task-1', session_id: 'c1' }),
      }),
      msg({ id: 'r1', role: 'assistant', content: '[explorer] 旧回报内容' }),
    ];

    const timeline = buildSessionTimeline(messages);
    const subagents = timeline.filter((item) => item.kind === 'subagent');
    expect(subagents).toHaveLength(1);
    expect(subagents[0].kind === 'subagent' && subagents[0].report).toBe('旧回报内容');
    expect(timeline.some((item) => item.kind === 'message')).toBe(false);
  });
});
