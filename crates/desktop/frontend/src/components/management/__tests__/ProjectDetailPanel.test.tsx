import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';

vi.mock('../../../api/management', () => ({
  listProjects: vi.fn(async () => []),
  listProjectFiles: vi.fn(async () => []),
  getProjectSessions: vi.fn(async () => []),
  getProjectChanges: vi.fn(async () => []),
  getProjectDiff: vi.fn(async () => ''),
  getProjectTree: vi.fn(async () => []),
  searchProjectFiles: vi.fn(async () => []),
  readProjectFile: vi.fn(async () => ({
    path: '',
    content: '',
    truncated: false,
    binary: false,
    size: 0,
  })),
}));

vi.mock('../../../api/session', () => ({
  getSessionTurnLogs: vi.fn(async () => []),
  getSessionTurnLog: vi.fn(async () => null),
}));

import { useStore } from '../../../store';
import { ProjectDetailPanel } from '../ProjectDetailPanel';

describe('ProjectDetailPanel', () => {
  beforeEach(() => {
    useStore.setState({
      activeProjectId: 'project-1',
      currentSession: null,
      sessionLogs: [],
      liveTurnLog: null,
      executionLogs: [],
    });
  });

  it('收起/展开按钮位于正常布局流内，不使用绝对定位', () => {
    const { container } = render(<ProjectDetailPanel />);

    expect(container.querySelector('.absolute')).toBeNull();

    fireEvent.click(screen.getByTitle('收起面板'));
    expect(screen.getByTitle('展开面板')).toBeTruthy();
    expect(container.querySelector('.absolute')).toBeNull();
  });

  it('提供四个标签并默认展示改动', async () => {
    render(<ProjectDetailPanel />);

    expect(screen.getAllByRole('tab')).toHaveLength(4);
    expect(screen.getByRole('tab', { name: '改动' }).getAttribute('aria-selected')).toBe('true');
    expect(await screen.findByText('无改动')).toBeTruthy();
  });

  it('可切换到文件、会话、输出标签', () => {
    render(<ProjectDetailPanel />);

    fireEvent.click(screen.getByRole('tab', { name: '文件' }));
    expect(screen.getByPlaceholderText('搜索文件名')).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: '会话' }));
    expect(screen.getByText('项目会话')).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: '输出' }));
    expect(screen.getByText('暂无执行输出')).toBeTruthy();
  });

  it('未挂载时发出的改动请求在重新挂载后生效', () => {
    const first = render(<ProjectDetailPanel />);
    fireEvent.click(screen.getByRole('tab', { name: '文件' }));
    expect(screen.getByRole('tab', { name: '文件' }).getAttribute('aria-selected')).toBe('true');
    first.unmount();

    useStore.getState().requestProjectChanges();
    expect(useStore.getState().projectChangesRequested).toBe(true);

    render(<ProjectDetailPanel />);
    expect(screen.getByRole('tab', { name: '改动' }).getAttribute('aria-selected')).toBe('true');
    expect(useStore.getState().projectChangesRequested).toBe(false);
  });
});
