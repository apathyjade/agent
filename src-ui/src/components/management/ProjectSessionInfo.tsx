import { useEffect, useState } from 'react';
import { RefreshCw } from 'lucide-react';
import { useStore } from '../../store';
import type { TurnLogSummary } from '../../api/session';
import { formatDuration } from '../session/SessionLogContent';

const modeLabels: Record<string, string> = {
  chat: '对话',
  autonomous: '自主',
};

/** 取最近一条日志（按 started_at 倒序）的人设名。 */
function latestPersona(logs: TurnLogSummary[]): string {
  if (logs.length === 0) return '—';
  const latest = [...logs].sort((a, b) => b.started_at.localeCompare(a.started_at))[0];
  return latest.persona_name ?? '—';
}

/** 按 model_id 计数，降序取前 3。 */
function topModels(logs: TurnLogSummary[]): Array<{ model: string; count: number }> {
  const counts = new Map<string, number>();
  for (const log of logs) {
    const model = log.model_id ?? '未知';
    counts.set(model, (counts.get(model) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([model, count]) => ({ model, count }))
    .sort((a, b) => b.count - a.count)
    .slice(0, 3);
}

export function ProjectSessionInfo() {
  const currentSession = useStore((s) => s.currentSession);
  const sessionLogs = useStore((s) => s.sessionLogs);
  const fetchSessionLogs = useStore((s) => s.fetchSessionLogs);
  const [refreshing, setRefreshing] = useState(false);

  // 切换项目 / 会话后刷新日志列表
  useEffect(() => {
    void fetchSessionLogs();
  }, [currentSession?.id, fetchSessionLogs]);

  if (!currentSession) {
    return <div className="p-3 text-xs text-gray-400 dark:text-gray-500">未选择会话</div>;
  }

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      await fetchSessionLogs();
    } finally {
      setRefreshing(false);
    }
  };

  const turns = sessionLogs.length;
  const totalMs = sessionLogs.reduce((sum, log) => sum + (log.total_ms ?? 0), 0);
  const avgMs = turns > 0 ? totalMs / turns : null;
  const models = topModels(sessionLogs);

  const rows: Array<{ label: string; value: string }> = [
    { label: '标题', value: currentSession.title },
    { label: '模型', value: currentSession.model_id },
    { label: '模式', value: modeLabels[currentSession.mode ?? ''] ?? currentSession.mode ?? '—' },
    { label: '执行状态', value: currentSession.execution_status ?? '—' },
    { label: '人设', value: latestPersona(sessionLogs) },
  ];

  return (
    <div className="p-3 space-y-3">
      {/* 基本信息 */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <span className="text-xs font-medium text-gray-700 dark:text-gray-200">基本信息</span>
          <button
            type="button"
            onClick={handleRefresh}
            disabled={refreshing}
            title="刷新会话日志"
            className="p-1 rounded hover:bg-gray-100 dark:hover:bg-gray-800 text-gray-400 disabled:opacity-50"
          >
            <RefreshCw size={12} className={refreshing ? 'animate-spin' : ''} />
          </button>
        </div>
        <dl className="space-y-1">
          {rows.map((row) => (
            <div key={row.label} className="flex gap-2 text-xs">
              <dt className="w-14 flex-shrink-0 text-gray-400 dark:text-gray-500">{row.label}</dt>
              <dd className="min-w-0 flex-1 text-gray-700 dark:text-gray-200 break-words">
                {row.value}
              </dd>
            </div>
          ))}
        </dl>
      </div>

      {/* 用量汇总 */}
      <div className="space-y-1">
        <span className="text-xs font-medium text-gray-700 dark:text-gray-200">用量汇总</span>
        <div className="grid grid-cols-2 gap-1.5 text-xs">
          <div className="rounded bg-gray-50 dark:bg-gray-800 p-1.5">
            <div className="text-[10px] text-gray-400 dark:text-gray-500">回合数</div>
            <div className="text-gray-700 dark:text-gray-200">{turns}</div>
          </div>
          <div className="rounded bg-gray-50 dark:bg-gray-800 p-1.5">
            <div className="text-[10px] text-gray-400 dark:text-gray-500">总耗时</div>
            <div className="text-gray-700 dark:text-gray-200">{formatDuration(totalMs)}</div>
          </div>
          <div className="rounded bg-gray-50 dark:bg-gray-800 p-1.5">
            <div className="text-[10px] text-gray-400 dark:text-gray-500">平均耗时</div>
            <div className="text-gray-700 dark:text-gray-200">{formatDuration(avgMs)}</div>
          </div>
          <div className="rounded bg-gray-50 dark:bg-gray-800 p-1.5">
            <div className="text-[10px] text-gray-400 dark:text-gray-500">Token</div>
            <div className="text-gray-700 dark:text-gray-200">不可得</div>
          </div>
        </div>
        <p className="text-[10px] text-gray-400 dark:text-gray-500">
          当前链路无稳定 usage 数据，Token 用量不可得。
        </p>
      </div>

      {/* 模型分布 Top 3 */}
      {models.length > 0 && (
        <div className="space-y-1">
          <span className="text-xs font-medium text-gray-700 dark:text-gray-200">
            模型分布（Top 3）
          </span>
          <ul className="space-y-0.5">
            {models.map(({ model, count }) => (
              <li
                key={model}
                className="flex justify-between text-[11px] text-gray-600 dark:text-gray-300"
              >
                <span className="min-w-0 truncate">{model}</span>
                <span className="text-gray-400 dark:text-gray-500 flex-shrink-0">{`×${count}`}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
