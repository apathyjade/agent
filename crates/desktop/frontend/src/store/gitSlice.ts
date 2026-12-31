import type { StateCreator } from 'zustand';
import { listen } from '@tauri-apps/api/event';
import * as api from '../api/tauri';
import type { AppState } from './index';
import type {
  AnchorBranchList,
  ArchiveOutcome,
  GitStatusInfo,
  SessionGitStatus,
} from '../types';

export interface GitSlice {
  projectGitStatus: GitStatusInfo | null;
  sessionGitStatus: SessionGitStatus | null;
  anchorBranches: AnchorBranchList;
  anchorBranchesLoading: boolean;
  anchorBranchesError: string | null;
  gitBusy: boolean;
  gitError: string | null;
  archiveConflict: { paths: string[]; message: string } | null;

  refreshProjectGitStatus: (projectId?: string | null) => Promise<GitStatusInfo | null>;
  refreshSessionGitStatus: (sessionId?: string | null) => Promise<SessionGitStatus | null>;
  refreshGit: () => Promise<void>;
  initProjectGit: (projectId?: string | null) => Promise<GitStatusInfo | null>;
  commitProjectGit: (message: string, projectId?: string | null) => Promise<string | null>;
  createBranch: (name: string, projectId?: string | null) => Promise<void>;
  switchBranch: (name: string, projectId?: string | null) => Promise<void>;
  deleteBranch: (name: string, projectId?: string | null) => Promise<void>;
  pullProjectGit: (projectId?: string | null) => Promise<string | null>;
  pushProjectGit: (projectId?: string | null) => Promise<string | null>;
  loadAnchorBranches: (projectId?: string | null) => Promise<AnchorBranchList>;
  fetchAnchorBranches: (projectId?: string | null) => Promise<void>;
  createAnchorBranchFromRemote: (
    remote: string,
    branch: string,
    projectId?: string | null,
  ) => Promise<void>;
  fastForwardAnchorBranch: (localBranch: string, projectId?: string | null) => Promise<string>;
  clearArchiveConflict: () => void;
  archiveActiveSession: (
    commitMessage?: string,
    sessionId?: string,
  ) => Promise<ArchiveOutcome | null>;
  abandonActiveSession: (sessionId?: string) => Promise<void>;
  ensureGitListeners: () => () => void;
  disposeGitListeners: () => void;
}

let gitListenersCleanup: (() => void) | null = null;

