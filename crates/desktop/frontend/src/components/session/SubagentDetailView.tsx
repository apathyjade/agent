import { useEffect, useMemo, useState } from 'react';
import { Button, Empty, Popconfirm, Tag } from 'antd';
import {
  ArrowLeft,
  Bot,
  CheckCircle2,
  Loader2,
  Square,
  XCircle,
} from 'lucide-react';
import { useStore } from '../../store';
import * as api from '../../api/tauri';
import type { Session } from '../../types';
import { MessageBubble, ToolCallCard } from './MessageBubble';
import { SubagentCard } from './SubagentCard';
import { ToolGroupCard } from './ToolGroupCard';
import {
  buildSessionTimeline,
  groupConsecutiveTools,
  type TimelineSubagentItem,
} from './sessionTimeline';

export interface SubagentDetailViewProps {
  item: TimelineSubagentItem;
  backLabel: string;
  onBack: () => void;
  onOpenSubagent: (item: TimelineSubagentItem) => void;
}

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

/** 子代理子页面：替换消息流区域展示子代理完整回复链路，顶部可返回。 */
export function SubagentDetailView({
  item,
  backLabel,
  onBack,
  onOpenSubagent,
}: SubagentDetailViewProps) {
  const childSessionId = item.childSessionId;
  const childMessages = useStore((s) =>
    childSessionId ? s.childMessagesBySession[childSessionId] : undefined,
  );
  const fetchChildMessages = useStore((s) => s.fetchChildMessages);
  const cancelChildSession = useStore((s) => s.cancelChildSession);
  // 嵌套子代理的子会话列表（含运行状态）需按当前子会话单独查询，store 只缓存当前主会话的子列表。
  const [nestedChildSessions, setNestedChildSessions] = useState<Session[]>([]);

  const running = item.status === 'running' || item.status === 'calling';

  useEffect(() => {
    if (!childSessionId || childMessages !== undefined) return;
    // 拉取失败由 store 记录日志；这里吞掉 reject 避免未处理异常，页面仍可返回。
    void Promise.resolve(fetchChildMessages(childSessionId)).catch(() => {});
  }, [childSessionId, childMessages, fetchChildMessages]);

  // 运行中的子会话每 2 秒轮询一次消息，卸载或结束后停止。
  useEffect(() => {
    if (!running || !childSessionId) return;
    const timer = window.setInterval(() => {
      void Promise.resolve(fetchChildMessages(childSessionId)).catch(() => {});
    }, 2000);
    return () => window.clearInterval(timer);
  }, [running, childSessionId, fetchChildMessages]);

  useEffect(() => {
    if (!childSessionId) {
      setNestedChildSessions([]);
      return;
    }
    let cancelled = false;
    // 列表失败不影响子会话内容展示。
    api
      .listChildSessions(childSessionId)
      .then((list) => {
        if (!cancelled) setNestedChildSessions(list);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [childSessionId]);

  const timeline = useMemo(
    () =>
      groupConsecutiveTools(buildSessionTimeline(childMessages ?? [], nestedChildSessions)),
    [childMessages, nestedChildSessions],
  );

  return (
    <div className="rounded-xl border border-purple-200/80 bg-white/70 dark:border-purple-800/60 dark:bg-gray-900/40">
      <div className="flex items-center gap-2 border-b border-purple-200/70 px-3.5 py-2.5 dark:border-purple-800/50">
        <button
          type="button"
          aria-label={backLabel}
          onClick={onBack}
          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs text-purple-700 hover:bg-purple-100/60 dark:text-purple-300 dark:hover:bg-purple-900/30"
        >
          <ArrowLeft size={14} />
          <span>{backLabel}</span>
        </button>
        <span className="flex h-6 w-6 flex-shrink-0 items-center justify-center rounded-lg bg-purple-100 text-purple-600 dark:bg-purple-900/50 dark:text-purple-300">
          <Bot size={14} />
        </span>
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
        {running && childSessionId && (
          <div className="ml-auto">
            <Popconfirm
              title="停止这个子代理任务？"
              onConfirm={() => void cancelChildSession(childSessionId)}
              okText="停止"
              cancelText="取消"
              okButtonProps={{ danger: true, size: 'small' }}
              cancelButtonProps={{ size: 'small' }}
            >
              <Button type="text" size="small" danger title="停止任务" icon={<Square size={12} />} />
            </Popconfirm>
          </div>
        )}
      </div>

      <div className="space-y-3 px-3.5 py-3">
        {item.goal && (
          <div>
            <div className="mb-1 text-[11px] font-medium text-purple-600 dark:text-purple-400">
              任务目标
            </div>
            <div className="rounded-lg border border-purple-100 bg-white px-3 py-2 text-xs leading-relaxed break-words whitespace-pre-wrap text-gray-700 dark:border-purple-900/50 dark:bg-gray-900/60 dark:text-gray-200">
              {item.goal}
            </div>
          </div>
        )}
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
            <div className="text-xs text-gray-400 dark:text-gray-500">子会话尚未创建</div>
          ) : childMessages === undefined ? (
            <div className="flex items-center gap-1.5 text-xs text-gray-400 dark:text-gray-500">
              <Loader2 size={12} className="animate-spin" />
              加载中...
            </div>
          ) : childMessages.length === 0 ? (
            <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无消息" />
          ) : (
            <div className="space-y-2.5">
              {timeline.map((entry) => {
                if (entry.kind === 'message') {
                  return <MessageBubble key={entry.message.id} message={entry.message} />;
                }
                if (entry.kind === 'tool-group') {
                  return (
                    <ToolGroupCard
                      key={entry.id}
                      calls={entry.calls}
                      counts={entry.counts}
                      status={entry.status}
                    />
                  );
                }
                if (entry.kind === 'tool') {
                  return (
                    <ToolCallCard
                      key={entry.id}
                      name={entry.name}
                      args={entry.args}
                      result={entry.result}
                      status={entry.status}
                      createdAt={entry.createdAt}
                    />
                  );
                }
                if (entry.kind === 'subagent') {
                  return <SubagentCard key={entry.id} item={entry} onOpen={onOpenSubagent} />;
                }
                return null;
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
