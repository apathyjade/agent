import { useStore } from '../../store';
import type { DagNode, TaskState, TodoItem } from '../../types';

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

/** DAG：按拓扑层展示，`needs` 已在后端校验过无环。 */
function DagGraph({
  nodes,
  edges,
}: {
  nodes: DagNode[];
  edges: Array<{ from: string; to: string }>;
}) {
  const upstream = new Map<string, string[]>();
  for (const node of nodes) {
    upstream.set(node.id, [...(node.needs ?? [])]);
  }
  for (const edge of edges) {
    const list = upstream.get(edge.to);
    if (list && !list.includes(edge.from)) list.push(edge.from);
  }

  return (
    <ul className="space-y-1">
      {nodes.map((node) => {
        const needs = upstream.get(node.id) ?? [];
        return (
          <li key={node.id} className="flex items-start gap-2">
            <span className="px-1 rounded bg-gray-100 dark:bg-gray-800 text-[10px] text-gray-500 dark:text-gray-400 flex-shrink-0">
              {node.role}
            </span>
            <div className="min-w-0">
              <div className="text-xs text-gray-700 dark:text-gray-300 truncate">
                {node.instruction}
              </div>
              {needs.length > 0 && (
                <div className="text-[10px] text-gray-400 dark:text-gray-500">
                  依赖：{needs.join(' · ')}
                </div>
              )}
            </div>
          </li>
        );
      })}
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

  const title = task.kind === 'todo' ? '任务清单' : '任务图';
  const count = task.kind === 'todo' ? (task.todos?.length ?? 0) : (task.nodes?.length ?? 0);

  return (
    <section
      className="mx-6 my-2 rounded-md border border-gray-200 dark:border-gray-700 px-3 py-2 bg-gray-50/60 dark:bg-gray-800/40"
      data-testid="task-panel"
    >
      <header className="flex items-center gap-2 mb-1">
        <span className="text-[11px] font-semibold text-gray-600 dark:text-gray-300">{title}</span>
        <span className="text-[10px] text-gray-400">{count} 项</span>
        {task.kind === 'dag' && task.rationale && (
          <span
            className="text-[10px] text-gray-400 truncate max-w-[320px]"
            title={task.rationale}
          >
            {task.rationale}
          </span>
        )}
      </header>
      {renderBody(task)}
    </section>
  );
}

function renderBody(task: TaskState) {
  if (task.kind === 'todo') {
    return <TodoList todos={task.todos ?? []} />;
  }
  return <DagGraph nodes={task.nodes ?? []} edges={task.edges ?? []} />;
}
