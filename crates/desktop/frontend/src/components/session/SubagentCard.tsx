import { Button, Popconfirm } from 'antd';
import { Bot, CheckCircle2, ChevronRight, Loader2, Square, XCircle } from 'lucide-react';
import { useStore } from '../../store';
import type { TimelineSubagentItem } from './sessionTimeline';

function formatTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

function statusLabel(status: TimelineSubagentItem['status']): string {
  switch (status) {
    case 'calling':
    case 'running':
      return '运行中';
    case 'failed':
      return '失败';
    case 'stopped':
      return '已停止';
    default:
      return '已完成';
  }
}

/** 主消息流内的子代理状态条：只展示一行执行状态，点击进入子页面查看完整链路。 */
export function SubagentCard({
  item,
  onOpen,
}: {
  item: TimelineSubagentItem;
  onOpen: (item: TimelineSubagentItem) => void;
}) {
  const cancelChildSession = useStore((s) => s.cancelChildSession);

  const running = item.status === 'running' || item.status === 'calling';
  const childSessionId = item.childSessionId;

  return (
    <div className="rounded-xl border border-purple-200/80 bg-purple-50/40 dark:border-purple-800/60 dark:bg-purple-950/20">
      <div
        role="button"
        tabIndex={0}
        aria-label={`子代理调用记录：${item.agent}`}
        onClick={() => onOpen(item)}
        onKeyDown={(event) => {
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            onOpen(item);
          }
        }}
        className="flex cursor-pointer items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs select-none hover:bg-purple-100/50 dark:hover:bg-purple-900/20"
      >
        <div className="flex h-6 w-6 flex-shrink-0 items-center justify-center rounded-lg bg-purple-100 text-purple-600 dark:bg-purple-900/50 dark:text-purple-300">
          <Bot size={14} />
        </div>
        <span className="font-semibold text-purple-700 dark:text-purple-300">subagent</span>
        <span className="rounded bg-purple-100/80 px-1.5 py-0.5 text-[11px] text-purple-700 dark:bg-purple-900/40 dark:text-purple-200">
          {item.agent}
        </span>
        <span
          className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] ${
            running
              ? 'bg-blue-100 text-blue-700 dark:bg-blue-900/30 dark:text-blue-300'
              : item.status === 'failed'
                ? 'bg-red-100 text-red-700 dark:bg-red-900/30 dark:text-red-300'
                : 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-300'
          }`}
        >
          {running ? (
            <Loader2 size={10} className="animate-spin" />
          ) : item.status === 'failed' ? (
            <XCircle size={10} />
          ) : (
            <CheckCircle2 size={10} />
          )}
          {statusLabel(item.status)}
        </span>
        <span className="text-[11px] text-gray-400 dark:text-gray-500">
          {formatTime(item.createdAt)}
        </span>
        <div className="ml-auto flex items-center gap-1">
          {running && childSessionId && (
            <div onClick={(event) => event.stopPropagation()}>
              <Popconfirm
                title="停止这个子代理任务？"
                onConfirm={() => void cancelChildSession(childSessionId)}
                okText="停止"
                cancelText="取消"
                okButtonProps={{ danger: true, size: 'small' }}
                cancelButtonProps={{ size: 'small' }}
              >
                <Button
                  type="text"
                  size="small"
                  danger
                  title="停止任务"
                  icon={<Square size={12} />}
                />
              </Popconfirm>
            </div>
          )}
          <span className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-gray-500 dark:text-gray-400">
            查看
            <ChevronRight size={12} />
          </span>
        </div>
      </div>
    </div>
  );
}
