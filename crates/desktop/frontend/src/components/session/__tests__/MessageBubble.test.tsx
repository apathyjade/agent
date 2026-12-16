import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ToolCallCard } from '../MessageBubble';

describe('ToolCallCard', () => {
  it('折叠态只显示单行标题，不展示参数与结果；展开后展示', async () => {
    const user = userEvent.setup();
    render(
      <ToolCallCard
        name="read_file"
        args='{"path":"a.txt"}'
        result="文件内容"
        status="completed"
        createdAt="2026-01-01T00:00:00Z"
      />,
    );

    expect(screen.getByText('read_file')).toBeTruthy();
    expect(screen.getByText('completed')).toBeTruthy();
    expect(screen.queryByText(/a\.txt/)).toBeNull();
    expect(screen.queryByText(/文件内容/)).toBeNull();

    await user.click(screen.getByRole('button'));

    expect(screen.getByText('参数')).toBeTruthy();
    expect(screen.getByText('结果')).toBeTruthy();
    expect(screen.getByText(/a\.txt/)).toBeTruthy();
    expect(screen.getByText(/文件内容/)).toBeTruthy();
  });
});
