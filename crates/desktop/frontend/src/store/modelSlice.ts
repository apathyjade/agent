import type { StateCreator } from 'zustand';
import type { AppState } from './index';
import type { ModelConfig, ProviderStatus } from '../types';
import * as api from '../api/tauri';
import { parseModelValue } from '../modelOptions';

export interface ModelSlice {
  providers: ProviderStatus[];
  models: ModelConfig[];
  defaultModel: string | null;

  fetchModels: () => Promise<void>;
  fetchProviders: () => Promise<void>;
  setupProvider: (params: Parameters<typeof api.setupProvider>[0]) => Promise<void>;
  updateProviderConfig: (params: Parameters<typeof api.updateProviderConfig>[0]) => Promise<void>;
  removeProvider: (provider: string) => Promise<void>;
  fetchProviderModels: (provider: string) => Promise<void>;
  setDefaultModel: (model: string) => Promise<void>;
}

export const createModelSlice: StateCreator<AppState, [], [], ModelSlice> = (set, get) => ({
  providers: [],
  models: [],
  defaultModel: null,

  fetchModels: async () => {
    try {
      const [providers, reference] = await Promise.all([
        api.listProviders(),
        api.getDefaultModel(),
      ]);
      set({
        providers,
        defaultModel: reference ? `${reference.provider}::${reference.model_id}` : null,
      });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  fetchProviders: async () => {
    try {
      const providers = await api.listProviders();
      set({ providers });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  setupProvider: async (params) => {
    try {
      await api.setupProvider(params);
      await get().fetchProviders();
      await get().fetchModels();
    } catch (err) {
      set({ error: String(err) });
    }
  },

  fetchProviderModels: async (provider) => {
    try {
      await api.fetchProviderModels(provider);
      await get().fetchProviders();
    } catch (err) {
      set({ error: String(err) });
    }
  },

  setDefaultModel: async (model) => {
    try {
      const { provider, modelId } = parseModelValue(model);
      await api.setDefaultModel(provider, modelId);
      set({ defaultModel: model });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  updateProviderConfig: async (params) => {
    try {
      await api.updateProviderConfig(params);
      await get().fetchProviders();
      await get().fetchModels();
    } catch (err) {
      set({ error: String(err) });
    }
  },

  removeProvider: async (provider) => {
    try {
      await api.removeProvider(provider);
      await get().fetchProviders();
      await get().fetchModels();
    } catch (err) {
      set({ error: String(err) });
    }
  },
});
