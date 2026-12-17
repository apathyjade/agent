import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ToolGroupCard } from '../ToolGroupCard';
import type { TimelineToolItem } from '../sessionTimeline';

function makeCall(id: string, name: string): TimelineToolItem {
  return {
    kind: 'tool',
    id,
    callId: `call-${id}`,
    name,
    args: JSON.stringify({ path: 'a.txt' }),
    result: '秘密结果',
    status: 'completed',
    createdAt: '2026-01-01T00:00:00Z',
  };
}

describe('ToolGroupCard', () => {
  it('默认折叠只展示集合摘要，展开后显示子调用且不泄露结果', async () => {
    const user = userEvent.setup();
    render(
      <ToolGroupCard
        calls={[makeCall('t1', 'read_file'), makeCall('t2', 'read_file')]}
        counts={[{ name: 'read_file', count: 2 }]}
        status="completed"
      />,
    );

    const header = screen.getByRole('button', { name: /工具调用 2 步/ });
    expect(header.getAttribute('aria-expanded')).toBe('false');
    expect(header.textContent).toContain('read_file ×2');
    expect(screen.queryByText(/a\.txt/)).toBeNull();
    expect(screen.queryByText('秘密结果')).toBeNull();

    await user.click(header);
    expect(header.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getAllByText('read_file').length).toBeGreaterThan(0);
    expect(screen.getAllByText('completed').length).toBeGreaterThan(0);
    expect(screen.queryByText(/a\.txt/)).toBeNull();
    expect(screen.queryByText('秘密结果')).toBeNull();

    await user.click(header);
    expect(header.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByText('read_file')).toBeNull();
  });
});
