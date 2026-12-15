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

  it('only offers auto and todo modes', () => {
    render(<TaskModeSwitch />);

    const root = screen.getByTestId('task-mode-switch');
    expect(Array.from(root.querySelectorAll('button')).map((b) => b.textContent)).toEqual([
      '自动',
      '清单',
    ]);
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

  it('renders an empty todo list for a task without todos', () => {
    useStore.setState({ taskState: { kind: 'todo' } });
    render(<TaskPanel />);

    const panel = screen.getByTestId('task-panel');
    expect(panel.textContent).toContain('任务清单');
    expect(panel.textContent).toContain('0 项');
  });
});
