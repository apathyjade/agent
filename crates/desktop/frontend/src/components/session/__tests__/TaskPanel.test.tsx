import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useStore } from '../../../store';
import { TaskModeSwitch } from '../TaskModeSwitch';
import { TaskPanel } from '../TaskPanel';
import type { Session } from '../../../types';

vi.mock('../../../api/tauri', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../../api/tauri')>();
  return {
    ...actual,
    updateSessionTaskMode: vi.fn().mockResolvedValue(undefined),
  };
});

import { updateSessionTaskMode } from '../../../api/tauri';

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

    await userEvent.click(screen.getByTitle('强制依赖图调度'));

    expect(updateSessionTaskModeMock).not.toHaveBeenCalled();
    expect(useStore.getState().pendingTaskMode).toBe('dag');
    expect(useStore.getState().currentSession).toBeNull();
  });

  it('marks the session mode as active', () => {
    useStore.setState({ currentSession: makeSession({ task_mode: 'dag' }) });
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    const active = root.querySelector('button.bg-purple-50');
    expect(active?.textContent).toBe('DAG');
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

  it('renders DAG nodes with their dependencies', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        rationale: '两个可并行子任务',
        nodes: [
          { id: 'a', role: 'explorer', instruction: '读代码' },
          { id: 'b', role: 'editor', instruction: '改实现', needs: ['a'] },
        ],
        edges: [{ from: 'a', to: 'b' }],
      },
    });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务图');
    expect(panel.textContent).toContain('2 项');
    expect(panel.textContent).toContain('explorer');
    expect(panel.textContent).toContain('依赖：a');
    expect(panel.textContent).toContain('两个可并行子任务');
  });

  it('derives dependencies from edges as well as needs', () => {
    useStore.setState({
      taskState: {
        kind: 'dag',
        nodes: [
          { id: 'a', role: 'explorer', instruction: '读代码' },
          { id: 'b', role: 'editor', instruction: '改实现' },
        ],
        edges: [{ from: 'a', to: 'b' }],
      },
    });
    render(<TaskPanel />);

    expect(screen.getByTestId('task-panel').textContent).toContain('依赖：a');
  });
});
