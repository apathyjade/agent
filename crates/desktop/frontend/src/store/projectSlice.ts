import type { StateCreator } from 'zustand';
import * as mgmt from '../api/management';
import type { Project } from '../types';

/** 项目列表与跨组件面板请求状态。 */
export interface ProjectSlice {
  projects: Project[];
  fetchProjects: () => Promise<Project[]>;
  /** ProjectGitBar 请求切换到 ProjectDetailPanel 的改动标签。 */
  projectChangesRequested: boolean;
  requestProjectChanges: () => void;
  consumeProjectChangesRequest: () => void;
}

export const createProjectSlice: StateCreator<ProjectSlice, [], [], ProjectSlice> = (set) => ({
  projects: [],
  fetchProjects: async () => {
    try {
      const projects = await mgmt.listProjects();
      set({ projects });
      return projects;
    } catch {
      return [];
    }
  },
  projectChangesRequested: false,
  requestProjectChanges: () => set({ projectChangesRequested: true }),
  consumeProjectChangesRequest: () => set({ projectChangesRequested: false }),
});
