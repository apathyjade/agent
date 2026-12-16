import { rpc } from './rpc';

/** 后台进程状态：与 protocol 层 serde 表示一致。 */
export interface ShellProcessStatus {
  state: 'running' | 'exited' | 'killed' | 'failed';
  value?: number;
  message?: string;
}

/** 后台 shell 进程摘要。 */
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

/** 拉取后台进程列表。 */
export function listShellProcesses(): Promise<ShellProcessInfo[]> {
  return rpc<ShellProcessInfo[]>('shell.list_processes', {});
}

/** 结束后台进程树。 */
export function killShellProcess(id: string): Promise<{ killed: boolean }> {
  return rpc<{ killed: boolean }>('shell.kill_process', { id });
}
