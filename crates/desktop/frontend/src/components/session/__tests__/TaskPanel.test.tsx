import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useStore } from '../../../store';
import { TaskModeSwitch } from '../TaskModeSwitch';
import { TaskPanel } from '../TaskPanel';
import type { DagNodeStatus, Session } from '../../../types';

vi.mock('../../../api/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../../api/tauri')>();
  return {
    ...actual,
    updateSessionTaskMode: vi.fn().mockResolvedValue(undefined),
  };
});

vi.mock('../../../api/intent', () => ({
  listIntentDomains: vi.fn(),
  listIntents: vi.fn(),
}));

import { updateSessionTaskMode } from '../../../api/tauri';
import { listIntentDomains, listIntents } from '../../../api/intent';

const updateSessionTaskModeMock = vi.mocked(updateSessionTaskMode);

function makeSession(overrides: Partial<Session> = {}): Session {
  return {
    id: 'session-1',
    title: '会话',
    model_id: 'model-1',
    created_at: '',
    updated_at: '',
    task_mode: 'auto',
    ...overrides,
  };
}

describe('TaskModeSwitch', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({ currentSession: null, taskState: null, pendingTaskMode: 'auto' });
  });

  it('renders pending mode without a current session', () => {
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    expect(root.querySelector('button.bg-purple-50')?.textContent).toBe('自动');
  });

  it('stores the pending mode when there is no session', async () => {
    render(<TaskModeSwitch />);

    await userEvent.click(screen.getByTitle('强制线性任务清单'));

    expect(updateSessionTaskModeMock).not.toHaveBeenCalled();
    expect(useStore.getState().pendingTaskMode).toBe('todo');
    expect(useStore.getState().currentSession).toBeNull();
  });

  it('marks the session mode as active', () => {
    useStore.setState({ currentSession: makeSession({ task_mode: 'todo' }) });
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    const active = root.querySelector('button.bg-purple-50');
    expect(active?.textContent).toBe('清单');
  });

  it('offers auto, todo and dag modes', () => {
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    expect(Array.from(root.querySelectorAll('button')).map((b) => b.textContent)).toEqual([
      '自动',
      '清单',
      'DAG',
    ]);
  });

  it('stores pending dag mode without a session', async () => {
    render(<TaskModeSwitch />);

    await userEvent.click(screen.getByTitle('按依赖图调度'));

    expect(updateSessionTaskModeMock).not.toHaveBeenCalled();
    expect(useStore.getState().pendingTaskMode).toBe('dag');
    expect(useStore.getState().currentSession).toBeNull();
  });

  it('switches an existing session to dag mode', async () => {
    useStore.setState({
      currentSession: makeSession(),
      taskState: { kind: 'todo', todos: [{ id: 'a', content: '旧清单', status: 'pending' }] },
    });
    render(<TaskModeSwitch />);

    await userEvent.click(screen.getByTitle('按依赖图调度'));

    expect(updateSessionTaskModeMock).toHaveBeenCalledWith('session-1', 'dag');
    expect(useStore.getState().currentSession?.task_mode).toBe('dag');
    expect(useStore.getState().taskState).toBeNull();
  });

  it('marks dag as active when the session is in dag mode', () => {
    useStore.setState({ currentSession: makeSession({ task_mode: 'dag' }) });
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    expect(root.querySelector('button.bg-purple-50')?.textContent).toBe('DAG');
  });

  it('defaults to auto when the session has no task mode', () => {
    useStore.setState({ currentSession: makeSession({ task_mode: undefined }) });
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    expect(root.querySelector('button.bg-purple-50')?.textContent).toBe('自动');
  });

  it('switches mode and clears the stale task panel', async () => {
    useStore.setState({
      currentSession: makeSession(),
      taskState: { kind: 'todo', todos: [{ id: 'a', content: 'x', status: 'pending' }] },
    });
    render(<TaskModeSwitch />);

    await userEvent.click(screen.getByTitle('强制线性任务清单'));

    expect(updateSessionTaskModeMock).toHaveBeenCalledWith('session-1', 'todo');
    expect(useStore.getState().currentSession?.task_mode).toBe('todo');
    expect(useStore.getState().taskState).toBeNull();
  });

  it('does not call the API when clicking the active mode', async () => {
    useStore.setState({ currentSession: makeSession({ task_mode: 'todo' }) });
    render(<TaskModeSwitch />);

    await userEvent.click(screen.getByTitle('强制线性任务清单'));
    expect(updateSessionTaskModeMock).not.toHaveBeenCalled();
  });
});

