import { useStore } from '../../store';
import { formatDuration } from '../session/SessionLogContent';
import type { ExecStatus } from '../../types';

/** 步骤状态徽标：待开始灰 / 进行中蓝 / 完成绿 / 失败红 / 跳过灰。 */
const statusStyles: Record<string, { label: string; className: string }> = {
  pending: {
    label: '待开始',
    className: 'text-gray-500 bg-gray-100 dark:bg-gray-800 dark:text-gray-400',
  },
  running: {
    label: '进行中',
    className: 'text-blue-600 bg-blue-50 dark:bg-blue-900/20 dark:text-blue-400',
  },
  in_progress: {
    label: '进行中',
    className: 'text-blue-600 bg-blue-50 dark:bg-blue-900/20 dark:text-blue-400',
  },
  completed: {
    label: '完成',
    className: 'text-green-600 bg-green-50 dark:bg-green-900/20 dark:text-green-400',
  },
  done: {
    label: '完成',
    className: 'text-green-600 bg-green-50 dark:bg-green-900/20 dark:text-green-400',
  },
  failed: {
    label: '失败',
    className: 'text-red-600 bg-red-50 dark:bg-red-900/20 dark:text-red-400',
  },
  skipped: {
    label: '跳过',
    className: 'text-gray-500 bg-gray-100 dark:bg-gray-800 dark:text-gray-400',
  },
};

const executionStatusLabels: Record<ExecStatus['type'], string> = {
  idle: '空闲',
  running: '执行中',
  paused: '已暂停',
  completed: '已完成',
  failed: '失败',
  cancelled: '已取消',
};

export function ProjectTodoSection() {
  const activePlan = useStore((s) => s.activePlan);
  const planProgress = useStore((s) => s.planProgress);
  const executionStatus = useStore((s) => s.executionStatus);

  const steps = activePlan?.steps ?? [];
  if (steps.length === 0) {
    return <div className="p-3 text-xs text-gray-400 dark:text-gray-500">当前没有执行计划</div>;
  }

  const doneCount =
    planProgress?.completed_steps ?? steps.filter((s) => s.status === 'completed').length;
  const totalCount = planProgress?.total_steps ?? steps.length;
  const percent = totalCount > 0 ? Math.min(100, Math.round((doneCount / totalCount) * 100)) : 0;

  return (
    <div className="p-3 space-y-3">
      {/* 顶部进度：完成数量 + 进度条 + 执行状态 */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between text-xs">
          <span className="text-gray-600 dark:text-gray-300">
            已完成 {doneCount}/{totalCount}
          </span>
          <span className="text-[10px] text-gray-400 dark:text-gray-500">
            {executionStatusLabels[executionStatus.type]}
          </span>
        </div>
        <div className="h-1.5 rounded-full bg-gray-100 dark:bg-gray-800 overflow-hidden">
          <div
            className="h-full rounded-full bg-blue-500 transition-all"
            style={{ width: `${percent}%` }}
          />
        </div>
      </div>

      {/* 步骤列表 */}
      <ol className="space-y-2">
        {steps.map((step) => {
          const meta = statusStyles[step.status] ?? statusStyles.pending;
          return (
            <li key={step.id} className="space-y-0.5">
              <div className="flex items-start gap-1.5">
                <span
                  className={`px-1.5 py-0.5 rounded text-[10px] flex-shrink-0 ${meta.className}`}
                >
                  {meta.label}
                </span>
                <span className="flex-1 min-w-0 text-xs text-gray-700 dark:text-gray-200 break-words">
                  {step.label}
                </span>
                {step.duration_ms != null && (
                  <span className="text-[10px] text-gray-400 dark:text-gray-500 flex-shrink-0">
                    {formatDuration(step.duration_ms)}
                  </span>
                )}
              </div>
              {step.error && (
                <div
                  className="text-[10px] text-red-500 dark:text-red-400 break-words line-clamp-2"
                  title={step.error}
                >
                  {step.error.length > 80 ? `${step.error.slice(0, 80)}…` : step.error}
                </div>
              )}
            </li>
          );
        })}
      </ol>
    </div>
  );
}
