import type { Message, Session, SessionSummary } from '../../types';

/** 子代理卡片状态；`running` 表示子会话仍有后台任务。 */
export type SubagentStatus = 'calling' | 'running' | 'completed' | 'failed' | 'stopped';

export interface TimelineMessageItem {
  kind: 'message';
  message: Message;
}

export interface TimelineToolItem {
  kind: 'tool';
  id: string;
  callId?: string;
  name: string;
  args: string;
  result: string;
  status: string;
  createdAt: string;
}

export interface TimelineSubagentItem {
  kind: 'subagent';
  id: string;
  callId?: string;
  agent: string;
  /** 一句话目标；优先取 brief.goal，其次 prompt 首行。 */
  goal: string;
  prompt: string;
  status: SubagentStatus;
  childSessionId: string | null;
  childSession: Session | null;
  report: string | null;
  createdAt: string;
}

export interface TimelineSummaryItem {
  kind: 'summary';
  id: string;
  summary: string;
  messageCount: number;
  createdAt: string;
}

export type TimelineItem =
  | TimelineMessageItem
  | TimelineToolItem
  | TimelineSubagentItem
  | TimelineSummaryItem;

/** 工具组内某工具名的调用次数。 */
export interface ToolCount {
  name: string;
  count: number;
}

/** 连续工具调用合并后的展示项。 */
export interface TimelineToolGroupItem {
  kind: 'tool-group';
  id: string;
  calls: TimelineToolItem[];
  counts: ToolCount[];
  status: 'calling' | 'failed' | 'completed';
}

export type TurnActivityItem =
  | TimelineMessageItem
  | TimelineToolItem
  | TimelineToolGroupItem
  | TimelineSubagentItem
  | TimelineSummaryItem;

/** 以一条用户消息开头的轮次块。 */
export interface TurnBlock {
  id: string;
  user: TimelineMessageItem | null;
  activity: TurnActivityItem[];
  finalAssistant: TimelineMessageItem | null;
}

interface CallInfo {
  name: string;
  args: string;
}

interface ParsedToolEnvelope {
  name: string;
  args: string;
  result: string;
  status: string;
}

/** 解析 JSON；失败返回 `null`。 */
function parseJson(raw: string): unknown {
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

function stringifyArgs(value: unknown): string {
  if (value === undefined || value === null) return '';
  if (typeof value === 'string') return value;
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

/** 解析助手行持久化的 `tool_calls`（兼容 `{id, function:{name, arguments}}` 与扁平形态）。 */
function collectToolCalls(message: Message, calls: Map<string, CallInfo>): number {
  const raw = message.tool_calls;
  if (!raw) return 0;
  const parsed = parseJson(raw);
  if (!Array.isArray(parsed)) return 0;
  let count = 0;
  for (const entry of parsed) {
    if (!entry || typeof entry !== 'object') continue;
    const item = entry as Record<string, unknown>;
    const fn = (item.function ?? item) as Record<string, unknown>;
    const name = typeof fn.name === 'string' ? fn.name : '';
    if (!name) continue;
    const id =
      typeof item.id === 'string'
        ? item.id
        : typeof item.call_id === 'string'
          ? item.call_id
          : '';
    if (id) {
      calls.set(id, { name, args: stringifyArgs(fn.arguments) });
    }
    count += 1;
  }
  return count;
}

/** 判断实时工具消息是否使用 `{name,args,result,status}` envelope。 */
function parseToolEnvelope(content: string): ParsedToolEnvelope | null {
  const parsed = parseJson(content);
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
  const obj = parsed as Record<string, unknown>;
  if (typeof obj.name !== 'string') return null;
  if (!('result' in obj) && !('status' in obj) && !('args' in obj)) return null;
  return {
    name: obj.name,
    args: stringifyArgs(obj.args),
    result: typeof obj.result === 'string' ? obj.result : stringifyArgs(obj.result),
    status: typeof obj.status === 'string' ? obj.status : 'completed',
  };
}

function parseSubagentArgs(args: string): { agent: string; prompt: string; goal: string } {
  const parsed = parseJson(args);
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    return { agent: '', prompt: args, goal: args.trim().split('\n')[0] ?? '' };
  }
  const obj = parsed as Record<string, unknown>;
  const agent = typeof obj.agent === 'string' ? obj.agent : '';
  const prompt = typeof obj.prompt === 'string' ? obj.prompt : '';
  const brief =
    obj.brief && typeof obj.brief === 'object' && !Array.isArray(obj.brief)
      ? (obj.brief as Record<string, unknown>)
      : null;
  const goal =
    (brief && typeof brief.goal === 'string' && brief.goal.trim()) ||
    prompt.trim().split('\n')[0] ||
    '';
  return { agent, prompt, goal };
}

function parseChildSessionId(result: string): string | null {
  const parsed = parseJson(result);
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
  const id = (parsed as Record<string, unknown>).session_id;
  return typeof id === 'string' && id ? id : null;
}

const LEGACY_REPORT_RE = /^\[([^\]]+)\]\s*([\s\S]*)$/;

