import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ShellProcessInfo } from '../../../api/shellProcess';

const mockRpc = vi.hoisted(() => vi.fn());

vi.mock('../../../api/rpc', () => ({ rpc: mockRpc }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

import { ShellProcessPanel } from '../ShellProcessPanel';
import { useStore } from '../../../store';

function makeProcess(overrides: Partial<ShellProcessInfo> = {}): ShellProcessInfo {
  return {
    id: 'bg-1',
    pid: 42,
    command: 'pnpm dev',
    cwd: null,
    session_id: null,
    started_at_ms: 0,
    status: { state: 'running' },
    log_path: '',
    ...overrides,
  };
}

describe('ShellProcessPanel', () => {
  beforeEach(() => {
    mockRpc.mockReset();
    useStore.setState({ processes: [], loading: false });
  });

  it('renders processes and calls kill', async () => {
    mockRpc.mockImplementation(async (method: string) => {
      if (method === 'shell.list_processes') return [makeProcess()];
      if (method === 'shell.kill_process') return { killed: true };
      return undefined;
    });

    const user = userEvent.setup();
    render(<ShellProcessPanel />);

    expect(await screen.findByText('pnpm dev')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /结\s*束/ }));
    expect(mockRpc).toHaveBeenCalledWith('shell.kill_process', { id: 'bg-1' });
  });

  it('shows empty state', async () => {
    mockRpc.mockImplementation(async (method: string) => {
      if (method === 'shell.list_processes') return [];
      return undefined;
    });

    render(<ShellProcessPanel />);

    expect(await screen.findByText('当前没有后台进程')).toBeTruthy();
  });
});
