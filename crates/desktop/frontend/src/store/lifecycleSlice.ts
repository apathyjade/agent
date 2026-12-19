import type { StateCreator } from 'zustand';
import type { AppState } from './index';
import type { LifecycleConfig } from '../types';
import * as api from '../api/tauri';

export interface LifecycleSlice {
  lifecycleConfig: LifecycleConfig;
  fetchLifecycleConfig: () => Promise<void>;
  updateLifecycleConfig: (config: LifecycleConfig) => Promise<void>;
  archiveSession: (id: string) => Promise<void>;
}

export const createLifecycleSlice: StateCreator<AppState, [], [], LifecycleSlice> = (set, get) => ({
  lifecycleConfig: {
    auto_title_enabled: true,
    title_model: null,
    auto_summarize_enabled: true,
    summarize_chunk_size: 20,
    summarize_model: null,
    auto_archive_enabled: true,
    archive_after_days: 30,
  },

  fetchLifecycleConfig: async () => {
    try {
      const config = await api.getLifecycleConfig();
      set({ lifecycleConfig: config });
    } catch (err) {
      console.error('Failed to load lifecycle config:', err);
    }
  },

  updateLifecycleConfig: async (config) => {
    try {
      await api.updateLifecycleConfig(config);
      set({ lifecycleConfig: config });
    } catch (err) {
      console.error('Failed to update lifecycle config:', err);
    }
  },

  archiveSession: async (id) => {
    // 归档即终态：委托 gitSlice 执行提交 + 合并回基线流程。
    try {
      await get().archiveActiveSession(undefined, id);
    } catch (err) {
      console.error('Failed to archive session:', err);
    }
  },
});
