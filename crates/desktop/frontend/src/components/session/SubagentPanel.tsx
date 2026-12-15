import { Button, Empty, Popconfirm, Tag } from 'antd';
import { Bot, RefreshCw, Square, X } from 'lucide-react';
import { useStore } from '../../store';
import { MessageBubble } from './MessageBubble';

function formatTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

/** 父会话内的子代理抽屉：子会话列表 + 只读消息记录。 */
export function SubagentPanel() {
  const open = useStore((s) => s.subagentPanelOpen);
  const childSessions = useStore((s) => s.childSessions);
  const selectedChildSessionId = useStore((s) => s.selectedChildSessionId);
  const childMessages = useStore((s) => s.childMessages);
  const fetchChildSessions = useStore((s) => s.fetchChildSessions);
  const closeSubagentPanel = useStore((s) => s.closeSubagentPanel);
  const selectChildSession = useStore((s) => s.selectChildSession);
  const cancelChildSession = useStore((s) => s.cancelChildSession);

  if (!open) return null;

  const selected = childSessions.find((child) => child.id === selectedChildSessionId) ?? null;

  return (
    <>
      <div
        className="fixed inset-0 z-40 bg-black/30 lg:hidden"
        onClick={closeSubagentPanel}
        aria-hidden="true"
      />
      <aside
        aria-label="子代理"
        className="fixed inset-y-0 right-0 z-50 flex w-[min(90vw,760px)] flex-shrink-0 flex-col border-l border-gray-200 bg-white shadow-xl dark:border-gray-700 dark:bg-gray-900 lg:relative lg:z-auto lg:w-[760px] lg:shadow-none"
      >
        <header className="flex flex-shrink-0 items-center justify-between border-b border-gray-100 px-4 py-3 dark:border-gray-700">
          <div className="flex items-center gap-2 text-sm font-medium text-gray-700 dark:text-gray-200">
            <Bot size={15} className="text-purple-500" />
            子代理
          </div>
          <div className="flex items-center gap-1">
            <Button
              type="text"
              size="small"
              title="刷新"
              icon={<RefreshCw size={14} />}
              onClick={() => void fetchChildSessions()}
            />
            <Button
              type="text"
              size="small"
              title="关闭"
              icon={<X size={14} />}
              onClick={closeSubagentPanel}
            />
          </div>
        </header>
        <div className="flex min-h-0 flex-1">
          <div className="w-56 flex-shrink-0 overflow-y-auto border-r border-gray-100 p-2 dark:border-gray-700">
            {childSessions.length === 0 ? (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无子代理会话" />
            ) : (
              childSessions.map((child) => {
                const active = child.id === selectedChildSessionId;
                return (
                  <div
                    key={child.id}
                    onClick={() => void selectChildSession(child.id)}
                    className={`mb-1 cursor-pointer rounded-md border p-2 transition-colors ${
                      active
                        ? 'border-purple-300 bg-purple-50 dark:border-purple-700 dark:bg-purple-900/30'
                        : 'border-transparent hover:bg-gray-50 dark:hover:bg-gray-800'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span
                        className="truncate text-xs font-medium text-gray-700 dark:text-gray-200"
                        title={child.title}
                      >
                        {child.title}
                      </span>
                      {child.running ? (
                        <Tag color="processing" className="m-0">
                          运行中
                        </Tag>
                      ) : (
                        <Tag className="m-0">已结束</Tag>
                      )}
                    </div>
                    <div className="mt-1 flex items-center justify-between gap-2">
                      <span className="text-[10px] text-gray-400">
                        {formatTime(child.created_at)}
                      </span>
                      {child.running && (
                        <Popconfirm
                          title="停止这个子代理任务？"
                          onConfirm={() => void cancelChildSession(child.id)}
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
                            onClick={(e) => e.stopPropagation()}
                          />
                        </Popconfirm>
                      )}
                    </div>
                  </div>
                );
              })
            )}
          </div>
          <div className="min-w-0 flex-1 overflow-y-auto p-4">
            {selected ? (
              <>
                <div className="mb-3 border-b border-gray-100 pb-2 dark:border-gray-700">
                  <div className="text-sm font-medium text-gray-700 dark:text-gray-200">
                    {selected.title}
                  </div>
                  {selected.agent_id && (
                    <div className="text-[11px] text-gray-400">agent: {selected.agent_id}</div>
                  )}
                </div>
                {childMessages.length === 0 ? (
                  <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无消息" />
                ) : (
                  childMessages.map((message) => (
                    <MessageBubble key={message.id} message={message} />
                  ))
                )}
              </>
            ) : (
              <div className="flex h-full items-center justify-center text-xs text-gray-400">
                选择左侧子会话查看消息
              </div>
            )}
          </div>
        </div>
      </aside>
    </>
  );
}
