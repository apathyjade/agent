import { useEffect, useState } from 'react';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { listIntentDomains, listIntents } from '../../api/intent';
import { useStore } from '../../store';
import type { DagNodeStatus, TaskState, TodoItem } from '../../types';

/** 看板正文的最大高度（rem）；超出部分内部滚动，避免挤占聊天区。 */
const MAX_BODY_HEIGHT = 'max-h-40';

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

/** 解析意图 id 到显示名称；找不到时回退原始 id。 */
function intentLabel(id: string, names: Record<string, string>): string {
  return names[id] ?? id;
}

/** 加载所有领域的意图名称映射；失败时返回空映射，由调用方回退 id。 */
function useIntentNames(): Record<string, string> {
  const [names, setNames] = useState<Record<string, string>>({});
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const domains = await listIntentDomains();
        const groups = await Promise.all(
          domains.map((domain) => listIntents(domain.id).catch(() => [])),
        );
        if (!alive) return;
        const next: Record<string, string> = {};
        for (const intents of groups) {
          for (const intent of intents) next[intent.id] = intent.name;
        }
        setNames(next);
      } catch {
        // 名称解析失败只影响展示，保留原始 intent_id 回退。
      }
    })();
    return () => {
      alive = false;
    };
  }, []);
  return names;
}

/** 线性清单：按数组顺序即执行顺序。 */
function TodoList({
  todos,
  intentNames,
}: {
  todos: TodoItem[];
  intentNames: Record<string, string>;
}) {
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
              {intentLabel(item.intent_id, intentNames)}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

function TodoView({
  todos,
  intentNames,
}: {
  todos: TodoItem[];
  intentNames: Record<string, string>;
}) {
  return <TodoList todos={todos} intentNames={intentNames} />;
}

type DagTaskState = Extract<TaskState, { kind: 'dag' }>;

/** 任务图：按依赖关系展示节点状态与输出摘要。 */
function DagView({
  task,
  intentNames,
}: {
  task: DagTaskState;
  intentNames: Record<string, string>;
}) {
  const nodes = task.nodes ?? [];
  const edges = task.edges ?? [];
  return (
    <>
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
                    {intentLabel(node.intent_id, intentNames)}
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
 * 看板正文限高滚动，并可收起为单行标题，避免长清单挤占聊天区。
 */
export function TaskPanel() {
  const task = useStore((s) => s.taskState);
  const intentNames = useIntentNames();
  const [collapsed, setCollapsed] = useState(false);
  if (!task) return null;

  const isDag = task.kind === 'dag';
  const title = isDag ? '任务图' : '任务清单';
  const count = isDag ? `${(task.nodes ?? []).length} 个节点` : `${(task.todos ?? []).length} 项`;

  return (
    <section
      className="mx-6 my-2 rounded-md border border-gray-200 dark:border-gray-700 px-3 py-2 bg-gray-50/60 dark:bg-gray-800/40"
      data-testid="task-panel"
    >
      <header className="flex items-center gap-2 mb-1">
        <button
          type="button"
          onClick={() => setCollapsed((c) => !c)}
          data-testid="task-panel-toggle"
          aria-expanded={!collapsed}
          title={collapsed ? '展开任务看板' : '收起任务看板'}
          className="inline-flex items-center gap-1 text-[11px] font-semibold text-gray-600 dark:text-gray-300 hover:text-purple-600 dark:hover:text-purple-400 transition-colors"
        >
          {collapsed ? <ChevronRight size={12} /> : <ChevronDown size={12} />}
          <span>{title}</span>
        </button>
        <span className="text-[10px] text-gray-400">{count}</span>
      </header>
      {!collapsed && (
        <div
          data-testid="task-panel-body"
          className={`${MAX_BODY_HEIGHT} overflow-y-auto pr-1`}
        >
          {isDag ? (
            <DagView task={task} intentNames={intentNames} />
          ) : (
            <TodoView todos={task.todos ?? []} intentNames={intentNames} />
          )}
        </div>
      )}
    </section>
  );
}
