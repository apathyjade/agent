import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ShellProcessInfo } from '../../../api/shellProcess';

const mockRpc = vi.hoisted(() => vi.fn());

vi.mock('../../../api/rpc', () => ({ rpc: mockRpc }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

import { SessionShellProcessBar } from '../SessionShellProcessBar';
import { useStore } from '../../../store';

function makeProcess(overrides: Partial<ShellProcessInfo> = {}): ShellProcessInfo {
  return {
    id: 'bg-1',
    pid: 42,
    command: 'pnpm dev',
    cwd: null,
    session_id: 's-1',
    started_at_ms: 1,
    status: { state: 'running' },
    log_path: '',
    ...overrides,
  };
}

function mockProcessRpc(items: ShellProcessInfo[]) {
  mockRpc.mockImplementation(async (method: string) => {
    if (method === 'shell.list_processes') return items;
    if (method === 'shell.kill_process') return { killed: true };
    return undefined;
  });
}

describe('SessionShellProcessBar', () => {
  beforeEach(() => {
    mockRpc.mockReset();
    useStore.setState({
      currentSession: { id: 's-1', title: 't', model_id: 'm', created_at: '', updated_at: '' },
      processes: [],
      loading: false,
    });
  });

  it('renders nothing without running processes of this session', async () => {
    mockProcessRpc([
      makeProcess({ id: 'bg-exit', status: { state: 'exited', value: 0 } }),
      makeProcess({ id: 'bg-other', session_id: 's-2' }),
    ]);
    render(<SessionShellProcessBar />);
    await waitFor(() => expect(useStore.getState().processes).toHaveLength(2));
    expect(screen.queryByText('后台进程')).toBeNull();
  });

  it('lists running processes of the current session and kills on close', async () => {
    mockProcessRpc([makeProcess()]);
    const user = userEvent.setup();
    render(<SessionShellProcessBar />);

    const entry = await screen.findByRole('button', { name: /后台进程/ });
    await user.click(entry);
    expect(await screen.findByText('pnpm dev')).toBeTruthy();

    await user.click(screen.getByRole('button', { name: /关\s*闭/ }));
    expect(mockRpc).toHaveBeenCalledWith('shell.kill_process', { id: 'bg-1' });
  });
});
