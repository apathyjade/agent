import { useState, memo, useCallback } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { User, Sparkles, Wrench, ChevronDown, ChevronRight, Copy, Check, Loader2, XCircle } from 'lucide-react';
import { CodeBlock } from '../common/CodeBlock';
import type { Message } from '../../types';

interface MessageBubbleProps {
  message: Message;
}

export function MessageBubble({ message }: MessageBubbleProps) {
  switch (message.role) {
    case 'user':
      return <UserMessage message={message} />;
    case 'assistant':
      return <AssistantMessage message={message} />;
    case 'system':
      return <SystemMessage message={message} />;
    case 'tool':
      return <ToolMessage message={message} />;
    default:
      return <AssistantMessage message={message} />;
  }
}

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    return d.toLocaleTimeString('zh-CN', {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  } catch {
    return '';
  }
}

const UserMessage = memo(function UserMessage({ message }: MessageBubbleProps) {
  return (
    <div className="flex justify-end">
      <div className="max-w-[85%]">
        <div className="mb-1 flex items-center justify-end gap-1.5 text-[11px] text-gray-400 dark:text-gray-500">
          <span>{formatTime(message.created_at)}</span>
          <User size={11} className="text-purple-500" />
          <span className="font-medium text-purple-600 dark:text-purple-400">你</span>
        </div>
        <div className="rounded-2xl rounded-tr-sm border border-purple-100 bg-purple-50 px-4 py-2.5 text-sm leading-relaxed text-gray-800 whitespace-pre-wrap break-words dark:border-purple-800/60 dark:bg-purple-900/30 dark:text-gray-100">
          {message.content}
        </div>
      </div>
    </div>
  );
});

const AssistantMessage = memo(function AssistantMessage({ message }: MessageBubbleProps) {
  return (
    <div className="flex gap-3">
      <div className="mt-0.5 flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-full bg-purple-100 text-purple-600 dark:bg-purple-900/50 dark:text-purple-300">
        <Sparkles size={14} />
      </div>
      <div className="min-w-0 flex-1 rounded-xl border border-gray-200/80 bg-white px-4 py-3 shadow-sm dark:border-gray-700 dark:bg-gray-800/50">
        <div className="mb-2 flex items-center gap-2 text-[11px] text-gray-400 dark:text-gray-500">
          <span className="font-semibold text-purple-600 dark:text-purple-400">Agent</span>
          <span>{formatTime(message.created_at)}</span>
          {message.tokens && <span className="ml-auto">{message.tokens} tokens</span>}
        </div>
        <div className="prose prose-sm max-w-none text-sm leading-relaxed text-gray-800 dark:prose-invert dark:text-gray-100">
          <ReactMarkdown
            remarkPlugins={[remarkGfm]}
            components={{
              pre({ children }) {
                const child = children as React.ReactElement<{
                  className?: string;
                  children?: React.ReactNode;
                }>;
                if (child?.type === 'code' && child?.props?.className) {
                  const match = /language-(\w+)/.exec(String(child.props.className));
                  if (match) {
                    return (
                      <CodeBlock
                        language={match[1]}
                        value={String(child.props.children).replace(/\n$/, '')}
                      />
                    );
                  }
                }
                return (
                  <pre className="overflow-x-auto rounded-lg border border-gray-200 bg-gray-50 p-4 text-sm text-gray-700 dark:border-gray-700 dark:bg-gray-900/60 dark:text-gray-300">
                    {children}
                  </pre>
                );
              },
              code({ className, children, ...props }) {
                return (
                  <code
                    className="rounded bg-gray-100 px-1.5 py-0.5 font-mono text-sm text-pink-600 dark:bg-gray-700 dark:text-pink-300"
                    {...props}
                  >
                    {children}
                  </code>
                );
              },
            }}
          >
            {message.content}
          </ReactMarkdown>
        </div>
      </div>
    </div>
  );
});

const SystemMessage = memo(function SystemMessage({ message }: MessageBubbleProps) {
  return (
    <div className="rounded-lg border border-amber-200 bg-amber-50 px-4 py-2.5 text-sm text-amber-800 dark:border-amber-800/60 dark:bg-amber-900/20 dark:text-amber-200">
      <div className="mb-1 flex items-center gap-2 text-[11px] font-medium text-amber-600 dark:text-amber-400">
        <span>◆</span>
        <span>System</span>
        <span className="font-normal text-amber-500/70">{formatTime(message.created_at)}</span>
      </div>
      <div className="whitespace-pre-wrap break-words">{message.content}</div>
    </div>
  );
});

function statusBadgeClass(status: string): string {
  if (status === 'completed' || status === 'success') {
    return 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-300';
  }
  if (status === 'failed' || status === 'rejected' || status === 'policy_denied') {
    return 'bg-red-100 text-red-700 dark:bg-red-900/30 dark:text-red-300';
  }
  if (status === 'stopped' || status === 'cancelled') {
    return 'bg-gray-200 text-gray-600 dark:bg-gray-700 dark:text-gray-300';
  }
  return 'bg-blue-100 text-blue-700 dark:bg-blue-900/30 dark:text-blue-300';
}

