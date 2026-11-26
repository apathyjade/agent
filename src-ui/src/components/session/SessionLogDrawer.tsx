import { History, RefreshCw, X } from 'lucide-react';
import { useStore } from '../../store';
import { SessionLogContent } from './SessionLogContent';

export function SessionLogDrawer() {
  const open = useStore((state) => state.sessionLogOpen);
  const closeSessionLog = useStore((state) => state.closeSessionLog);
  const fetchSessionLogs = useStore((state) => state.fetchSessionLogs);

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 flex justify-end">
      <div
        className="absolute inset-0 bg-black/30"
        onClick={closeSessionLog}
        aria-hidden="true"
      />
      <aside className="relative w-[480px] max-w-full h-full flex flex-col bg-white dark:bg-gray-900 border-l border-gray-200 dark:border-gray-700 shadow-xl transition-colors">
        <div className="flex items-center justify-between px-4 py-3 border-b border-gray-100 dark:border-gray-700 flex-shrink-0">
          <div className="flex items-center gap-2 text-sm font-medium text-gray-700 dark:text-gray-200">
            <History size={15} className="text-purple-500" />
            会话日志
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => void fetchSessionLogs()}
              title="刷新"
              className="p-1.5 rounded hover:bg-gray-100 dark:hover:bg-gray-800 text-gray-500 dark:text-gray-400"
            >
              <RefreshCw size={14} />
            </button>
            <button
              type="button"
              onClick={closeSessionLog}
              title="关闭"
              className="p-1.5 rounded hover:bg-gray-100 dark:hover:bg-gray-800 text-gray-500 dark:text-gray-400"
            >
              <X size={14} />
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto px-4 py-3">
          <SessionLogContent />
        </div>
      </aside>
    </div>
  );
}
