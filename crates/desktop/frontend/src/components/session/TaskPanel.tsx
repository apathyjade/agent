import { useStore } from '../../store';
import type { TodoItem } from '../../types';

const STATUS_MARK: Record<TodoItem['status'], string> = {
  completed: '[x]',
  in_progress: '[>]',
  pending: '[ ]',
};

const STATUS_CLASS: Record<TodoItem['status'], string> = {
  completed: 'text-emerald-600 dark:text-emerald-400 line-through',
  in_progress: 'text-purple-600 dark:text-purple-400',
  pending: 'text-gray-500 dark:text-gray-400',
};

/** 线性清单：按数组顺序即执行顺序。 */
function TodoList({ todos }: { todos: TodoItem[] }) {
  return (
    <ul className="space-y-1">
      {todos.map((item) => (
        <li key={item.id} className="flex items-start gap-2">
          <span className="font-mono text-[11px] text-gray-400 flex-shrink-0">
            {STATUS_MARK[item.status]}
          </span>
          <span className={`text-xs ${STATUS_CLASS[item.status]}`}>{item.content}</span>
        </li>
      ))}
    </ul>
  );
}

/**
 * 当前会话的任务面板。
 *
 * 没有任务状态时整块不渲染，避免占用聊天区；模式由 `TaskModeSwitch` 控制。
 */
export function TaskPanel() {
  const task = useStore((s) => s.taskState);
  if (!task) return null;

  const todos = task.todos ?? [];

  return (
    <section
      className="mx-6 my-2 rounded-md border border-gray-200 dark:border-gray-700 px-3 py-2 bg-gray-50/60 dark:bg-gray-800/40"
      data-testid="task-panel"
    >
      <header className="flex items-center gap-2 mb-1">
        <span className="text-[11px] font-semibold text-gray-600 dark:text-gray-300">任务清单</span>
        <span className="text-[10px] text-gray-400">{todos.length} 项</span>
      </header>
      <TodoList todos={todos} />
    </section>
  );
}
