import type { StateCreator } from 'zustand';
import type { AppState } from './index';
import type { LifecycleConfig, SessionSummary } from '../types';
import * as api from '../api/tauri';

export interface LifecycleSlice {
  lifecycleConfig: LifecycleConfig;
  archivedSessions: SessionSummary[];
  fetchLifecycleConfig: () => Promise<void>;
  updateLifecycleConfig: (config: LifecycleConfig) => Promise<void>;
  fetchArchivedSessions: () => Promise<void>;
  archiveSession: (id: string) => Promise<void>;
  unarchiveSession: (id: string) => Promise<void>;
  forceGenerateSummary: (sessionId: string) => Promise<void>;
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
  archivedSessions: [],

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

  fetchArchivedSessions: async () => {
    try {
      const archivedSessions = await api.listArchivedSessions();
      set({ archivedSessions });
    } catch (err) {
      console.error('Failed to load archived sessions:', err);
    }
  },

  archiveSession: async (id) => {
    try {
      await get().archiveActiveSession(undefined, id);
    } catch (err) {
      console.error('Failed to archive session:', err);
    }
  },

  unarchiveSession: async (id) => {
    try {
      await api.unarchiveSession(id);
      set((state) => ({
        archivedSessions: state.archivedSessions.filter((session) => session.id !== id),
        sessions: state.sessions.map((session) =>
          session.id === id ? { ...session, archived: false } : session,
        ),
      }));
    } catch (err) {
      console.error('Failed to unarchive session:', err);
    }
  },

  forceGenerateSummary: async (sessionId) => {
    try {
      await api.forceGenerateSummary(sessionId);
    } catch (err) {
      console.error('Failed to generate summary:', err);
    }
  },
});
