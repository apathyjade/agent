import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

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
});
