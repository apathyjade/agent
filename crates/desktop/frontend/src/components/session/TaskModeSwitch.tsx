import { useStore } from '../../store';
import type { TaskMode } from '../../types';

const MODES: Array<{ value: TaskMode; label: string; hint: string }> = [
  { value: 'auto', label: '自动', hint: '由模型选择清单或任务图' },
  { value: 'todo', label: '清单', hint: '强制线性任务清单' },
  { value: 'dag', label: 'DAG', hint: '按依赖图调度' },
];

export function TaskModeSwitch() {
  const currentSession = useStore((s) => s.currentSession);
  const setTaskMode = useStore((s) => s.setTaskMode);
  const pendingTaskMode = useStore((s) => s.pendingTaskMode);
  const setPendingTaskMode = useStore((s) => s.setPendingTaskMode);

  const mode: TaskMode = currentSession?.task_mode ?? pendingTaskMode;

  return (
    <div
      className="inline-flex items-center gap-0.5 h-7 p-0.5 rounded-lg border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800/70 text-[11px]"
      data-testid="task-mode-switch"
    >
      {MODES.map((item) => {
        const active = item.value === mode;
        return (
          <button
            key={item.value}
            type="button"
            title={item.hint}
            onClick={() => {
              if (active) return;
              if (currentSession) void setTaskMode(currentSession.id, item.value);
              else setPendingTaskMode(item.value);
            }}
            className={`px-2 py-0.5 rounded-md transition-colors ${
              active
                ? 'bg-purple-50 dark:bg-purple-900/40 text-purple-600 dark:text-purple-400 font-medium'
                : 'text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-700/60'
            }`}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}
