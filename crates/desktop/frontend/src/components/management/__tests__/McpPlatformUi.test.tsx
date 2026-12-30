import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { McpManagerPage } from '../McpManagerPage';
import { ConversationMcpSettings } from '../../session/ConversationMcpSettings';
import { useStore } from '../../../store';
import type { McpConnectionInfo, McpMarketItem } from '../../../types';

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

function setVisibilityState(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
}

const linearItem: McpMarketItem = {
  id: 'linear-http',
  name: 'Linear',
  description: 'Manage issues in Linear.',
  source: 'builtin',
  transport: 'streamable_http',
  command: '',
  args: [],
  package: '',
  url: 'https://mcp.linear.app/mcp',
  required_env: [
    {
      key: 'LINEAR_API_KEY',
      required: true,
      sensitive: true,
      description: 'Linear API key',
    },
  ],
  tools: [
    { name: 'list_issues', description: 'List issues', risk: 'safe' },
    { name: 'delete_issue', description: 'Delete issue', risk: 'high' },
  ],
  tags: ['linear', 'http'],
  stars: 120,
};

const githubConnection: McpConnectionInfo = {
  id: 'conn-github',
  name: 'github',
  status: 'ready',
  tool_count: 1,
  tools: [],
  stats: { uptime_seconds: 0, total_calls: 0, error_count: 0, avg_latency_ms: 0 },
  transport: 'stdio',
};

const filesConnection: McpConnectionInfo = {
  id: 'conn-files',
  name: 'files',
  status: 'ready',
  tool_count: 1,
  tools: [],
  stats: { uptime_seconds: 0, total_calls: 0, error_count: 0, avg_latency_ms: 0 },
  transport: 'streamable_http',
};

describe('MCP 市场与对话级绑定 UI', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setVisibilityState('visible');
    useStore.setState({
      mcpConnections: [],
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
      mcpTemplates: [],
      mcpTemplatesLoading: false,
      mcpParsedCommand: null,
      mcpParseLoading: false,
      mcpParseError: null,
      mcpMarketItems: [],
      mcpMarketQuery: '',
      mcpMarketSource: 'builtin',
      mcpMarketPage: 1,
      mcpMarketTotal: 0,
      mcpMarketDegraded: false,
      mcpMarketLoading: false,
      mcpMarketError: null,
      mcpMarketDetail: null,
      mcpMarketDetailLoading: false,
      mcpMarketInstalling: false,
      fetchMcpConnections: vi.fn().mockResolvedValue(undefined),
      fetchMcpTemplates: vi.fn().mockResolvedValue(undefined),
      clearMcpError: vi.fn(),
      setAddMcpDialogOpen: vi.fn(),
      setCurrentView: vi.fn(),
      fetchMcpAuditLogs: vi.fn().mockResolvedValue(undefined),
      exportMcpAuditLogs: vi.fn().mockResolvedValue(''),
      clearMcpAuditLogs: vi.fn().mockResolvedValue(0),
      openMcpEnvEditor: vi.fn(),
      closeMcpEnvEditor: vi.fn(),
      openLogViewer: vi.fn(),
      closeLogViewer: vi.fn(),
      updateToolConfig: vi.fn(),
      testMcpConnection: vi.fn(),
      updateSessionMcpBindings: vi.fn().mockResolvedValue(true),
    });
  });

  afterEach(() => {
    setVisibilityState('visible');
  });

  it('市场页搜索内置条目并一键安装', async () => {
    const searchMcpMarket = vi.fn().mockImplementation(async () => {
      useStore.setState({
        mcpMarketItems: [linearItem],
        mcpMarketTotal: 1,
        mcpMarketPage: 1,
      });
    });
    const openMcpMarketDetail = vi.fn().mockImplementation(async () => {
      useStore.setState({ mcpMarketDetail: linearItem });
    });
    const closeMcpMarketDetail = vi.fn().mockImplementation(() => {
      useStore.setState({ mcpMarketDetail: null });
    });
    const installMcpFromMarket = vi.fn().mockResolvedValue(true);
    useStore.setState({
      searchMcpMarket,
      openMcpMarketDetail,
      closeMcpMarketDetail,
      installMcpFromMarket,
    });

    render(<McpManagerPage />);
    await act(async () => {
      fireEvent.click(screen.getByText('市场'));
    });
    await waitFor(() => {
      expect(searchMcpMarket).toHaveBeenCalledWith({ page: 1 });
    });
    expect(screen.getByText('Linear')).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByText('Linear'));
    });
    expect(openMcpMarketDetail).toHaveBeenCalledWith('linear-http', 'builtin');
    expect(screen.getByText('list_issues')).toBeTruthy();
    expect(screen.getByText('delete_issue')).toBeTruthy();

    await act(async () => {
      fireEvent.change(screen.getByLabelText('输入 LINEAR_API_KEY'), {
        target: { value: 'lin-key-1234' },
      });
      fireEvent.click(screen.getByText('一键安装'));
    });
    await waitFor(() => {
      expect(installMcpFromMarket).toHaveBeenCalledWith('linear-http', 'Linear', [
        { key: 'LINEAR_API_KEY', value: 'lin-key-1234', sensitive: true },
      ]);
    });
  });

  it('对话 MCP 设置保存选定服务子集', async () => {
    const updateSessionMcpBindings = vi.fn().mockResolvedValue(true);
    useStore.setState({
      currentSession: {
        id: 'sess-1',
        title: '测试',
        model_id: 'test-model',
        created_at: '2026-01-01T00:00:00Z',
        updated_at: '2026-01-01T00:00:00Z',
        linked_mcp_servers: [],
      },
      mcpConnections: [githubConnection, filesConnection],
      fetchMcpConnections: vi.fn().mockResolvedValue(undefined),
      updateSessionMcpBindings,
    });

    render(<ConversationMcpSettings />);
    await act(async () => {
      fireEvent.click(screen.getByTitle('会话 MCP 绑定'));
    });
    expect(screen.getByText('github')).toBeTruthy();
    expect(screen.getByText('files')).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByText('github'));
    });
    await act(async () => {
      fireEvent.click(screen.getByText('保存'));
    });
    await waitFor(() => {
      expect(updateSessionMcpBindings).toHaveBeenCalledWith('sess-1', ['files']);
    });
  });
});
