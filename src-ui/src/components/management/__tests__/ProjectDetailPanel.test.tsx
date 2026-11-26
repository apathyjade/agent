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
      activePlan: null,
    });
  });

  it('收起/展开按钮位于正常布局流内，不使用绝对定位', () => {
    const { container } = render(<ProjectDetailPanel />);

    expect(container.querySelector('.absolute')).toBeNull();

    fireEvent.click(screen.getByTitle('收起面板'));
    expect(screen.getByTitle('展开面板')).toBeTruthy();
    expect(container.querySelector('.absolute')).toBeNull();
  });

  it('提供五个标签并默认展示改动', async () => {
    render(<ProjectDetailPanel />);

    expect(screen.getAllByRole('tab')).toHaveLength(5);
    expect(screen.getByRole('tab', { name: '改动' }).getAttribute('aria-selected')).toBe('true');
    expect(await screen.findByText('无改动')).toBeTruthy();
  });

  it('可切换到文件、Todo、会话、输出标签', () => {
    render(<ProjectDetailPanel />);

    fireEvent.click(screen.getByRole('tab', { name: '文件' }));
    expect(screen.getByPlaceholderText('搜索文件名')).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: 'Todo' }));
    expect(screen.getByText('当前没有执行计划')).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: '会话' }));
    expect(screen.getByText('项目会话')).toBeTruthy();

    fireEvent.click(screen.getByRole('tab', { name: '输出' }));
    expect(screen.getByText('暂无执行输出')).toBeTruthy();
  });
});
