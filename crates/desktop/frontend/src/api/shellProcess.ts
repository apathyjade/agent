import { rpc } from './rpc';

export interface ShellProcessStatus {
  state: 'running' | 'exited' | 'killed' | 'failed';
  value?: number;
  message?: string;
}

export interface ShellProcessInfo {
  id: string;
  pid: number | null;
  command: string;
  cwd: string | null;
  session_id: string | null;
  started_at_ms: number;
  status: ShellProcessStatus;
  log_path: string;
}

export function listShellProcesses(): Promise<ShellProcessInfo[]> {
  return rpc<ShellProcessInfo[]>('shell.list_processes', {});
}

export function killShellProcess(id: string): Promise<{ killed: boolean }> {
  return rpc<{ killed: boolean }>('shell.kill_process', { id });
}
