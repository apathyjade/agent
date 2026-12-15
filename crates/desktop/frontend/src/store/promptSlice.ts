import type { StateCreator } from 'zustand';
import * as api from '../api/tauri';
import type { PromptCatalogItem, PromptOverrideScope } from '../api/prompts';

export interface PromptSlice {
  promptCatalog: PromptCatalogItem[];
  promptCatalogLoading: boolean;
  promptCatalogError: string | null;

  fetchPromptCatalog: () => Promise<void>;
  savePromptOverride: (id: string, body: string, scope: PromptOverrideScope) => Promise<void>;
  resetPromptOverride: (id: string, scope: PromptOverrideScope) => Promise<void>;
  resetAllPromptOverrides: (scope: PromptOverrideScope) => Promise<void>;
}

export const createPromptSlice: StateCreator<PromptSlice, [], [], PromptSlice> = (set, get) => ({
  promptCatalog: [],
  promptCatalogLoading: false,
  promptCatalogError: null,

  fetchPromptCatalog: async () => {
    set({ promptCatalogLoading: true, promptCatalogError: null });
    try {
      const promptCatalog = await api.listPromptCatalog();
      set({ promptCatalog, promptCatalogLoading: false });
    } catch (err) {
      set({ promptCatalogError: String(err), promptCatalogLoading: false });
    }
  },

  savePromptOverride: async (id, body, scope) => {
    try {
      await api.savePromptOverride(id, body, scope);
      await get().fetchPromptCatalog();
    } catch (err) {
      set({ promptCatalogError: String(err) });
      throw err;
    }
  },

  resetPromptOverride: async (id, scope) => {
    try {
      await api.resetPromptOverride(id, scope);
      await get().fetchPromptCatalog();
    } catch (err) {
      set({ promptCatalogError: String(err) });
      throw err;
    }
  },

  resetAllPromptOverrides: async (scope) => {
    try {
      await api.resetAllPromptOverrides(scope);
      await get().fetchPromptCatalog();
    } catch (err) {
      set({ promptCatalogError: String(err) });
      throw err;
    }
  },
});