export interface ToolCallCardProps {
  name: string;
  args?: string;
  result?: string;
  status?: string;
  createdAt?: string;
}

/** 工具调用卡片：折叠展示摘要，展开查看参数与结果。 */
export function ToolCallCard({
  name,
  args = '',
  result = '',
  status,
  createdAt,
}: ToolCallCardProps) {
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);

  let prettyResult = result;
  try {
    prettyResult = JSON.stringify(JSON.parse(result), null, 2);
  } catch {
    prettyResult = result;
  }

  let prettyArgs = args;
  try {
    if (args) prettyArgs = JSON.stringify(JSON.parse(args), null, 2);
  } catch {
    prettyArgs = args;
  }

  const truncated =
    prettyResult.length > 160 ? `${prettyResult.substring(0, 160)}...` : prettyResult;

  const handleCopy = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(prettyResult);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      /* 剪贴板不可用时忽略 */
    }
  }, [prettyResult]);

  return (
    <div className="rounded-xl border border-gray-200 bg-gray-50/60 dark:border-gray-700 dark:bg-gray-800/40">
      <button
        type="button"
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs select-none"
        onClick={() => setExpanded((v) => !v)}
      >
        {status === 'calling' ? (
          <Loader2 size={13} className="animate-spin text-orange-500" />
        ) : status === 'failed' || status === 'rejected' ? (
          <XCircle size={13} className="text-red-500" />
        ) : (
          <Wrench size={13} className="text-orange-500" />
        )}
        <span className="font-medium text-orange-700 capitalize dark:text-orange-400">{name}</span>
        {status && (
          <span className={`rounded px-1.5 py-0.5 text-[10px] ${statusBadgeClass(status)}`}>
            {status}
          </span>
        )}
        {createdAt && (
          <span className="text-[11px] text-gray-400 dark:text-gray-500">
            {formatTime(createdAt)}
          </span>
        )}
        <span className="ml-auto flex items-center gap-1 text-gray-400">
          <span className="text-[11px]">{expanded ? '收起' : '展开'}</span>
          {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        </span>
      </button>
      {!expanded && (
        <div className="truncate px-3 pb-2 font-mono text-[11px] text-gray-400 dark:text-gray-500">
          {prettyArgs || truncated || '—'}
        </div>
      )}
      {expanded && (
        <div className="space-y-2 border-t border-gray-200/70 px-3 py-2.5 dark:border-gray-700">
          {prettyArgs && (
            <div>
              <div className="mb-1 font-mono text-[11px] text-gray-400 dark:text-gray-500">
                参数
              </div>
              <pre className="max-h-48 overflow-auto rounded-lg border border-gray-200 bg-white p-2.5 font-mono text-xs text-gray-700 dark:border-gray-700 dark:bg-gray-900/60 dark:text-gray-300">
                {prettyArgs}
              </pre>
            </div>
          )}
          <div className="flex items-center justify-between">
            <span className="font-mono text-[11px] text-gray-400 dark:text-gray-500">结果</span>
            <button
              type="button"
              onClick={handleCopy}
              className="flex items-center gap-1 text-[11px] text-gray-400 transition-colors hover:text-gray-600 dark:hover:text-gray-300"
            >
              {copied ? (
                <>
                  <Check size={10} className="text-green-500" /> 已复制
                </>
              ) : (
                <>
                  <Copy size={10} /> 复制
                </>
              )}
            </button>
          </div>
          <pre className="max-h-72 overflow-auto rounded-lg border border-gray-200 bg-white p-2.5 font-mono text-xs whitespace-pre-wrap text-gray-700 dark:border-gray-700 dark:bg-gray-900/60 dark:text-gray-300">
            {prettyResult}
          </pre>
        </div>
      )}
    </div>
  );
}

const ToolMessage = memo(function ToolMessage({ message }: MessageBubbleProps) {
  let parsed: { name?: string; args?: string; result?: string; status?: string } | null = null;
  try {
    const candidate = JSON.parse(message.content);
    if (candidate && typeof candidate === 'object' && typeof candidate.name === 'string') {
      parsed = candidate;
    }
  } catch {
    parsed = null;
  }

  const toolName = parsed?.name || message.tool_name || message.tool_call_id || 'tool_call';
  const resultContent = parsed?.result ?? message.content;
  const status =
    parsed?.status ??
    (/^Tool execution error:/.test(resultContent) ? 'failed' : 'completed');

  return (
    <ToolCallCard
      name={toolName}
      args={parsed?.args || ''}
      result={resultContent}
      status={status}
      createdAt={message.created_at}
    />
  );
});
