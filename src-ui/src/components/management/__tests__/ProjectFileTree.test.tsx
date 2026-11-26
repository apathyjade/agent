import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';

const getProjectTree = vi.fn();
const searchProjectFiles = vi.fn();
const readProjectFile = vi.fn();

vi.mock('../../../api/management', () => ({
  getProjectTree: (...args: unknown[]) => getProjectTree(...args),
  searchProjectFiles: (...args: unknown[]) => searchProjectFiles(...args),
  readProjectFile: (...args: unknown[]) => readProjectFile(...args),
}));

import { useStore } from '../../../store';
import { ProjectFileTree } from '../ProjectFileTree';

const tree = [
  {
    name: 'src',
    path: 'src',
    is_dir: true,
    size: 0,
    children: [
      {
        name: 'a.ts',
        path: 'src/a.ts',
        is_dir: false,
        size: 12,
        children: [],
      },
    ],
  },
];

describe('ProjectFileTree', () => {
  beforeEach(() => {
    getProjectTree.mockReset();
    searchProjectFiles.mockReset();
    readProjectFile.mockReset();
    useStore.setState({ activeProjectId: 'project-1' });
  });

  it('渲染目录树并支持目录折叠展开', async () => {
    getProjectTree.mockResolvedValue(tree);

    render(<ProjectFileTree />);

    expect(await screen.findByText('src')).toBeTruthy();
    // 默认展开一层，文件可见
    expect(screen.getByText('a.ts')).toBeTruthy();

    fireEvent.click(screen.getByText('src'));
    expect(screen.queryByText('a.ts')).toBeNull();

    fireEvent.click(screen.getByText('src'));
    expect(screen.getByText('a.ts')).toBeTruthy();
  });

  it('点击文件调用 read_project_file 并展示内容', async () => {
    getProjectTree.mockResolvedValue(tree);
    readProjectFile.mockResolvedValue({
      path: 'src/a.ts',
      content: 'const answer = 42;',
      truncated: false,
      binary: false,
      size: 18,
    });

    render(<ProjectFileTree />);

    fireEvent.click(await screen.findByText('a.ts'));

    await waitFor(() => {
      expect(readProjectFile).toHaveBeenCalledWith('project-1', 'src/a.ts');
    });
    const preview = await screen.findByTestId('file-preview');
    expect(preview.textContent).toContain('const answer = 42;');
  });

  it('输入触发防抖搜索，点击结果直接预览', async () => {
    getProjectTree.mockResolvedValue(tree);
    searchProjectFiles.mockResolvedValue([
      { path: 'lib/b.ts', name: 'b.ts', is_dir: false },
    ]);
    readProjectFile.mockResolvedValue({
      path: 'lib/b.ts',
      content: 'export const b = 1;',
      truncated: false,
      binary: false,
      size: 18,
    });

    render(<ProjectFileTree />);
    await screen.findByText('src');

    fireEvent.change(screen.getByPlaceholderText('搜索文件名'), {
      target: { value: 'b' },
    });

    await waitFor(
      () => {
        expect(searchProjectFiles).toHaveBeenCalledWith('project-1', 'b');
      },
      { timeout: 1500 },
    );

    fireEvent.click(await screen.findByText('b.ts'));

    await waitFor(() => {
      expect(readProjectFile).toHaveBeenCalledWith('project-1', 'lib/b.ts');
    });
    const preview = await screen.findByTestId('file-preview');
    expect(preview.textContent).toContain('export const b = 1;');
  });

  it('二进制与截断文件显示对应提示', async () => {
    getProjectTree.mockResolvedValue([
      {
        name: 'bin.dat',
        path: 'bin.dat',
        is_dir: false,
        size: 4,
        children: [],
      },
      {
        name: 'big.txt',
        path: 'big.txt',
        is_dir: false,
        size: 999999,
        children: [],
      },
    ]);
    readProjectFile.mockImplementation((_projectId: string, path: string) =>
      Promise.resolve(
        path === 'bin.dat'
          ? { path, content: '', truncated: false, binary: true, size: 4 }
          : { path, content: 'head', truncated: true, binary: false, size: 999999 },
      ),
    );

    render(<ProjectFileTree />);

    fireEvent.click(await screen.findByText('bin.dat'));
    expect(await screen.findByText('二进制文件，无法预览')).toBeTruthy();

    fireEvent.click(screen.getByText('big.txt'));
    expect(await screen.findByText('已截断，仅显示前 256KB')).toBeTruthy();
  });
});
