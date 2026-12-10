import { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Button } from 'antd';
import { ChevronDown, ChevronRight, ShieldAlert } from 'lucide-react';
import { rpc } from '../../api/rpc';
import { useStore } from '../../store';
import type { ToolApprovalRequest } from '../../types';

const SUMMARY_LIMIT = 120;

/**
 * 单行审批摘要：优先取 shell 的 `command`，其次回退到参数 JSON。
 *
 * 只取第一行并截断，保证提示条不会把聊天区顶高；完整参数在「详情」里看。
 */
export function approvalSummary(request: ToolApprovalRequest): string {
  const args = request.arguments;
  const command =
    args && typeof args === 'object' && !Array.isArray(args)
      ? (args as Record<string, unknown>).command
      : undefined;
  const text =
    typeof command === 'string' && command.trim() ? command.trim() : JSON.stringify(args);
  const firstLine = (text ?? '').split('\n')[0];
  return firstLine.length > SUMMARY_LIMIT ? `${firstLine.slice(0, SUMMARY_LIMIT)}…` : firstLine;
}

/**
 * 工具审批内联提示条。
 *
 * 挂在聊天输入框上方，不遮挡、不拦截其它操作。并发请求按到达顺序排队，
 * 逐个确认；没有待确认请求时渲染为空。
 */
export function ToolApprovalBar() {
  const [queue, setQueue] = useState<ToolApprovalRequest[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [showDetails, setShowDetails] = useState(false);
  const currentSessionId = useStore((state) => state.currentSession?.id);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;

    listen<ToolApprovalRequest>('tool_approval_request', (event) => {
      setQueue((current) => [...current, event.payload]);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // 事件通道不可用时不影响其它功能。
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const current = queue[0];
  const currentId = current?.id ?? null;

  // 换到下一条请求时收起详情，避免把上一条的参数当成这一条。
  useEffect(() => {
    setShowDetails(false);
  }, [currentId]);

  const respond = useCallback(
    async (approved: boolean) => {
      if (!current || submitting) {
        return;
      }
      setSubmitting(true);
      try {
        // 审批通道在常驻 daemon，必须走 JSON-RPC。
        await rpc('tool.respond_tool_approval', { id: current.id, approved });
      } catch (err) {
        // 请求可能已失效；无论结果如何都收起当前提示，继续下一个。
        console.error('Failed to respond to tool approval:', err);
      } finally {
        setSubmitting(false);
        setQueue((rest) => rest.slice(1));
      }
    },
    [current, submitting],
  );

  if (!current) {
    return null;
  }

  return (
    <div
      data-testid="tool-approval-bar"
      className="mb-2 rounded-lg border border-amber-200 dark:border-amber-700/60 bg-amber-50 dark:bg-amber-900/20 px-3 py-2 text-sm text-gray-700 dark:text-gray-200"
    >
      <div className="flex items-start gap-2">
        <ShieldAlert size={14} className="mt-0.5 flex-shrink-0 text-amber-500" />
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex items-center gap-2">
            <code className="px-1 py-0.5 rounded bg-white/70 dark:bg-gray-800 text-[11px]">
              {current.tool_name}
            </code>
            {current.session_id && current.session_id !== currentSessionId && (
              <span className="rounded bg-purple-100 px-1 py-0.5 text-[10px] text-purple-700 dark:bg-purple-900/40 dark:text-purple-300">
                来自子代理会话
              </span>
            )}
            <span
              data-testid="approval-summary"
              className="min-w-0 flex-1 truncate font-mono text-xs text-gray-600 dark:text-gray-300"
              title={current.reason}
            >
              {approvalSummary(current)}
            </span>
            <button
              type="button"
              onClick={() => setShowDetails((value) => !value)}
              aria-label="切换参数详情"
              className="flex items-center gap-0.5 rounded px-1 py-0.5 text-[11px] text-gray-400 hover:bg-gray-100 hover:text-gray-600 dark:hover:bg-gray-700 dark:hover:text-gray-300"
            >
              {showDetails ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
              详情
            </button>
          </div>

          {showDetails && (
            <pre
              data-testid="approval-details"
              className="max-h-48 overflow-auto rounded bg-white/70 dark:bg-gray-900 p-2 text-[11px]"
            >
              {JSON.stringify(current.arguments, null, 2)}
            </pre>
          )}

          <div className="flex items-center gap-2">
            <Button size="small" danger disabled={submitting} onClick={() => respond(false)}>
              拒绝
            </Button>
            <Button
              size="small"
              type="primary"
              loading={submitting}
              onClick={() => respond(true)}
            >
              允许
            </Button>
            {queue.length > 1 && (
              <span className="text-[11px] text-gray-400">
                还有 {queue.length - 1} 个请求在排队
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
