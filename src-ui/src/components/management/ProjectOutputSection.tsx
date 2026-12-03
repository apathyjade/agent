import { useStore } from '../../store';
import { formatTime } from '../session/SessionLogContent';

/** 统一的输出行结构。 */
interface OutputRow {
  key: string;
  timestamp: string;
  level: string;
  title: string;
  message: string;
  detail?: unknown;
}

const levelStyles: Record<string, string> = {
  info: 'text-blue-600 bg-blue-50 dark:bg-blue-900/20 dark:text-blue-400',
  warn: 'text-amber-600 bg-amber-50 dark:bg-amber-900/20 dark:text-amber-400',
  error: 'text-red-600 bg-red-50 dark:bg-red-900/20 dark:text-red-400',
};

const MAX_ROWS = 100;

export function ProjectOutputSection() {
  const executionLogs = useStore((s) => s.executionLogs);
  const liveTurnLog = useStore((s) => s.liveTurnLog);

  // 合并全局执行日志与实时 execute 阶段条目
  const rows: OutputRow[] = [
    ...executionLogs.map((log, index) => ({
      key: `exec-${index}-${log.timestamp}`,
      timestamp: log.timestamp,
      level: log.level,
      title: log.step,
      message: log.message,
      detail: log.detail ?? undefined,
    })),
    ...(liveTurnLog?.entries ?? [])
      .filter((entry) => entry.stage === 'execute')
      .map((entry) => ({
        key: `live-${liveTurnLog?.turnId ?? 'turn'}-${entry.seq}`,
        timestamp: entry.at,
        level: entry.level,
        title: entry.title,
        message: entry.summary,
        detail: entry.detail,
      })),
  ].sort((a, b) => b.timestamp.localeCompare(a.timestamp));

  if (rows.length === 0) {
    return <div className="p-3 text-xs text-gray-400 dark:text-gray-500">暂无执行输出</div>;
  }

  const visible = rows.slice(0, MAX_ROWS);

  return (
    <div className="p-3 space-y-2">
      {rows.length > MAX_ROWS && (
        <div className="text-[10px] text-gray-400 dark:text-gray-500">仅显示最近 100 条</div>
      )}
      <ul className="space-y-1.5">
        {visible.map((row) => (
          <li key={row.key} className="flex items-start gap-2 text-xs">
            <span className="text-[10px] text-gray-400 dark:text-gray-500 flex-shrink-0 pt-0.5">
              {formatTime(row.timestamp)}
            </span>
            <span
              className={`px-1.5 py-0.5 rounded text-[10px] flex-shrink-0 ${levelStyles[row.level] ?? levelStyles.info}`}
            >
              {row.level}
            </span>
            <div className="min-w-0 flex-1">
              <div className="text-gray-700 dark:text-gray-200 break-words">{row.title}</div>
              {row.message && (
                <div className="text-[11px] text-gray-500 dark:text-gray-400 break-words">
                  {row.message}
                </div>
              )}
              {row.detail != null && (
                <details className="mt-1">
                  <summary className="cursor-pointer text-[10px] text-gray-400 hover:text-gray-600 dark:text-gray-500 dark:hover:text-gray-300 select-none">
                    详情
                  </summary>
                  <pre className="mt-1 p-2 max-h-[200px] overflow-auto rounded bg-gray-50 dark:bg-gray-800 border border-gray-200 dark:border-gray-700 text-[10px] font-mono text-gray-600 dark:text-gray-300 whitespace-pre-wrap">
                    {typeof row.detail === 'string'
                      ? row.detail
                      : JSON.stringify(row.detail, null, 2)}
                  </pre>
                </details>
              )}
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
