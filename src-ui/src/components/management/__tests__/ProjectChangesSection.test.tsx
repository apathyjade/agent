import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ProjectFilePair } from '../../../api/management';

const getProjectChanges = vi.fn();
const getProjectFilePair = vi.fn();

vi.mock('../../../api/management', () => ({
  getProjectChanges: (...args: unknown[]) => getProjectChanges(...args),
  getProjectFilePair: (...args: unknown[]) => getProjectFilePair(...args),
}));

// 替身 diff 组件只回显内容对，避免在测试环境加载真实高亮实现。
vi.mock('../DiffViewer', () => ({
  DiffViewer: ({ path, pair }: { path: string; pair: ProjectFilePair }) => (
    <div data-testid="diff-viewer">
      {path}:{pair.old_content}→{pair.new_content}
    </div>
  ),
}));

import { useStore } from '../../../store';
import { ProjectChangesSection } from '../ProjectChangesSection';

/** 构造一个默认的内容对，按需覆盖字段。 */
function makePair(overrides: Partial<ProjectFilePair> = {}): ProjectFilePair {
  return {
    path: 'src/a.ts',
    old_content: 'old',
    new_content: 'new',
    binary: false,
    truncated: false,
    old_missing: false,
    new_missing: false,
    ...overrides,
  };
}

describe('ProjectChangesSection', () => {
  beforeEach(() => {
    getProjectChanges.mockReset();
    getProjectFilePair.mockReset();
    useStore.setState({ activeProjectId: 'project-1' });
  });

  it('渲染文件行与 +N/-M', async () => {
    getProjectChanges.mockResolvedValue([
      { path: 'src/b.ts', status: 'modified', staged: false, additions: 3, deletions: 1 },
      { path: 'src/a.ts', status: 'added', staged: true, additions: 5, deletions: 0 },
    ]);

    render(<ProjectChangesSection />);

    expect(await screen.findByText('a.ts')).toBeTruthy();
    expect(screen.getByText('b.ts')).toBeTruthy();
    expect(screen.getByText('+5 -0')).toBeTruthy();
    expect(screen.getByText('+3 -1')).toBeTruthy();
    expect(screen.getByText('新增')).toBeTruthy();
    expect(screen.getByText('修改')).toBeTruthy();
  });

  it('点击文件调用 getProjectFilePair 并渲染内容对', async () => {
    getProjectChanges.mockResolvedValue([
      { path: 'src/a.ts', status: 'modified', staged: false, additions: 1, deletions: 1 },
    ]);
    getProjectFilePair.mockResolvedValue(makePair());

    render(<ProjectChangesSection />);

    fireEvent.click(await screen.findByText('a.ts'));

    await waitFor(() => {
      expect(getProjectFilePair).toHaveBeenCalledWith('project-1', 'src/a.ts');
    });
    expect(await screen.findByTestId('diff-viewer')).toBeTruthy();
    expect(screen.getByTestId('diff-viewer').textContent).toBe('src/a.ts:old→new');
  });

  it('再次展开命中缓存，不重复请求', async () => {
    getProjectChanges.mockResolvedValue([
      { path: 'src/a.ts', status: 'modified', staged: false, additions: 1, deletions: 1 },
    ]);
    getProjectFilePair.mockResolvedValue(makePair());

    render(<ProjectChangesSection />);

    fireEvent.click(await screen.findByText('a.ts'));
    await screen.findByTestId('diff-viewer');

    // 收起后重新展开，应复用缓存。
    fireEvent.click(screen.getByText('a.ts'));
    fireEvent.click(screen.getByText('a.ts'));

    expect(getProjectFilePair).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('diff-viewer')).toBeTruthy();
  });

  it('按目录树分组并显示目录聚合增删行数', async () => {
    getProjectChanges.mockResolvedValue([
      { path: 'src/a.ts', status: 'modified', staged: false, additions: 5, deletions: 0 },
      { path: 'src/b.ts', status: 'modified', staged: false, additions: 3, deletions: 1 },
      { path: 'README.md', status: 'added', staged: true, additions: 1, deletions: 0 },
    ]);

    render(<ProjectChangesSection />);

    expect(await screen.findByText('src')).toBeTruthy();
    expect(screen.getByText('+8 -1')).toBeTruthy();
    expect(screen.getByText('a.ts')).toBeTruthy();
    expect(screen.getByText('README.md')).toBeTruthy();

    // 目录节点可折叠
    fireEvent.click(screen.getByText('src'));
    expect(screen.queryByText('a.ts')).toBeNull();
    fireEvent.click(screen.getByText('src'));
    expect(screen.getByText('a.ts')).toBeTruthy();
  });

  it('加载失败时显示错误与重试', async () => {
    getProjectChanges.mockResolvedValue([
      { path: 'src/a.ts', status: 'modified', staged: false, additions: 1, deletions: 0 },
    ]);
    getProjectFilePair.mockRejectedValueOnce(new Error('boom'));
    getProjectFilePair.mockResolvedValueOnce(makePair());

    render(<ProjectChangesSection />);

    fireEvent.click(await screen.findByText('a.ts'));

    expect(await screen.findByText('加载失败：boom')).toBeTruthy();
    fireEvent.click(screen.getByText('重试'));

    expect(await screen.findByTestId('diff-viewer')).toBeTruthy();
  });
});