/**
 * 把父会话消息折叠为按时间/调用顺序排列的展示项：
 * - 跳过仅承载 `tool_calls` 的空助手行；
 * - 统一实时 envelope 与历史 `tool_name` 工具行为工具卡；
 * - `subagent` 调用提升为子代理项，按 `tool_call_id = child_session_id` 吸收回报，
 *   旧数据无标记时按 `[agent_id] ` 前缀回退匹配最近未关联的子代理项。
 */
export function buildSessionTimeline(
  messages: Message[],
  childSessions: Session[] = [],
  summaries: SessionSummary[] = [],
): TimelineItem[] {
  const summariesByEnd = new Map<string, SessionSummary[]>();
  for (const summary of summaries) {
    const list = summariesByEnd.get(summary.message_end_id) ?? [];
    list.push(summary);
    summariesByEnd.set(summary.message_end_id, list);
  }
  const placedSummaries = new Set<string>();
  const summaryItemsFor = (messageId: string): TimelineItem[] => {
    const list = summariesByEnd.get(messageId);
    if (!list) return [];
    return list.map((summary) => {
      placedSummaries.add(summary.id);
      return {
        kind: 'summary',
        id: `summary-${summary.id}`,
        summary: summary.summary,
        messageCount: Math.max(3, Math.round(summary.original_token_count / 30)),
        createdAt: summary.created_at,
      };
    });
  };

  const calls = new Map<string, CallInfo>();
  const reportsByChild = new Map<string, string>();
  for (const message of messages) {
    if (message.role !== 'assistant') continue;
    if (message.tool_name === 'subagent_report' && message.tool_call_id) {
      reportsByChild.set(message.tool_call_id, message.content);
    }
  }

  const childrenById = new Map(childSessions.map((child) => [child.id, child]));
  const items: TimelineItem[] = [];

  for (const message of messages) {
    if (message.role === 'assistant') {
      if (message.tool_name === 'subagent_report') continue;
      const callCount = collectToolCalls(message, calls);
      const content = message.content ?? '';
      if (!content.trim()) continue;

      // 旧数据回报：无 tool_name 标记的 `[agent_id] 结果` 归属到尚未收报告的同类子代理。
      const legacy = LEGACY_REPORT_RE.exec(content);
      if (legacy) {
        const [, agentId, body] = legacy;
        let matched = false;
        for (let i = items.length - 1; i >= 0; i -= 1) {
          const candidate = items[i];
          if (
            candidate.kind === 'subagent' &&
            candidate.report === null &&
            candidate.agent.toLowerCase() === agentId.trim().toLowerCase()
          ) {
            candidate.report = body;
            if (candidate.status !== 'failed') candidate.status = 'completed';
            matched = true;
            break;
          }
        }
        if (matched) continue;
      }

      if (callCount > 0 && !content.trim()) continue;
      items.push({ kind: 'message', message });
      items.push(...summaryItemsFor(message.id));
      continue;
    }

    if (message.role === 'tool') {
      const envelope = parseToolEnvelope(message.content);
      const call = message.tool_call_id ? calls.get(message.tool_call_id) : undefined;
      const name = envelope?.name ?? message.tool_name ?? call?.name ?? 'tool_call';
      const args = envelope ? envelope.args : (call?.args ?? '');
      const result = envelope ? envelope.result : message.content;
      const status =
        envelope?.status ??
        (/^Tool execution error:/.test(result) ? 'failed' : 'completed');

      if (name === 'subagent') {
        const { agent, prompt, goal } = parseSubagentArgs(args);
        const childSessionId = parseChildSessionId(result);
        const childSession = childSessionId ? (childrenById.get(childSessionId) ?? null) : null;
        const report = childSessionId ? (reportsByChild.get(childSessionId) ?? null) : null;
        let subStatus: SubagentStatus;
        if (status === 'failed' || status === 'rejected' || status === 'policy_denied') {
          subStatus = 'failed';
        } else if (report) {
          subStatus = 'completed';
        } else if (status === 'calling' || childSession?.running) {
          subStatus = 'running';
        } else if (status === 'stopped') {
          subStatus = 'stopped';
        } else {
          subStatus = 'completed';
        }
        items.push({
          kind: 'subagent',
          id: `subagent-${message.tool_call_id ?? message.id}`,
          callId: message.tool_call_id ?? undefined,
          agent: agent || 'subagent',
          goal,
          prompt,
          status: subStatus,
          childSessionId,
          childSession,
          report,
          createdAt: message.created_at,
        });
        continue;
      }

      items.push({
        kind: 'tool',
        id: `tool-${message.tool_call_id ?? message.id}`,
        callId: message.tool_call_id ?? undefined,
        name,
        args,
        result,
        status,
        createdAt: message.created_at,
      });
      continue;
    }

    if (!message.content?.trim()) continue;
    items.push({ kind: 'message', message });
    items.push(...summaryItemsFor(message.id));
  }

  // 摘要区间对应消息不在当前列表时兜底展示，避免摘要丢失。
  for (const summary of summaries) {
    if (placedSummaries.has(summary.id)) continue;
    items.push({
      kind: 'summary',
      id: `summary-${summary.id}`,
      summary: summary.summary,
      messageCount: Math.max(3, Math.round(summary.original_token_count / 30)),
      createdAt: summary.created_at,
    });
  }

  return items;
}

