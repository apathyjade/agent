import type { StateCreator } from 'zustand';
import { listen } from '@tauri-apps/api/event';
import * as api from '../api/tauri';
import type { ArchiveOutcome, GitStatusInfo, SessionGitStatus } from '../types';

/** 项目 Git 状态、会话 Git 状态与分支/归档/放弃操作的 slice。 */
export interface GitSlice {
  projectGitStatus: GitStatusInfo | null;
  sessionGitStatus: SessionGitStatus | null;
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
  clearArchiveConflict: () => void;
  archiveActiveSession: (
    commitMessage?: string,
    sessionId?: string,
  ) => Promise<ArchiveOutcome | null>;
  abandonActiveSession: (sessionId?: string) => Promise<void>;
}

/** 全局仅绑定一次 branch_merged 事件监听，避免重复订阅。 */
let gitEventBridgeBound = false;

function bindGitEventBridge(get: () => any): void {
  if (gitEventBridgeBound) return;
  gitEventBridgeBound = true;
  try {
    void listen('branch_merged', () => {
      const state = get();
      void state.refreshProjectGitStatus?.();
      void state.refreshSessionGitStatus?.();
      void state.fetchSessions?.();
    }).catch(() => {});
  } catch {
    // 非 Tauri 环境（如单元测试）忽略事件订阅失败
  }
}

export const createGitSlice: StateCreator<any, [], [], GitSlice> = (set, get) => {
  /** 项目级 Git 写操作后刷新项目状态与会话列表。 */
  const reloadAfterProjectChange = async (projectId?: string | null) => {
    await get().refreshProjectGitStatus(projectId);
    if (typeof get().fetchSessions === 'function') {
      await get().fetchSessions();
    }
  };

  return {
    projectGitStatus: null,
    sessionGitStatus: null,
    gitBusy: false,
    gitError: null,
    archiveConflict: null,

    refreshProjectGitStatus: async (projectId) => {
      const pid = projectId ?? get().activeProjectId;
      if (!pid) {
        set({ projectGitStatus: null });
        return null;
      }
      bindGitEventBridge(get);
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
      await Promise.all([
        get().refreshProjectGitStatus(),
        get().refreshSessionGitStatus(),
      ]);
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
        set((state: any) => ({
          sessions: (state.sessions ?? []).map((s: any) =>
            s.id === id ? { ...s, archived: true } : s,
          ),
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
