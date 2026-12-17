import { useStore } from '../../store';
import type { DagNodeStatus, TaskState, TodoItem } from '../../types';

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

const DAG_STATUS_MARK: Record<DagNodeStatus, string> = {
  pending: '[ ]',
  running: '[>]',
  completed: '[x]',
  failed: '[!]',
  skipped: '[-]',
};

const DAG_STATUS_CLASS: Record<DagNodeStatus, string> = {
  pending: 'text-gray-500 dark:text-gray-400',
  running: 'text-purple-600 dark:text-purple-400',
  completed: 'text-emerald-600 dark:text-emerald-400',
  failed: 'text-red-600 dark:text-red-400',
  skipped: 'text-gray-400 dark:text-gray-500 line-through',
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
          {item.intent_id && (
            <span className="rounded bg-purple-100 dark:bg-purple-900/40 px-1 text-[10px] text-purple-700 dark:text-purple-300 flex-shrink-0">
              {item.intent_id}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

function TodoView({ todos }: { todos: TodoItem[] }) {
  return (
    <>
      <header className="flex items-center gap-2 mb-1">
        <span className="text-[11px] font-semibold text-gray-600 dark:text-gray-300">任务清单</span>
        <span className="text-[10px] text-gray-400">{todos.length} 项</span>
      </header>
      <TodoList todos={todos} />
    </>
  );
}

type DagTaskState = Extract<TaskState, { kind: 'dag' }>;

/** 任务图：按依赖关系展示节点状态与输出摘要。 */
function DagView({ task }: { task: DagTaskState }) {
  const nodes = task.nodes ?? [];
  const edges = task.edges ?? [];
  return (
    <>
      <header className="flex items-center gap-2 mb-1">
        <span className="text-[11px] font-semibold text-gray-600 dark:text-gray-300">任务图</span>
        <span className="text-[10px] text-gray-400">{nodes.length} 个节点</span>
      </header>
      {task.rationale && (
        <p className="text-[11px] text-gray-500 dark:text-gray-400 mb-1 break-words">
          {task.rationale}
        </p>
      )}
      <ul className="space-y-2">
        {nodes.map((node) => {
          const status: DagNodeStatus =
            typeof node.status === 'string' &&
            Object.prototype.hasOwnProperty.call(DAG_STATUS_MARK, node.status)
              ? node.status
              : 'pending';
          const deps = Array.from(
            new Set([
              ...(node.needs ?? []),
              ...edges.filter((edge) => edge.to === node.id).map((edge) => edge.from),
            ]),
          );
          return (
            <li key={node.id} className="space-y-0.5">
              <div className="flex items-center gap-2 flex-wrap">
                <span className="font-mono text-[11px] text-gray-400 flex-shrink-0">
                  {DAG_STATUS_MARK[status]}
                </span>
                <span className="font-mono text-xs text-gray-700 dark:text-gray-200">{node.id}</span>
                <span className="rounded bg-gray-200/70 dark:bg-gray-700 px-1 text-[10px] text-gray-600 dark:text-gray-300">
                  {node.role}
                </span>
                {node.intent_id && (
                  <span className="rounded bg-purple-100 dark:bg-purple-900/40 px-1 text-[10px] text-purple-700 dark:text-purple-300">
                    {node.intent_id}
                  </span>
                )}
                <span className={`text-[11px] break-words ${DAG_STATUS_CLASS[status]}`}>
                  {node.instruction}
                </span>
              </div>
              {deps.length > 0 && (
                <div className="text-[11px] text-gray-500 dark:text-gray-400 break-words">
                  依赖：{deps.join('、')}
                </div>
              )}
              {node.result && (
                <div className="text-[11px] text-gray-500 dark:text-gray-400 break-words line-clamp-2">
                  结果：{node.result}
                </div>
              )}
              {node.error && (
                <div className="text-[11px] text-red-600 dark:text-red-400 break-words line-clamp-2">
                  错误：{node.error}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </>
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

  return (
    <section
      className="mx-6 my-2 rounded-md border border-gray-200 dark:border-gray-700 px-3 py-2 bg-gray-50/60 dark:bg-gray-800/40"
      data-testid="task-panel"
    >
      {task.kind === 'dag' ? <DagView task={task} /> : <TodoView todos={task.todos ?? []} />}
    </section>
  );
}
