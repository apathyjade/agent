import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

// 用轻量替身替代真实 diff 组件，直接回显两侧内容。
vi.mock('react-diff-viewer-continued', () => ({
  DiffMethod: { WORDS: 'WORDS' },
  default: ({ oldValue, newValue }: { oldValue: string; newValue: string }) => (
    <div data-testid="diff-viewer">
      <pre data-side="old">{oldValue}</pre>
      <pre data-side="new">{newValue}</pre>
    </div>
  ),
}));

import { DiffViewer } from '../DiffViewer';
import type { ProjectFilePair } from '../../../api/management';

/** 构造一个默认的内容对，按需覆盖字段。 */
function makePair(overrides: Partial<ProjectFilePair> = {}): ProjectFilePair {
  return {
    path: 'src/a.ts',
    old_content: 'old line',
    new_content: 'new line',
    binary: false,
    truncated: false,
    old_missing: false,
    new_missing: false,
    ...overrides,
  };
}

describe('DiffViewer', () => {
  it('把前后内容交给 diff 组件渲染', () => {
    render(<DiffViewer path="src/a.ts" pair={makePair()} />);

    expect(screen.getByTestId('diff-viewer')).toBeTruthy();
    expect(screen.getByText('old line')).toBeTruthy();
    expect(screen.getByText('new line')).toBeTruthy();
  });

  it('二进制文件给出提示且不渲染 diff', () => {
    render(<DiffViewer path="src/logo.png" pair={makePair({ binary: true })} />);

    expect(screen.getByText('二进制文件，无法预览')).toBeTruthy();
    expect(screen.queryByTestId('diff-viewer')).toBeNull();
  });

  it('截断时顶部给出提示', () => {
    render(<DiffViewer path="src/a.ts" pair={makePair({ truncated: true })} />);

    expect(screen.getByText('文件过大，仅比较前 256KB')).toBeTruthy();
    expect(screen.getByTestId('diff-viewer')).toBeTruthy();
  });

  it('两侧都为空时提示无文本差异', () => {
    render(
      <DiffViewer path="src/a.ts" pair={makePair({ old_content: '', new_content: '' })} />,
    );

    expect(screen.getByText('无文本差异')).toBeTruthy();
    expect(screen.queryByTestId('diff-viewer')).toBeNull();
  });
});
