import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Profiler } from 'react';
import { act, fireEvent, render, screen } from '@testing-library/react';

vi.mock('../../../api/management', () => ({
  listProjects: vi.fn().mockResolvedValue([]),
}));

import { Sidebar } from '../Sidebar';
import { useStore } from '../../../store';

describe('Sidebar', () => {
  beforeEach(() => {
    useStore.setState({
      sessions: [
        {
          id: 'p1',
          title: '主会话',
          model_id: 'm',
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
          kind: 'primary',
        },
        {
          id: 'c1',
          title: '子会话',
          model_id: 'm',
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
          kind: 'subagent',
          parent_session_id: 'p1',
        },
      ],
      currentSession: null,
      activeProjectId: null,
    });
  });

  it('只显示主会话，不渲染子代理会话行', () => {
    render(<Sidebar />);

    expect(screen.getByText('主会话')).toBeTruthy();
    expect(screen.queryByText('子会话')).toBeNull();
    expect(screen.queryByText('[子代理]')).toBeNull();
  });

  it('流式内容更新不会触发 Sidebar 重渲染', async () => {
    const onRender = vi.fn();
    render(
      <Profiler id="sidebar" onRender={onRender}>
        <Sidebar />
      </Profiler>,
    );
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    onRender.mockClear();

    act(() => {
      useStore.setState({ streamingContent: '流式片段' });
    });

    expect(onRender).not.toHaveBeenCalled();
  });

  it('已归档会话提供恢复入口并调用 unarchiveSession', async () => {
    const unarchiveSession = vi.fn().mockResolvedValue(undefined);
    useStore.setState({
      sessions: [
        {
          id: 'z1',
          title: '归档会话',
          model_id: 'm',
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
          kind: 'primary',
          archived: true,
        },
      ],
      unarchiveSession,
      activeProjectId: null,
    });

    render(<Sidebar />);
    fireEvent.click(screen.getByText('已归档'));

    const restore = screen.getByTitle('恢复');
    fireEvent.click(restore);

    expect(unarchiveSession).toHaveBeenCalledWith('z1');
  });
});
