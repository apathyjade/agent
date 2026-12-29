import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { McpManagerPage } from '../McpManagerPage';
import { useStore } from '../../../store';
import type { McpConnectionInfo } from '../../../types';

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

function setVisibilityState(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
}

const baseConnection: McpConnectionInfo = {
  id: 's1',
  name: 'GitHub',
  status: 'untrusted',
  status_detail: null,
  tool_count: 0,
  tools: [],
  stats: {
    uptime_seconds: 0,
    total_calls: 0,
    error_count: 0,
    avg_latency_ms: 0,
    last_error: null,
  },
  error: null,
  server_hash: 'hash-1',
  trusted: false,
  command: 'npx',
  args: ['-y', '@anthropic/mcp-server-github'],
  env: [{ key: 'GITHUB_TOKEN', value: '***3456', sensitive: true }],
};

describe('MCP 安全能力 UI', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setVisibilityState('visible');
    useStore.setState({
      mcpConnections: [baseConnection],
      mcpLoading: false,
      mcpError: null,
      addMcpDialogOpen: false,
      newMcpName: '',
      newMcpCommand: '',
      newMcpArgs: '',
      mcpRuntimeSuggestion: null,
      mcpRuntimeChecking: false,
      logViewerServerId: null,
      logViewerOpen: false,
      logEntries: [],
      logLoading: false,
      mcpTrustDialogServerId: null,
      mcpTrustInfo: null,
      mcpTrustLoading: false,
      mcpAuditLogs: [],
      mcpAuditLoading: false,
      mcpAuditError: null,
      mcpEnvEditorServerId: null,
      fetchMcpConnections: vi.fn().mockResolvedValue(undefined),
      addMcpServer: vi.fn(),
      removeMcpServer: vi.fn(),
      connectMcpServer: vi.fn(),
      disconnectMcpServer: vi.fn(),
      restartMcpServer: vi.fn(),
      updateToolConfig: vi.fn(),
      openLogViewer: vi.fn(),
      closeLogViewer: vi.fn(),
      clearMcpError: vi.fn(),
      setNewMcpName: vi.fn(),
      setNewMcpCommand: vi.fn(),
      setNewMcpArgs: vi.fn(),
      setAddMcpDialogOpen: vi.fn(),
      setCurrentView: vi.fn(),
      openMcpTrustDialog: vi.fn().mockResolvedValue(undefined),
      closeMcpTrustDialog: vi.fn(),
      confirmMcpTrust: vi.fn().mockResolvedValue(undefined),
      revokeMcpTrust: vi.fn().mockResolvedValue(undefined),
      fetchMcpAuditLogs: vi.fn().mockResolvedValue(undefined),
      exportMcpAuditLogs: vi.fn().mockResolvedValue(''),
      clearMcpAuditLogs: vi.fn().mockResolvedValue(0),
      openMcpEnvEditor: vi.fn(),
      closeMcpEnvEditor: vi.fn(),
      updateMcpEnv: vi.fn().mockResolvedValue([]),
    });
  });

  afterEach(() => {
    setVisibilityState('visible');
  });

  it('未信任服务器展示信任入口并打开确认框', async () => {
    const openMcpTrustDialog = vi.fn().mockResolvedValue(undefined);
    useStore.setState({ openMcpTrustDialog });

    render(<McpManagerPage />);
    expect(screen.getByText('待信任')).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByText('查看并信任'));
    });
    expect(openMcpTrustDialog).toHaveBeenCalledWith('s1');
  });

  it('信任确认框展示命令与工具并确认信任', async () => {
    const confirmMcpTrust = vi.fn().mockResolvedValue(undefined);
    useStore.setState({
      mcpTrustDialogServerId: 's1',
      mcpTrustInfo: {
        server_hash: 'hash-1',
        server_name: 'GitHub',
        command: 'npx',
        args: ['-y', '@anthropic/mcp-server-github'],
        env: [{ key: 'GITHUB_TOKEN', value: '***3456', sensitive: true }],
        tools: [
          {
            name: 'create_issue',
            description: 'Create issue',
            enabled: true,
            confirmation: 'auto_allow',
          },
        ],
        trusted: false,
        trust_level: null,
        first_trusted_at: null,
        last_connected_at: null,
      },
      mcpTrustLoading: false,
      confirmMcpTrust,
      closeMcpTrustDialog: vi.fn(),
    });

    render(<McpManagerPage />);
    expect(screen.getByText('信任并连接（风险自担）')).toBeTruthy();
    expect(screen.getByText(/npx -y @anthropic\/mcp-server-github/)).toBeTruthy();
    expect(screen.getByText('create_issue')).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByText('信任并连接（风险自担）'));
    });
    expect(confirmMcpTrust).toHaveBeenCalledWith('s1', 1);
  });

  it('审计日志页加载、筛选并导出', async () => {
    const fetchMcpAuditLogs = vi.fn().mockResolvedValue(undefined);
    const exportMcpAuditLogs = vi.fn().mockResolvedValue('id,tool_name\n1,search');
    useStore.setState({
      mcpAuditLogs: [
        {
          id: 'log-1',
          server_id: 's1',
          server_name: 'GitHub',
          tool_name: 'search_issues',
          arguments_snapshot: '{"query":"bug"}',
          result_summary: '2 results',
          duration_ms: 12,
          success: true,
          error_message: null,
          confirmation_mode: 'auto_allow',
          user_confirmed: false,
          conversation_id: 'conv-1',
          agent_iteration: 1,
          created_at: '2026-12-30T00:00:00Z',
        },
      ],
      fetchMcpAuditLogs,
      exportMcpAuditLogs,
      clearMcpAuditLogs: vi.fn().mockResolvedValue(0),
    });

    render(<McpManagerPage />);
    await act(async () => {
      fireEvent.click(screen.getByText('审计日志'));
    });
    expect(fetchMcpAuditLogs).toHaveBeenCalled();
    expect(screen.getByText('search_issues')).toBeTruthy();
    expect(screen.getByText('12ms')).toBeTruthy();

    await act(async () => {
      fireEvent.change(screen.getByPlaceholderText('搜索工具名'), {
        target: { value: 'search' },
      });
      fireEvent.click(screen.getByText('查询'));
    });
    expect(fetchMcpAuditLogs).toHaveBeenLastCalledWith(
      expect.objectContaining({ tool_name: 'search' }),
    );

    await act(async () => {
      fireEvent.click(screen.getByText('导出 CSV'));
    });
    await waitFor(() => {
      expect(exportMcpAuditLogs).toHaveBeenCalledWith(expect.anything(), 'csv');
    });
  });

  it('环境变量编辑器为已设置项显示已设置并提交新值', async () => {
    const updateMcpEnv = vi.fn().mockResolvedValue([]);
    useStore.setState({
      updateMcpEnv,
      openMcpEnvEditor: (id: string) => useStore.setState({ mcpEnvEditorServerId: id }),
    });

    render(<McpManagerPage />);
    await act(async () => {
      fireEvent.click(screen.getByText('环境变量'));
    });
    expect(screen.getByText('已设置')).toBeTruthy();

    await act(async () => {
      fireEvent.change(screen.getByPlaceholderText('输入新值以覆盖'), {
        target: { value: 'ghp-new-token-9999' },
      });
      fireEvent.click(screen.getByText('保存'));
    });
    await waitFor(() => {
      expect(updateMcpEnv).toHaveBeenCalledWith(
        's1',
        [expect.objectContaining({ key: 'GITHUB_TOKEN', value: 'ghp-new-token-9999' })],
        [],
      );
    });
  });
});
