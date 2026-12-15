import { useEffect, useState } from 'react';
import { Button, Empty, Popconfirm, Tag } from 'antd';
import { Bot, CheckCircle2, ChevronDown, ChevronRight, Loader2, Square, XCircle } from 'lucide-react';
import { useStore } from '../../store';
import { MessageBubble } from './MessageBubble';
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

function stripAgentPrefix(report: string): string {
  return report.replace(/^\[[^\]]+\]\s*/, '');
}

/** 主消息流内的子代理卡片：状态、目标、停止、展开子会话记录与最终回报。 */
export function SubagentCard({ item }: { item: TimelineSubagentItem }) {
  const [expanded, setExpanded] = useState(false);
  const childMessages = useStore((s) =>
    item.childSessionId ? s.childMessagesBySession[item.childSessionId] : undefined,
  );
  const fetchChildMessages = useStore((s) => s.fetchChildMessages);
  const cancelChildSession = useStore((s) => s.cancelChildSession);

  const running = item.status === 'running' || item.status === 'calling';
  const childSessionId = item.childSessionId;

  useEffect(() => {
    if (!expanded || !childSessionId || childMessages) return;
    void fetchChildMessages(childSessionId);
  }, [expanded, childSessionId, childMessages, fetchChildMessages]);

  const handleToggle = () => setExpanded((v) => !v);

  return (
    <div className="rounded-xl border border-purple-200/80 bg-purple-50/40 px-3.5 py-2.5 dark:border-purple-800/60 dark:bg-purple-950/20">
      <div className="flex items-start gap-2.5">
        <div className="mt-0.5 flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-lg bg-purple-100 text-purple-600 dark:bg-purple-900/50 dark:text-purple-300">
          <Bot size={15} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="font-semibold text-purple-700 dark:text-purple-300">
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
              )}
              <button
                type="button"
                onClick={handleToggle}
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-gray-500 hover:bg-purple-100/60 dark:text-gray-400 dark:hover:bg-purple-900/30"
                aria-expanded={expanded}
              >
                {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                {expanded ? '收起' : '展开子会话'}
              </button>
            </div>
          </div>
          {item.goal && (
            <div className="mt-1 line-clamp-2 text-xs leading-relaxed text-gray-600 dark:text-gray-300">
              {item.goal}
            </div>
          )}
        </div>
      </div>

      {expanded && (
        <div className="mt-3 space-y-3 border-t border-purple-200/70 pt-3 dark:border-purple-800/50">
          {item.report !== null && (
            <div>
              <div className="mb-1 text-[11px] font-medium text-purple-600 dark:text-purple-400">
                最终回报
              </div>
              <div className="rounded-lg border border-purple-100 bg-white px-3 py-2 text-sm leading-relaxed whitespace-pre-wrap text-gray-700 dark:border-purple-900/50 dark:bg-gray-900/60 dark:text-gray-200">
                {stripAgentPrefix(item.report)}
              </div>
            </div>
          )}
          <div>
            <div className="mb-1.5 flex items-center gap-2 text-[11px] font-medium text-purple-600 dark:text-purple-400">
              <span>子会话记录</span>
              {item.childSession?.title && (
                <span className="truncate font-normal text-gray-400 dark:text-gray-500">
                  {item.childSession.title}
                </span>
              )}
              {childMessages && <Tag className="m-0">{childMessages.length} 条</Tag>}
            </div>
            {!childSessionId ? (
              <div className="text-xs text-gray-400 dark:text-gray-500">
                子会话尚未创建
              </div>
            ) : childMessages === undefined ? (
              <div className="flex items-center gap-1.5 text-xs text-gray-400 dark:text-gray-500">
                <Loader2 size={12} className="animate-spin" />
                加载中...
              </div>
            ) : childMessages.length === 0 ? (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无消息" />
            ) : (
              <div className="space-y-2.5">
                {childMessages.map((message) => (
                  <MessageBubble key={message.id} message={message} />
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
