import { beforeEach, describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';

vi.mock('../../api/tauri', () => ({
  listRuntimes: vi.fn().mockResolvedValue([]),
  refreshRuntime: vi.fn(),
  installRuntime: vi.fn(),
  listAvailableVersions: vi.fn().mockResolvedValue([]),
  refreshVersionCache: vi.fn().mockResolvedValue([]),
  switchRuntimeVersion: vi.fn(),
  uninstallRuntimeVersion: vi.fn(),
  getRuntimeInstallDir: vi.fn().mockResolvedValue(''),
  setRuntimeInstallDir: vi.fn(),
  listBoundProjects: vi.fn().mockResolvedValue([]),
  addBoundProject: vi.fn(),
  removeBoundProject: vi.fn(),
  syncProject: vi.fn(),
  scanProject: vi.fn(),
  checkRuntimeUpdates: vi.fn().mockResolvedValue([]),
  runtimeHealthCheck: vi.fn().mockResolvedValue([]),
  detectPathConflicts: vi.fn().mockResolvedValue([]),
  batchInstallRuntimes: vi.fn(),
  getVersionManagers: vi.fn().mockResolvedValue([]),
  setActiveManager: vi.fn(),
  installManagerTool: vi.fn(),
  getRuntimesDiskUsage: vi.fn().mockResolvedValue([]),
  writeRuntimeVersionFile: vi.fn(),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

import * as api from '../../api/tauri';
import { createRuntimeSlice, type RuntimeSlice } from '../runtimeSlice';

function testStore() {
  return create<RuntimeSlice>()((...args) => createRuntimeSlice(...args));
}

describe('runtimeSlice completion', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('fetchHealthStatus stores real health check items', async () => {
    const items = [
      {
        runtime_type: 'node' as const,
        status: 'warning' as const,
        message: 'Node.js 20 处于维护期',
        detail: '/usr/bin/node',
      },
    ];
    vi.mocked(api.runtimeHealthCheck).mockResolvedValue(items);
    vi.mocked(api.checkRuntimeUpdates).mockResolvedValue([]);
    const store = testStore();

    await store.getState().fetchHealthStatus();

    expect(api.runtimeHealthCheck).toHaveBeenCalled();
    expect(store.getState().healthItems).toEqual(items);
  });

  it('writeVersionFile calls rpc and returns result', async () => {
    const result = {
      path: '/repo/.runtime-version',
      created: true,
      runtimes: { node: '20.18.3' },
      content: 'version: 1\nruntimes:\n  node: 20.18.3\n',
    };
    vi.mocked(api.writeRuntimeVersionFile).mockResolvedValue(result);
    const store = testStore();

    const actual = await store.getState().writeVersionFile('/repo');

    expect(api.writeRuntimeVersionFile).toHaveBeenCalledWith('/repo');
    expect(actual).toEqual(result);
  });
});
