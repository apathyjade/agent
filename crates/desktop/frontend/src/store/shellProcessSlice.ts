import type { StateCreator } from 'zustand';
import { listen } from '@tauri-apps/api/event';
import {
  listShellProcesses,
  killShellProcess,
  type ShellProcessInfo,
} from '../api/shellProcess';

export interface ShellProcessSlice {
  /** 后台进程列表。 */
  processes: ShellProcessInfo[];
  /** 是否正在拉取列表。 */
  loading: boolean;

  /** 拉取后台进程列表。 */
  loadProcesses: () => Promise<void>;
  /** 结束后台进程并刷新列表。 */
  killProcess: (id: string) => Promise<void>;
}

/** 订阅后台进程变化事件，返回取消函数。 */
export async function subscribeShellProcessChanged(
  onChange: () => void,
): Promise<() => void> {
  const unlisten = await listen('shell_process_changed', () => onChange());
  return () => {
    unlisten();
  };
}

export const createShellProcessSlice: StateCreator<
  ShellProcessSlice,
  [],
  [],
  ShellProcessSlice
> = (set, get) => ({
  processes: [],
  loading: false,

  loadProcesses: async () => {
    set({ loading: true });
    try {
      const processes = await listShellProcesses();
      set({
        processes: Array.isArray(processes) ? processes : [],
        loading: false,
      });
    } catch (err) {
      console.error('shellProcessSlice error:', err);
      set({ loading: false });
    }
  },

  killProcess: async (id) => {
    try {
      await killShellProcess(id);
    } catch (err) {
      console.error('shellProcessSlice error:', err);
    } finally {
      await get().loadProcesses();
    }
  },
});