/** 把连续的工具项合并为一个工具组，非工具项原样通过。 */
export function groupConsecutiveTools(items: TimelineItem[]): TurnActivityItem[] {
  const result: TurnActivityItem[] = [];
  let i = 0;
  while (i < items.length) {
    const item = items[i];
    if (item.kind !== 'tool') {
      result.push(item);
      i += 1;
      continue;
    }
    const calls: TimelineToolItem[] = [];
    while (i < items.length && items[i].kind === 'tool') {
      calls.push(items[i] as TimelineToolItem);
      i += 1;
    }
    const counts: ToolCount[] = [];
    const countIndex = new Map<string, number>();
    for (const call of calls) {
      const existing = countIndex.get(call.name);
      if (existing !== undefined) {
        counts[existing].count += 1;
      } else {
        countIndex.set(call.name, counts.length);
        counts.push({ name: call.name, count: 1 });
      }
    }
    let status: TimelineToolGroupItem['status'] = 'completed';
    if (calls.some((call) => call.status === 'calling')) {
      status = 'calling';
    } else if (
      calls.some(
        (call) =>
          call.status === 'failed' ||
          call.status === 'rejected' ||
          call.status === 'policy_denied',
      )
    ) {
      status = 'failed';
    }
    result.push({
      kind: 'tool-group',
      id: `tool-group-${calls[0].id}`,
      calls,
      counts,
      status,
    });
  }
  return result;
}

/** 按用户消息把时间线切分为轮次块，并提取每轮最后一条助手消息为最终回复。 */
export function buildTurnBlocks(items: TimelineItem[]): TurnBlock[] {
  const blocks: TurnBlock[] = [];
  let user: TimelineMessageItem | null = null;
  let pending: TimelineItem[] = [];

  const flush = () => {
    // 既无用户消息也无内容的空块不产出。
    if (user === null && pending.length === 0) return;
    let finalAssistant: TimelineMessageItem | null = null;
    // 尾部可能紧跟摘要项：最后一条非摘要项若为助手正文，仍应作为本轮最终回复直接可见。
    let lastNonSummary = pending.length - 1;
    while (lastNonSummary >= 0 && pending[lastNonSummary].kind === 'summary') {
      lastNonSummary -= 1;
    }
    const last = lastNonSummary >= 0 ? pending[lastNonSummary] : undefined;
    if (last && last.kind === 'message' && last.message.role === 'assistant') {
      finalAssistant = last;
      pending = [...pending.slice(0, lastNonSummary), ...pending.slice(lastNonSummary + 1)];
    }
    const id = `turn-${user?.message.id ?? 'live'}-${blocks.length}`;
    blocks.push({
      id,
      user,
      activity: groupConsecutiveTools(pending),
      finalAssistant,
    });
    user = null;
    pending = [];
  };

  for (const item of items) {
    if (item.kind === 'message' && item.message.role === 'user') {
      flush();
      user = item;
      continue;
    }
    pending.push(item);
  }
  flush();

  return blocks;
}
