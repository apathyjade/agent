import { useStore } from '../../store';
import type { TaskMode } from '../../types';

/** 三档任务模式；顺序与后端枚举一致。 */
const MODES: Array<{ value: TaskMode; label: string; hint: string }> = [
  { value: 'auto', label: '自动', hint: '由模型选择清单或 DAG' },
  { value: 'todo', label: '清单', hint: '强制线性任务清单' },
  { value: 'dag', label: 'DAG', hint: '强制依赖图调度' },
];

/**
 * 会话任务模式切换。
 *
 * 切换只影响下一回合：进行中的回合已按启动时的模式锁定工具与提示片段。
 */
export function TaskModeSwitch() {
  const currentSession = useStore((s) => s.currentSession);
  const setTaskMode = useStore((s) => s.setTaskMode);
  const pendingTaskMode = useStore((s) => s.pendingTaskMode);
  const setPendingTaskMode = useStore((s) => s.setPendingTaskMode);

  // 无会话（欢迎页）时切换的是待生效模式，建会话后应用。
  const mode: TaskMode = currentSession?.task_mode ?? pendingTaskMode;

  return (
    <div
      className="inline-flex items-center rounded-md border border-gray-200 dark:border-gray-700 overflow-hidden text-[11px]"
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
            className={`px-2 py-0.5 transition-colors ${
              active
                ? 'bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400'
                : 'text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-800'
            }`}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}
