import { useState } from 'react';
import { ChevronDown, ChevronRight, Loader2, Wrench, XCircle } from 'lucide-react';
import { ToolCallCard } from './MessageBubble';
import type { ToolCount, TimelineToolItem } from './sessionTimeline';

export interface ToolGroupCardProps {
  calls: TimelineToolItem[];
  counts: ToolCount[];
  status: 'calling' | 'failed' | 'completed';
}

/** 连续工具调用聚合卡片：折叠展示计数摘要，展开逐个查看工具调用。 */
export function ToolGroupCard({ calls, counts, status }: ToolGroupCardProps) {
  const [expanded, setExpanded] = useState(false);
  const countText = counts.map((c) => `${c.name} ×${c.count}`).join(' · ');

  return (
    <div className="rounded-xl border border-gray-200 bg-gray-50/60 dark:border-gray-700 dark:bg-gray-800/40">
      <button
        type="button"
        aria-expanded={expanded}
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs select-none"
        onClick={() => setExpanded((v) => !v)}
      >
        {status === 'calling' ? (
          <Loader2 size={13} className="animate-spin text-orange-500" />
        ) : status === 'failed' ? (
          <XCircle size={13} className="text-red-500" />
        ) : (
          <Wrench size={13} className="text-orange-500" />
        )}
        <span className="font-medium text-orange-700 dark:text-orange-400">
          工具调用 {calls.length} 步
        </span>
        {countText && (
          <span className="truncate text-[11px] text-gray-400 dark:text-gray-500">{countText}</span>
        )}
        <span className="ml-auto flex flex-shrink-0 items-center gap-1 text-gray-400">
          <span className="text-[11px]">{expanded ? '收起' : '展开'}</span>
          {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        </span>
      </button>
      {expanded && (
        <div className="space-y-2 border-t border-gray-200/70 px-3 py-2.5 dark:border-gray-700">
          {calls.map((call) => (
            <ToolCallCard
              key={call.id}
              name={call.name}
              args={call.args}
              result={call.result}
              status={call.status}
              createdAt={call.createdAt}
            />
          ))}
        </div>
      )}
    </div>
  );
}
