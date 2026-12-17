import { memo, useState } from 'react';
import {
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  FileText,
  Loader2,
  XCircle,
} from 'lucide-react';
import { MessageBubble, ToolCallCard } from './MessageBubble';
import { SubagentCard } from './SubagentCard';
import { ToolGroupCard } from './ToolGroupCard';
import type { TimelineSubagentItem, TurnActivityItem } from './sessionTimeline';

export const SummaryDivider = memo(function SummaryDivider({
  summary,
  messageCount,
}: {
  summary: string;
  messageCount: number;
}) {
  const [expanded, setExpanded] = useState(false);
  return (
    <div className="rounded-xl border border-amber-200/70 bg-amber-50/60 dark:border-amber-800/50 dark:bg-amber-900/10">
      <button
        type="button"
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs select-none"
        onClick={() => setExpanded((v) => !v)}
      >
        <FileText size={12} className="text-amber-500" />
        <span className="font-medium text-amber-600 dark:text-amber-400">摘要</span>
        <span className="text-gray-400">{messageCount} messages compressed</span>
        <span className="ml-auto text-gray-400">{expanded ? '收起' : '展开'}</span>
      </button>
      {expanded && (
        <div className="border-t border-amber-200/60 px-3 py-2 text-xs leading-relaxed text-gray-600 dark:border-amber-800/40 dark:text-gray-300">
          {summary}
        </div>
      )}
    </div>
  );
});

export interface TurnActivityProps {
  items: TurnActivityItem[];
  active?: boolean;
  activeLabel?: string;
  onOpenSubagent: (item: TimelineSubagentItem) => void;
}

function hasFailure(items: TurnActivityItem[]): boolean {
  return items.some((item) => {
    if (item.kind === 'tool-group') return item.status === 'failed';
    if (item.kind === 'tool') {
      return (
        item.status === 'failed' ||
        item.status === 'rejected' ||
        item.status === 'policy_denied'
      );
    }
    if (item.kind === 'subagent') return item.status === 'failed';
    return false;
  });
}

/** 汇总本轮步骤数、工具计数（按工具名首次出现顺序）与子代理数。 */
function summarize(items: TurnActivityItem[]): { steps: number; text: string } {
  let steps = 0;
  let subagents = 0;
  const counts = new Map<string, number>();
  const addCount = (name: string, count: number) => {
    counts.set(name, (counts.get(name) ?? 0) + count);
  };
  for (const item of items) {
    if (item.kind === 'tool-group') {
      steps += item.calls.length;
      for (const c of item.counts) addCount(c.name, c.count);
    } else if (item.kind === 'tool') {
      steps += 1;
      addCount(item.name, 1);
    } else if (item.kind === 'subagent') {
      subagents += 1;
    }
  }
  const parts = [`${steps} 个步骤`];
  for (const [name, count] of counts) parts.push(`${name} ×${count}`);
  if (subagents > 0) parts.push(`subagent ×${subagents}`);
  return { steps, text: parts.join(' · ') };
}

/** 单轮活动聚合区：折叠展示摘要，展开按顺序渲染消息、工具组、子代理与摘要。 */
export function TurnActivity({
  items,
  active = false,
  activeLabel,
  onOpenSubagent,
}: TurnActivityProps) {
  const [expanded, setExpanded] = useState(false);
  const failed = hasFailure(items);
  const { text: summaryText } = summarize(items);
  const label = active ? (activeLabel ?? '思考中…') : failed ? '本轮有失败步骤' : '本轮活动';

  return (
    <div className="rounded-xl border border-gray-200 bg-white/70 dark:border-gray-700 dark:bg-gray-900/40">
      <button
        type="button"
        aria-expanded={expanded}
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs select-none"
        onClick={() => setExpanded((v) => !v)}
      >
        {active ? (
          <Loader2 size={13} className="animate-spin text-purple-500" />
        ) : failed ? (
          <XCircle size={13} className="text-red-500" />
        ) : (
          <CheckCircle2 size={13} className="text-green-500" />
        )}
        <span className="font-medium text-gray-600 dark:text-gray-300">{label}</span>
        <span className="truncate text-[11px] text-gray-400 dark:text-gray-500">
          {summaryText}
        </span>
        <span className="ml-auto flex flex-shrink-0 items-center gap-1 text-gray-400">
          <span className="text-[11px]">{expanded ? '收起' : '展开'}</span>
          {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        </span>
      </button>
      {expanded && (
        <div className="space-y-2 border-t border-gray-200/70 px-3 py-2.5 dark:border-gray-700">
          {items.map((item) => {
            if (item.kind === 'message') {
              return <MessageBubble key={item.message.id} message={item.message} />;
            }
            if (item.kind === 'tool-group') {
              return (
                <ToolGroupCard
                  key={item.id}
                  calls={item.calls}
                  counts={item.counts}
                  status={item.status}
                />
              );
            }
            if (item.kind === 'tool') {
              return (
                <ToolCallCard
                  key={item.id}
                  name={item.name}
                  args={item.args}
                  result={item.result}
                  status={item.status}
                  createdAt={item.createdAt}
                />
              );
            }
            if (item.kind === 'subagent') {
              return <SubagentCard key={item.id} item={item} onOpen={onOpenSubagent} />;
            }
            return (
              <SummaryDivider
                key={item.id}
                summary={item.summary}
                messageCount={item.messageCount}
              />
            );
          })}
        </div>
      )}
    </div>
  );
}