export const createGitSlice: StateCreator<AppState, [], [], GitSlice> = (set, get) => {
  const ensureGitListeners = (): (() => void) => {
    if (gitListenersCleanup) return gitListenersCleanup;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    const cleanup = () => {
      if (disposed) return;
      disposed = true;
      if (gitListenersCleanup === cleanup) gitListenersCleanup = null;
      if (unlisten) {
        unlisten();
        unlisten = null;
      }
    };
    gitListenersCleanup = cleanup;
    try {
      void listen('branch_merged', () => {
        const state = get();
        void state.refreshProjectGitStatus();
        void state.refreshSessionGitStatus();
        void state.fetchSessions();
      })
        .then((fn) => {
          if (disposed) fn();
          else unlisten = fn;
        })
        .catch(() => {});
    } catch {}
    return cleanup;
  };

  const disposeGitListeners = (): void => {
    const cleanup = gitListenersCleanup;
    if (cleanup) cleanup();
    gitListenersCleanup = null;
  };
  const reloadAfterProjectChange = async (projectId?: string | null) => {
    await get().refreshProjectGitStatus(projectId);
    if (typeof get().fetchSessions === 'function') {
      await get().fetchSessions();
    }
  };

  const emptyAnchorBranches: AnchorBranchList = { local: [], remote: [] };

  return {
    projectGitStatus: null,
    sessionGitStatus: null,
    anchorBranches: emptyAnchorBranches,
    anchorBranchesLoading: false,
    anchorBranchesError: null,
    gitBusy: false,
    gitError: null,
    archiveConflict: null,
    ensureGitListeners,
    disposeGitListeners,

    refreshProjectGitStatus: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) {
        set({ projectGitStatus: null });
        return null;
      }
      ensureGitListeners();
      try {
        const status = await api.getProjectGitStatus(pid);
        set({ projectGitStatus: status, gitError: null });
        return status;
      } catch (err) {
        set({ gitError: String(err) });
        return null;
      }
    },

    refreshSessionGitStatus: async (sessionId) => {
      const sid = sessionId ?? get().currentSession?.id;
      if (!sid) {
        set({ sessionGitStatus: null });
        return null;
      }
      try {
        const status = await api.getSessionGitStatus(sid);
        set({ sessionGitStatus: status, gitError: null });
        return status;
      } catch (err) {
        set({ gitError: String(err) });
        return null;
      }
    },

    refreshGit: async () => {
      await Promise.all([get().refreshProjectGitStatus(), get().refreshSessionGitStatus()]);
    },

    initProjectGit: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return null;
      set({ gitBusy: true, gitError: null });
      try {
        const status = await api.initProjectGit(pid);
        set({ projectGitStatus: status, gitBusy: false });
        return status;
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    commitProjectGit: async (message, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return null;
      set({ gitBusy: true, gitError: null });
      try {
        const sha = await api.commitProjectGit(pid, message);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
        return sha;
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    createBranch: async (name, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return;
      set({ gitBusy: true, gitError: null });
      try {
        await api.createProjectGitBranch(pid, name);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    switchBranch: async (name, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return;
      set({ gitBusy: true, gitError: null });
      try {
        await api.switchProjectGitBranch(pid, name);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    deleteBranch: async (name, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return;
      set({ gitBusy: true, gitError: null });
      try {
        await api.deleteProjectGitBranch(pid, name);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    pullProjectGit: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return null;
      set({ gitBusy: true, gitError: null });
      try {
        const output = await api.pullProjectGit(pid);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
        return output;
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    pushProjectGit: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return null;
      set({ gitBusy: true, gitError: null });
      try {
        const output = await api.pushProjectGit(pid);
        set({ gitBusy: false });
        await reloadAfterProjectChange(pid);
        return output;
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    loadAnchorBranches: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) {
        set({
          anchorBranches: emptyAnchorBranches,
          anchorBranchesLoading: false,
          anchorBranchesError: null,
        });
        return emptyAnchorBranches;
      }
      set({ anchorBranchesLoading: true, anchorBranchesError: null });
      try {
        const list = await api.getProjectGitAnchorBranches(pid);
        const normalized = list ?? emptyAnchorBranches;
        set({ anchorBranches: normalized, anchorBranchesLoading: false });
        return normalized;
      } catch (err) {
        set({ anchorBranchesLoading: false, anchorBranchesError: String(err) });
        return get().anchorBranches;
      }
    },

    fetchAnchorBranches: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return;
      set({ anchorBranchesLoading: true });
      try {
        await api.fetchProjectGit(pid);
        await get().loadAnchorBranches(pid);
      } catch (err) {
        set({ anchorBranchesLoading: false });
        throw err;
      }
    },

    createAnchorBranchFromRemote: async (remote, branch, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return;
      set({ anchorBranchesLoading: true });
      try {
        await api.createProjectGitBranchFromRemote(pid, remote, branch);
        await get().loadAnchorBranches(pid);
      } catch (err) {
        set({ anchorBranchesLoading: false });
        throw err;
      }
    },

    fastForwardAnchorBranch: async (localBranch, projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) return '';
      set({ anchorBranchesLoading: true });
      try {
        const head = await api.fastForwardProjectGitBranch(pid, localBranch);
        await get().loadAnchorBranches(pid);
        return head ?? '';
      } catch (err) {
        set({ anchorBranchesLoading: false });
        throw err;
      }
    },

    clearArchiveConflict: () => set({ archiveConflict: null }),

    archiveActiveSession: async (commitMessage, sessionId) => {
      const id = sessionId ?? get().currentSession?.id;
      if (!id) return null;
      set({ gitBusy: true, gitError: null, archiveConflict: null });
      try {
        const outcome = await api.archiveSession(id, commitMessage);
        if (outcome.status === 'conflict') {
          set({
            archiveConflict: { paths: outcome.paths, message: outcome.message },
            gitBusy: false,
          });
          return outcome;
        }
        const isCurrent = get().currentSession?.id === id;
        set((state) => ({
          sessions: state.sessions.map((s) => (s.id === id ? { ...s, archived: true } : s)),
          gitBusy: false,
          ...(isCurrent ? { currentSession: null, sessionGitStatus: null } : {}),
        }));
        if (isCurrent) {
          get().newChat();
        }
        await get().refreshProjectGitStatus();
        await get().refreshSessionGitStatus(id);
        return outcome;
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },

    abandonActiveSession: async (sessionId) => {
      const id = sessionId ?? get().currentSession?.id;
      if (!id) return;
      set({ gitBusy: true, gitError: null });
      try {
        const risk = await api.getSessionDeleteRisk(id);
        const hasRisk = risk.dirty_files.length > 0 || risk.unmerged_commits > 0;
        await get().deleteSession(id, hasRisk);
        await get().refreshProjectGitStatus();
        set({ sessionGitStatus: null, gitBusy: false });
      } catch (err) {
        set({ gitError: String(err), gitBusy: false });
        throw err;
      }
    },
  };
};