describe('TaskPanel', () => {
  beforeEach(() => {
    useStore.setState({ taskState: null });
    vi.mocked(listIntentDomains).mockReset();
    vi.mocked(listIntents).mockReset();
    vi.mocked(listIntentDomains).mockResolvedValue([]);
    vi.mocked(listIntents).mockResolvedValue([]);
  });

  it('renders nothing without task state', () => {
    const { container } = render(<TaskPanel />);
    expect(container.firstChild).toBeNull();
  });

  it('renders the todo list with status marks', () => {
    useStore.setState({
      taskState: {
        kind: 'todo',
        todos: [
          { id: 'a', content: '先做这个', status: 'completed' },
          { id: 'b', content: '正在做', status: 'in_progress' },
          { id: 'c', content: '还没做', status: 'pending' },
        ],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务清单');
    expect(panel.textContent).toContain('3 项');
    expect(panel.textContent).toContain('[x]');
    expect(panel.textContent).toContain('[>]');
    expect(panel.textContent).toContain('[ ]');
  });

  it('falls back to the raw intent id when the intent name is unavailable', async () => {
    useStore.setState({
      taskState: {
        kind: 'todo',
        todos: [
          { id: 'a', content: '实现功能', status: 'pending', intent_id: 'dev.implement' },
          { id: 'b', content: '无标签', status: 'pending' },
        ],
      },
    });
    render(<TaskPanel />);
    expect(await screen.findByText('dev.implement')).toBeTruthy();
    expect(listIntentDomains).toHaveBeenCalled();
  });

  it('renders resolved intent names on todos and dag nodes', async () => {
    vi.mocked(listIntentDomains).mockResolvedValue([
      {
        id: 'domain-1',
        name: '程序开发',
        description: '',
        is_active: true,
        source: 'builtin',
        version: 1,
        created_at: '',
        updated_at: '',
      },
    ]);
    vi.mocked(listIntents).mockResolvedValue([
      {
        id: 'dev.implement',
        domain_id: 'domain-1',
        name: '功能实现',
        description: '',
        examples: [],
        tool_permissions: {},
        skills: [],
        mcp_servers: [],
        enabled: true,
        version: 1,
        prompt_appendix: null,
        default_subagent: null,
        model_override: null,
        max_turns: null,
        sort_order: 0,
        created_at: '',
        updated_at: '',
      },
    ]);

    useStore.setState({
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '实现功能', status: 'pending', intent_id: 'dev.implement' }],
      },
    });
    const { unmount } = render(<TaskPanel />);
    expect(await screen.findByText('功能实现')).toBeTruthy();
    expect(screen.queryByText('dev.implement')).toBeNull();
    unmount();

    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [{ id: 'n1', role: 'editor', instruction: '实现功能', intent_id: 'dev.implement' }],
      },
    });
    render(<TaskPanel />);
    expect(await screen.findByText('功能实现')).toBeTruthy();
  });

  it('renders an empty todo list for a task without todos', () => {
    useStore.setState({ taskState: { kind: 'todo' } });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务清单');
    expect(panel.textContent).toContain('0 项');
  });

  it('renders the dag view with rationale, nodes, dependencies and summaries', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        rationale: '先调研再实现',
        nodes: [
          {
            id: 'research',
            role: 'researcher',
            instruction: '调研现状',
            needs: ['dep'],
            status: 'completed',
            result: '调研结论',
          },
          {
            id: 'build',
            role: 'editor',
            instruction: '实现功能',
            needs: [],
            status: 'failed',
            error: '构建失败',
          },
        ],
        edges: [
          { from: 'dep', to: 'research' },
          { from: 'dep', to: 'research' },
        ],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务图');
    expect(panel.textContent).toContain('2 个节点');
    expect(panel.textContent).toContain('先调研再实现');
    expect(panel.textContent).toContain('research');
    expect(panel.textContent).toContain('researcher');
    expect(panel.textContent).toContain('调研现状');
    expect(screen.getByText('调研现状').className).toContain('break-words');
    expect(panel.textContent).toContain('build');
    expect(panel.textContent).toContain('editor');
    expect(panel.textContent).toContain('实现功能');
    expect(panel.textContent).toContain('依赖：dep');
    expect(panel.textContent?.match(/dep/g)).toHaveLength(1);
    expect(panel.textContent).toContain('调研结论');
    expect(panel.textContent).toContain('构建失败');
  });

  it('renders every dag node status mark', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [
          { id: 'n1', role: 'editor', instruction: '一', status: 'pending' },
          { id: 'n2', role: 'editor', instruction: '二', status: 'running' },
          { id: 'n3', role: 'editor', instruction: '三', status: 'completed' },
          { id: 'n4', role: 'editor', instruction: '四', status: 'failed' },
          { id: 'n5', role: 'editor', instruction: '五', status: 'skipped' },
        ],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('5 个节点');
    expect(panel.textContent).toContain('[ ]');
    expect(panel.textContent).toContain('[>]');
    expect(panel.textContent).toContain('[x]');
    expect(panel.textContent).toContain('[!]');
    expect(panel.textContent).toContain('[-]');
  });

  it('renders a dag task with no nodes as zero nodes', () => {
    useStore.setState({ taskState: { kind: 'dag', nodes: [], edges: [] } });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务图');
    expect(panel.textContent).toContain('0 个节点');
  });

  it('merges and dedupes dependencies derived only from edges', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [{ id: 'build', role: 'editor', instruction: '实现' }],
        edges: [
          { from: 'research', to: 'build' },
          { from: 'research', to: 'build' },
        ],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('依赖：research');
    expect(panel.textContent?.match(/research/g)).toHaveLength(1);
  });

  it('falls back to pending for an unknown dag node status', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [
          {
            id: 'n1',
            role: 'editor',
            instruction: '未知状态',
            status: 'bogus' as DagNodeStatus,
          },
        ],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('[ ]');
    expect(panel.textContent).not.toContain('undefined');
  });

  it('constrains the board body height and lets it scroll', () => {
    useStore.setState({
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '先做这个', status: 'pending' }],
      },
    });
    render(<TaskPanel />);

    const body = screen.getByTestId('task-panel-body');
    expect(body.className).toContain('max-h-');
    expect(body.className).toContain('overflow-y-auto');
  });

  it('collapses the board body and restores it on toggle', async () => {
    useStore.setState({
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '先做这个', status: 'pending' }],
      },
    });
    render(<TaskPanel />);

    expect(screen.getByTestId('task-panel-body')).toBeTruthy();
    await userEvent.click(screen.getByTestId('task-panel-toggle'));

    expect(screen.queryByTestId('task-panel-body')).toBeNull();
    expect(screen.getByTestId('task-panel').textContent).toContain('任务清单');

    await userEvent.click(screen.getByTestId('task-panel-toggle'));
    expect(screen.getByTestId('task-panel-body')).toBeTruthy();
  });

  it('keeps the dag body constrained and collapsible', async () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [{ id: 'n1', role: 'editor', instruction: '一' }],
      },
    });
    render(<TaskPanel />);

    expect(screen.getByTestId('task-panel-body').className).toContain('overflow-y-auto');

    await userEvent.click(screen.getByTestId('task-panel-toggle'));
    expect(screen.queryByTestId('task-panel-body')).toBeNull();
    expect(screen.getByTestId('task-panel').textContent).toContain('任务图');
  });
});
