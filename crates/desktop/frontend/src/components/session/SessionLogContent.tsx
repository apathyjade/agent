import type { TurnLogEntry, TurnLogStage, TurnLogSummary } from '../../types';

const stageLabels: Record<TurnLogStage, string> = {
  question: '提问',
  understand: '理解',
  plan: '计划',
  confirm: '确认',
  route: '路径',
  prepare: '准备',
  execute: '执行',
  review: '评审',
  answer: '回答',
  notice: '提示',
};

const levelClasses: Record<TurnLogEntry['level'], string> = {
  info: 'bg-blue-50 text-blue-600 dark:bg-blue-900/30 dark:text-blue-400',
  warn: 'bg-amber-50 text-amber-600 dark:bg-amber-900/30 dark:text-amber-400',
  error: 'bg-red-50 text-red-600 dark:bg-red-900/30 dark:text-red-400',
};

export function formatDuration(ms: number | null | undefined): string {
  if (ms == null) return '—';
  return ms < 1000 ? `${ms}ms` : `${(ms / 1000).toFixed(1)}s`;
}

export function formatStartedAt(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function formatTime(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

function StageBadge({ stage, level }: { stage: TurnLogStage; level: TurnLogEntry['level'] }) {
  return (
    <span className={`flex-shrink-0 rounded px-1.5 py-0.5 text-[10px] ${levelClasses[level]}`}>
      {stageLabels[stage] ?? stage}
    </span>
  );
}

export function EntryTimeline({ entries }: { entries: TurnLogEntry[] }) {
  return (
    <div className="space-y-1.5">
      {entries.map((entry) => (
        <div key={`${entry.seq}-${entry.at}`} className="flex items-start gap-2 text-xs">
          <span className="w-6 flex-shrink-0 pt-0.5 text-right text-[10px] text-gray-300 dark:text-gray-600">
            {entry.seq}
          </span>
          <span className="flex-shrink-0 pt-0.5 text-[10px] text-gray-400 dark:text-gray-500">
            {formatTime(entry.at)}
          </span>
          <StageBadge stage={entry.stage} level={entry.level} />
          <div className="min-w-0 flex-1">
            <div className="flex items-baseline gap-2">
              <span className="text-gray-700 dark:text-gray-200">{entry.title}</span>
              {entry.elapsed_ms != null && (
                <span className="text-[10px] text-gray-400">
                  {formatDuration(entry.elapsed_ms)}
                </span>
              )}
            </div>
            {entry.summary && (
              <div className="break-words text-[11px] text-gray-500 dark:text-gray-400">
                {entry.summary}
              </div>
            )}
            {entry.detail != null && (
              <details className="mt-1">
                <summary className="cursor-pointer select-none text-[10px] text-gray-400 hover:text-gray-600 dark:text-gray-500 dark:hover:text-gray-300">
                  原始数据
                </summary>
                <pre className="mt-1 max-h-[240px] overflow-auto whitespace-pre-wrap rounded border border-gray-200 bg-gray-50 p-2 font-mono text-[10px] text-gray-600 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
                  {JSON.stringify(entry.detail, null, 2)}
                </pre>
              </details>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}

export function getTurnPathLabel(path: TurnLogSummary['path']): string {
  const labels: Record<TurnLogSummary['path'], string> = {
    fast: '快速回答',
    deep: '深度执行',
    planned: '计划执行',
    autonomous: '自主执行',
    unknown: '未知',
  };
  return labels[path];
}
