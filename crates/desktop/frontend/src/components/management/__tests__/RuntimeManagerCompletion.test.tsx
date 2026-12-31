import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';

vi.mock('../../../api/tauri', () => ({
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
  openVersionDirectory: vi.fn(),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({
    children,
    headerActions,
    tabs,
    onTabChange,
  }: {
    children: ReactNode;
    headerActions?: ReactNode;
    tabs?: { key: string; label: string }[];
    activeTab?: string;
    onTabChange?: (key: string) => void;
  }) => (
    <div>
      {headerActions}
      {tabs?.map((tab) => (
        <button key={tab.key} onClick={() => onTabChange?.(tab.key)}>
          {tab.label}
        </button>
      ))}
      {children}
    </div>
  ),
}));

import * as api from '../../../api/tauri';
import { useStore } from '../../../store';
import { VersionSelector } from '../VersionSelector';
import { HealthCenter } from '../HealthCenter';
import { ProjectBindingPanel } from '../ProjectBindingPanel';
import { RuntimeManagerPage } from '../RuntimeManagerPage';

const nodeRuntime = {
  runtime_type: 'node' as const,
  display_name: 'Node.js',
  source: 'system' as const,
  version: '20.18.3',
  installed_versions: [],
  executable_path: '/usr/local/bin/node',
  error: null,
  available: true,
};

describe('runtime manager completion UI', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      runtimes: [],
      runtimeLoading: false,
      runtimeError: null,
      availableVersions: [],
      availableVersionsLoading: false,
      versionCache: {},
      projectBindings: [],
      projectBindingLoading: false,
      healthItems: [],
      versionUpdates: [],
      pathConflicts: [],
      diskUsage: [],
      diskUsageLoading: false,
      managers: {},
      activeManagers: {},
      installDir: '',
      installingRuntime: null,
      batchInstalling: false,
    });
    vi.mocked(api.listRuntimes).mockResolvedValue([]);
    vi.mocked(api.listAvailableVersions).mockResolvedValue([]);
    vi.mocked(api.refreshVersionCache).mockResolvedValue([]);
    vi.mocked(api.listBoundProjects).mockResolvedValue([]);
    vi.mocked(api.checkRuntimeUpdates).mockResolvedValue([]);
    vi.mocked(api.runtimeHealthCheck).mockResolvedValue([]);
    vi.mocked(api.detectPathConflicts).mockResolvedValue([]);
    vi.mocked(api.getVersionManagers).mockResolvedValue([]);
    vi.mocked(api.getRuntimesDiskUsage).mockResolvedValue([]);
    vi.mocked(api.getRuntimeInstallDir).mockResolvedValue('');
  });

  it('VersionSelector 使用后端 lifecycle 并刷新版本缓存', async () => {
    const versions = [
      {
        runtime_type: 'node' as const,
        version: '18.0.0',
        display_name: 'Node 18',
        url: '',
        lts: 'Jod',
        is_stable: true,
        release_date: null,
        file_size: null,
        lifecycle: 'eol' as const,
        lifecycle_codename: null,
        lifecycle_eol_date: '2025-04-30',
      },
      {
        runtime_type: 'node' as const,
        version: '20.0.0',
        display_name: 'Node 20',
        url: '',
        lts: null,
        is_stable: true,
        release_date: null,
        file_size: null,
        lifecycle: 'maintenance' as const,
        lifecycle_codename: null,
        lifecycle_eol_date: '2026-04-30',
      },
    ];
    vi.mocked(api.listAvailableVersions).mockResolvedValue(versions);
    vi.mocked(api.refreshVersionCache).mockResolvedValue(versions);

    render(
      <VersionSelector
        runtimeType="node"
        selectedVersion=""
        onSelect={() => {}}
        onInstall={() => {}}
        onClose={() => {}}
        isInstalling={false}
      />,
    );

    expect(await screen.findByText('已停止')).toBeTruthy();
    expect(screen.getByText('维护期')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /刷新/ }));
    await waitFor(() => expect(api.refreshVersionCache).toHaveBeenCalledWith('node'));
  });

  it('HealthCenter 展示真实健康检查项', async () => {
    vi.mocked(api.runtimeHealthCheck).mockResolvedValue([
      {
        runtime_type: 'node',
        status: 'error',
        message: 'Node.js 16 已停止维护',
        detail: '/usr/bin/node',
      },
    ]);
    vi.mocked(api.listRuntimes).mockResolvedValue([nodeRuntime]);

    render(<HealthCenter />);

    await waitFor(() => expect(api.runtimeHealthCheck).toHaveBeenCalled());
    expect(await screen.findByText('Node.js 16 已停止维护')).toBeTruthy();
    expect(screen.getByText('/usr/bin/node')).toBeTruthy();
  });

  it('ProjectBindingPanel 生成并更新 .runtime-version', async () => {
    vi.mocked(api.listBoundProjects).mockResolvedValue([
      {
        id: 'p1',
        path: '/repo/demo',
        name: 'Demo',
        auto_sync: false,
        last_scan: null,
        requirements: [
          {
            runtime_type: 'node',
            version_spec: '20',
            source_file: '.nvmrc',
            resolved_version: null,
          },
        ],
        created_at: '2026-01-01T00:00:00Z',
        updated_at: '2026-01-01T00:00:00Z',
      },
    ]);
    vi.mocked(api.listRuntimes).mockResolvedValue([nodeRuntime]);
    vi.mocked(api.writeRuntimeVersionFile).mockResolvedValue({
      path: '/repo/demo/.runtime-version',
      created: true,
      runtimes: { node: '20.18.3' },
      content: 'version: 1\nruntimes:\n  node: 20.18.3\n',
    });

    render(<ProjectBindingPanel />);

    await waitFor(() => expect(screen.getByText('Demo')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: /runtime-version/ }));
    await waitFor(() =>
      expect(api.writeRuntimeVersionFile).toHaveBeenCalledWith('/repo/demo'),
    );
    expect(await screen.findByText(/已生成/)).toBeTruthy();
  });

  it('系统检测展示 PATH 冲突修复步骤与命令', async () => {
    vi.mocked(api.listRuntimes).mockResolvedValue([nodeRuntime]);
    vi.mocked(api.detectPathConflicts).mockResolvedValue([
      {
        runtime_type: 'node',
        executables: [
          { path: '/usr/local/bin/node', version: '20.18.3', is_active: true },
          { path: '/usr/bin/node', version: '18.0.0', is_active: false },
        ],
        conflict: true,
        fix_steps: [
          '当前生效的 Node.js 位于 /usr/local/bin/node',
          '从 PATH 中移除冲突目录: /usr/bin',
        ],
        fix_command: 'export PATH="/usr/local/bin:$PATH"',
      },
    ]);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    render(<RuntimeManagerPage />);

    await waitFor(() => expect(api.detectPathConflicts).toHaveBeenCalled());
    fireEvent.click(screen.getByRole('button', { name: '系统检测' }));
    expect(await screen.findByText(/从 PATH 中移除冲突目录/)).toBeTruthy();
    expect(screen.getByText('export PATH="/usr/local/bin:$PATH"')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /复制修复命令/ }));
    await waitFor(() =>
      expect(writeText).toHaveBeenCalledWith('export PATH="/usr/local/bin:$PATH"'),
    );
  });
});
