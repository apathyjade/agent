import type { StateCreator } from 'zustand';
import type { MemoryConfig, MemoryFilesView } from '../types';
import * as api from '../api/management';

export interface MemorySlice {
  memoryConfig: MemoryConfig | null;
  memoryFiles: MemoryFilesView | null;
  memoryLoading: boolean;
  memorySaving: boolean;
  memoryError: string | null;

  fetchMemoryConfig: () => Promise<void>;
  saveMemoryConfig: (config: MemoryConfig) => Promise<void>;
  fetchMemoryFiles: () => Promise<void>;
  saveMemoryFile: (scope: 'project' | 'global', content: string) => Promise<void>;
  clearMemoryError: () => void;
}

export const createMemorySlice: StateCreator<MemorySlice, [], [], MemorySlice> = (set, get) => ({
  memoryConfig: null,
  memoryFiles: null,
  memoryLoading: false,
  memorySaving: false,
  memoryError: null,

  fetchMemoryConfig: async () => {
    set({ memoryLoading: true, memoryError: null });
    try {
      const config = await api.getMemoryConfig();
      set({ memoryConfig: config, memoryLoading: false });
    } catch (err) {
      set({ memoryError: String(err), memoryLoading: false });
    }
  },

  saveMemoryConfig: async (config) => {
    set({ memorySaving: true, memoryError: null });
    try {
      const saved = await api.updateMemoryConfig(config);
      set({ memoryConfig: saved, memorySaving: false });
    } catch (err) {
      set({ memoryError: String(err), memorySaving: false });
      throw err;
    }
  },

  fetchMemoryFiles: async () => {
    set({ memoryLoading: true, memoryError: null });
    try {
      const files = await api.readMemoryFile();
      set({ memoryFiles: files, memoryLoading: false });
    } catch (err) {
      set({ memoryError: String(err), memoryLoading: false });
    }
  },

  saveMemoryFile: async (scope, content) => {
    set({ memorySaving: true, memoryError: null });
    try {
      await api.writeMemoryFile(scope, content);
      await get().fetchMemoryFiles();
      set({ memorySaving: false });
    } catch (err) {
      set({ memoryError: String(err), memorySaving: false });
      throw err;
    }
  },

  clearMemoryError: () => set({ memoryError: null }),
});
