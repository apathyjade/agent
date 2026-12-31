import { describe, expect, it } from 'vitest';
import { buildSessionTimeline, buildTurnBlocks, groupConsecutiveTools } from '../sessionTimeline';
import type { TimelineItem, TimelineToolItem, TurnActivityItem } from '../sessionTimeline';
import type { ChildSessionInfo, Message } from '../../../types';

function toolItem(id: string, name: string, status = 'completed'): TimelineToolItem {
  return {
    kind: 'tool',
    id,
    name,
    args: '',
    result: '',
    status,
    createdAt: '2026-01-01T00:00:00Z',
  };
}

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

function child(id: string, overrides: Partial<ChildSessionInfo> = {}): ChildSessionInfo {
  return {
    id,
    title: id,
    model_id: 'm',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    parent_session_id: 'parent',
    kind: 'subagent',
    running: false,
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
          args: JSON.stringify({
            agent: 'explorer',
            prompt: '查找入口',
            brief: { goal: '定位入口' },
          }),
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

describe('groupConsecutiveTools', () => {
  it('合并连续工具项并按首次出现顺序计数与判定状态', () => {
    const items: TimelineItem[] = [
      toolItem('t1', 'read', 'completed'),
      toolItem('t2', 'grep', 'calling'),
      toolItem('t3', 'read', 'failed'),
      { kind: 'message', message: msg({ id: 'a1', role: 'assistant', content: '中间' }) },
      toolItem('t4', 'exec', 'policy_denied'),
      toolItem('t5', 'exec', 'rejected'),
    ];

    const result = groupConsecutiveTools(items);

    expect(result.map((item) => item.kind)).toEqual(['tool-group', 'message', 'tool-group']);
    const first = result[0];
    expect(first.kind === 'tool-group' && first.id).toBe('tool-group-t1');
    if (first.kind === 'tool-group') {
      expect(first.counts).toEqual([
        { name: 'read', count: 2 },
        { name: 'grep', count: 1 },
      ]);
      expect(first.status).toBe('calling');
      expect(first.calls.map((call) => call.id)).toEqual(['t1', 't2', 't3']);
    }
    const second = result[2];
    expect(second.kind === 'tool-group' && second.status).toBe('failed');
  });

  it('全部完成时状态为 completed', () => {
    const result = groupConsecutiveTools([
      toolItem('t1', 'read', 'completed'),
      toolItem('t2', 'read', 'completed'),
    ]);
    expect(result).toHaveLength(1);
    expect(result[0].kind === 'tool-group' && result[0].status).toBe('completed');
  });
});

describe('buildTurnBlocks', () => {
  it('按用户消息切轮并提取最后一条 assistant 为 finalAssistant', () => {
    const items: TimelineItem[] = [
      { kind: 'message', message: msg({ id: 'u1', role: 'user', content: '第一问' }) },
      toolItem('t1', 'read'),
      toolItem('t2', 'read'),
      { kind: 'message', message: msg({ id: 'a1', role: 'assistant', content: '中间说明' }) },
      { kind: 'summary', id: 'summary-s1', summary: '摘要', messageCount: 3, createdAt: '' },
      {
        kind: 'subagent',
        id: 'subagent-c1',
        agent: 'explorer',
        goal: 'g',
        prompt: 'p',
        status: 'completed',
        childSessionId: null,
        childSession: null,
        report: null,
        createdAt: '',
      },
      { kind: 'message', message: msg({ id: 'a2', role: 'assistant', content: '最终回答' }) },
      { kind: 'message', message: msg({ id: 'u2', role: 'user', content: '第二问' }) },
    ];

    const blocks = buildTurnBlocks(items);

    expect(blocks).toHaveLength(2);
    const first = blocks[0];
    expect(first.id).toBe('turn-u1-0');
    expect(first.user?.message.id).toBe('u1');
    expect(first.finalAssistant?.message.id).toBe('a2');
    expect(first.activity.map((item) => item.kind)).toEqual([
      'tool-group',
      'message',
      'summary',
      'subagent',
    ]);
    const group = first.activity[0] as Extract<TurnActivityItem, { kind: 'tool-group' }>;
    expect(group.counts).toEqual([{ name: 'read', count: 2 }]);

    const second = blocks[1];
    expect(second.id).toBe('turn-u2-1');
    expect(second.user?.message.id).toBe('u2');
    expect(second.finalAssistant).toBeNull();
    expect(second.activity).toEqual([]);
  });

  it('最终助手回复后跟摘要项时仍提取为 finalAssistant', () => {
    const blocks = buildTurnBlocks([
      { kind: 'message', message: msg({ id: 'u1', role: 'user', content: '问' }) },
      { kind: 'message', message: msg({ id: 'a1', role: 'assistant', content: '最终回答' }) },
      { kind: 'summary', id: 'summary-s1', summary: '摘要', messageCount: 3, createdAt: '' },
    ]);

    expect(blocks).toHaveLength(1);
    expect(blocks[0].finalAssistant?.message.id).toBe('a1');
    expect(blocks[0].activity.map((item) => item.kind)).toEqual(['summary']);
  });

  it('首个用户消息之前的项归入 user 为 null 的块，空块不产出', () => {
    const blocks = buildTurnBlocks([
      toolItem('t1', 'read'),
      { kind: 'message', message: msg({ id: 'u1', role: 'user', content: '问' }) },
    ]);

    expect(blocks).toHaveLength(2);
    expect(blocks[0].id).toBe('turn-live-0');
    expect(blocks[0].user).toBeNull();
    expect(blocks[0].activity.map((item) => item.kind)).toEqual(['tool-group']);
    expect(blocks[1].id).toBe('turn-u1-1');

    const noLive = buildTurnBlocks([
      { kind: 'message', message: msg({ id: 'u1', role: 'user', content: '问' }) },
    ]);
    expect(noLive.map((block) => block.id)).toEqual(['turn-u1-0']);
  });
});
