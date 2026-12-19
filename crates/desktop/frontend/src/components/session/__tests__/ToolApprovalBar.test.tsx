import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ToolApprovalRequest } from '../../../types';
import { useStore } from '../../../store';

const { listeners } = vi.hoisted(() => ({
  listeners: [] as Array<(event: { payload: ToolApprovalRequest }) => void>,
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_name: string, handler: (event: unknown) => void) => {
    listeners.push(handler as (event: { payload: ToolApprovalRequest }) => void);
    return () => {};
  }),
}));

vi.mock('../../../api/rpc', () => ({ rpc: vi.fn(async () => undefined) }));

import { ToolApprovalBar, approvalSummary } from '../ToolApprovalBar';
import { rpc } from '../../../api/rpc';

function request(overrides: Partial<ToolApprovalRequest> = {}): ToolApprovalRequest {
  return {
    id: 'call-1',
    tool_name: 'shell',
    arguments: { command: 'cargo make rust-test' },
    reason: 'This tool call may modify data and needs confirmation',
    ...overrides,
  };
}

async function emit(payload: ToolApprovalRequest) {
  await act(async () => {
    for (const handler of listeners) {
      handler({ payload });
    }
  });
}

let unlistenApproval: (() => void) | null = null;

beforeEach(() => {
  listeners.length = 0;
  vi.mocked(rpc).mockReset();
  vi.mocked(rpc).mockImplementation(async () => undefined);
  useStore.setState({ approvalQueue: [], approvalSubmitting: false });
  unlistenApproval = useStore.getState().initApprovalListeners();
});

afterEach(() => {
  unlistenApproval?.();
  unlistenApproval = null;
});

describe('approvalSummary', () => {
  it('优先展示 shell 命令的第一行', () => {
    expect(approvalSummary(request({ arguments: { command: 'echo a\necho b' } }))).toBe('echo a');
  });

  it('没有 command 时退回参数 JSON，并截断过长内容', () => {
    const summary = approvalSummary(request({ arguments: { path: 'a'.repeat(200) } }));
    expect(summary.startsWith('{"path":"aaa')).toBe(true);
    expect(summary.endsWith('…')).toBe(true);
  });
});

describe('ToolApprovalBar', () => {
  it('没有待确认请求时不渲染', () => {
    render(<ToolApprovalBar />);
    expect(screen.queryByTestId('tool-approval-bar')).toBeNull();
  });

  it('收到事件后展示工具名与单行摘要', async () => {
    render(<ToolApprovalBar />);
    await emit(request());

    expect(screen.getByTestId('tool-approval-bar')).toBeTruthy();
    expect(screen.getByText('shell')).toBeTruthy();
    expect(screen.getByTestId('approval-summary').textContent).toContain('cargo make rust-test');
  });

  it('允许后走 rpc 并收起提示条', async () => {
    render(<ToolApprovalBar />);
    await emit(request());

    await userEvent.click(screen.getByRole('button', { name: /允\s*许/ }));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('tool.respond_tool_approval', {
      id: 'call-1',
      approved: true,
    });
    await waitFor(() => expect(screen.queryByTestId('tool-approval-bar')).toBeNull());
  });

  it('拒绝后同样出队', async () => {
    render(<ToolApprovalBar />);
    await emit(request());

    await userEvent.click(screen.getByRole('button', { name: /拒\s*绝/ }));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('tool.respond_tool_approval', {
      id: 'call-1',
      approved: false,
    });
    await waitFor(() => expect(screen.queryByTestId('tool-approval-bar')).toBeNull());
  });

  it('并发请求按到达顺序排队并显示剩余数量', async () => {
    render(<ToolApprovalBar />);
    await emit(request({ id: 'call-1' }));
    await emit(request({ id: 'call-2', arguments: { command: 'npm test' } }));

    expect(screen.getByText('还有 1 个请求在排队')).toBeTruthy();
    expect(screen.getByTestId('approval-summary').textContent).toContain('cargo make rust-test');

    await userEvent.click(screen.getByRole('button', { name: /允\s*许/ }));
    await waitFor(() =>
      expect(screen.getByTestId('approval-summary').textContent).toContain('npm test'),
    );
  });

  it('详情默认收起，点击后展示完整参数', async () => {
    render(<ToolApprovalBar />);
    await emit(request());

    expect(screen.queryByTestId('approval-details')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: '切换参数详情' }));

    expect(screen.getByTestId('approval-details').textContent).toContain('cargo make rust-test');
  });

  it('组件未挂载期间收到请求，挂载后仍可见并可允许', async () => {
    await emit(request());

    render(<ToolApprovalBar />);
    expect(screen.getByTestId('tool-approval-bar')).toBeTruthy();

    await userEvent.click(screen.getByRole('button', { name: /允\s*许/ }));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('tool.respond_tool_approval', {
      id: 'call-1',
      approved: true,
    });
    await waitFor(() => expect(screen.queryByTestId('tool-approval-bar')).toBeNull());
  });

  it('响应失败也出队并继续下一条', async () => {
    vi.mocked(rpc).mockRejectedValueOnce(new Error('rpc failed'));
    await emit(request({ id: 'call-1' }));
    await emit(request({ id: 'call-2', arguments: { command: 'npm test' } }));

    render(<ToolApprovalBar />);
    await userEvent.click(screen.getByRole('button', { name: /允\s*许/ }));

    await waitFor(() =>
      expect(screen.getByTestId('approval-summary').textContent).toContain('npm test'),
    );
    expect(screen.queryByText('还有 1 个请求在排队')).toBeNull();
  });
});
