import { useEffect, useState } from 'react';
import { ChevronDown, ChevronUp, Loader2, Terminal } from 'lucide-react';
import { useStore } from '../../store';
import { subscribeShellProcessChanged } from '../../store/shellProcessSlice';
import type { ShellProcessInfo } from '../../api/shellProcess';

/** 会话后台进程入口：只显示本会话运行中的 shell 进程，展开可手动关闭。 */
export function SessionShellProcessBar() {
  const processes = useStore((s) => s.processes);
  const loadProcesses = useStore((s) => s.loadProcesses);
  const killProcess = useStore((s) => s.killProcess);
  const currentSessionId = useStore((s) => s.currentSession?.id);
  const [expanded, setExpanded] = useState(false);
  const [pendingId, setPendingId] = useState<string | null>(null);

  useEffect(() => {
    void loadProcesses();
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void subscribeShellProcessChanged(() => {
      void loadProcesses();
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        console.error('subscribe shell_process_changed failed:', err);
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [loadProcesses]);

  // 进程归属会话：只保留本会话、运行中的条目，按启动时间排序。
  const running: ShellProcessInfo[] = processes
    .filter((p) => p.session_id === currentSessionId && p.status.state === 'running')
    .sort((a, b) => a.started_at_ms - b.started_at_ms);

  if (!currentSessionId || running.length === 0) return null;

  const handleKill = async (id: string) => {
    setPendingId(id);
    try {
      await killProcess(id);
    } finally {
      setPendingId(null);
    }
  };

  return (
    <div className="mb-2 text-xs">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
        className="inline-flex items-center gap-1.5 px-1.5 py-0.5 rounded text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors"
      >
        <Terminal size={11} />
        后台进程
        <span className="rounded-full bg-emerald-100 dark:bg-emerald-900/40 px-1.5 text-[10px] text-emerald-700 dark:text-emerald-300">
          {running.length}
        </span>
        {expanded ? <ChevronDown size={11} /> : <ChevronUp size={11} />}
      </button>
      {expanded && (
        <ul className="mt-1 space-y-1">
          {running.map((p) => (
            <li
              key={p.id}
              className="flex items-center gap-2 rounded border border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/60 px-2 py-1"
            >
              <Terminal size={11} className="flex-shrink-0 text-gray-400" />
              <span
                className="flex-1 truncate font-mono text-[11px] text-gray-600 dark:text-gray-300"
                title={p.command}
              >
                {p.command}
              </span>
              <span className="flex-shrink-0 text-[10px] text-gray-400">
                {p.pid ?? '-'}
              </span>
              <button
                type="button"
                disabled={pendingId === p.id}
                onClick={() => void handleKill(p.id)}
                className="flex-shrink-0 rounded px-1.5 py-0.5 text-[10px] text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-900/30 disabled:opacity-50 transition-colors"
              >
                {pendingId === p.id ? (
                  <Loader2 size={10} className="animate-spin" />
                ) : (
                  '关闭'
                )}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
