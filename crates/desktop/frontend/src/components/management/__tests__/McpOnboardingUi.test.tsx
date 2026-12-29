import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { McpManagerPage } from '../McpManagerPage';
import { useStore } from '../../../store';
import type { McpTemplate, ParsedMcpCommand } from '../../../types';

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

function setVisibilityState(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
}

const githubTemplate: McpTemplate = {
  id: 'github',
  name: 'GitHub API',
  description: 'Read repositories, issues and pull requests.',
  package: '@anthropic/mcp-server-github',
  command: 'npx',
  args: ['-y', '@anthropic/mcp-server-github'],
  tools: [
    { name: 'search_repos', description: 'Search repos', risk: 'safe' },
    { name: 'create_repo', description: 'Create repo', risk: 'high' },
  ],
  required_env: [
    {
      key: 'GITHUB_TOKEN',
      required: true,
      sensitive: true,
      description: 'Personal access token',
    },
  ],
  source: 'builtin',
  tags: ['git'],
};

const slackParsed: ParsedMcpCommand = {
  command: 'npx',
  args: ['-y', '@anthropic/mcp-server-slack'],
  suggested_name: 'Slack',
  template_id: 'slack',
  required_env: [
    {
      key: 'SLACK_TOKEN',
      required: true,
      sensitive: true,
      description: 'Slack token',
    },
  ],
  raw_input: 'npx -y @anthropic/mcp-server-slack',
};

describe('MCP 模板与命令粘贴安装 UI', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setVisibilityState('visible');
    useStore.setState({
      mcpConnections: [],
      mcpLoading: false,
      mcpError: null,
      addMcpDialogOpen: true,
      newMcpName: '',
      newMcpCommand: 'npx',
      newMcpArgs: '',
      mcpRuntimeSuggestion: null,
      mcpRuntimeChecking: false,
      logViewerServerId: null,
      logViewerOpen: false,
      logEntries: [],
      logLoading: false,
      mcpTemplates: [githubTemplate],
      mcpTemplatesLoading: false,
      mcpParsedCommand: null,
      mcpParseLoading: false,
      mcpParseError: null,
      fetchMcpConnections: vi.fn().mockResolvedValue(undefined),
      fetchMcpTemplates: vi.fn().mockResolvedValue(undefined),
      addMcpServer: vi.fn(),
      installMcpTemplate: vi.fn().mockResolvedValue(undefined),
      addMcpServerFromCommand: vi.fn().mockResolvedValue(undefined),
      parseMcpCommand: vi.fn().mockImplementation(async (input: string) => {
        if (input.includes('slack')) {
          useStore.setState({ mcpParsedCommand: slackParsed, mcpParseError: null });
          return slackParsed;
        }
        return null;
      }),
      clearMcpParsedCommand: vi.fn(),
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

  it('从模板选择 GitHub 并填写所需环境变量后安装', async () => {
    const installMcpTemplate = vi.fn().mockResolvedValue(undefined);
    useStore.setState({ installMcpTemplate });

    render(<McpManagerPage />);
    expect(screen.getByText('从模板添加')).toBeTruthy();
    expect(screen.getByText('GitHub API')).toBeTruthy();
    expect(screen.getByText('create_repo')).toBeTruthy();

    await act(async () => {
      fireEvent.click(screen.getByText('使用模板'));
    });
    expect(screen.getByLabelText('输入 GITHUB_TOKEN')).toBeTruthy();

    await act(async () => {
      fireEvent.change(screen.getByLabelText('输入 GITHUB_TOKEN'), {
        target: { value: 'ghp-template-token-1234' },
      });
      fireEvent.click(screen.getByText('安装模板'));
    });
    await waitFor(() => {
      expect(installMcpTemplate).toHaveBeenCalledWith('github', 'GitHub API', [
        { key: 'GITHUB_TOKEN', value: 'ghp-template-token-1234', sensitive: true },
      ]);
    });
  });

  it('粘贴 npx 命令解析出 Slack 及 SLACK_TOKEN 并安装', async () => {
    const addMcpServerFromCommand = vi.fn().mockResolvedValue(undefined);
    const parseMcpCommand = vi.fn().mockImplementation(async (input: string) => {
      expect(input).toBe('npx -y @anthropic/mcp-server-slack');
      useStore.setState({ mcpParsedCommand: slackParsed, mcpParseError: null });
      return slackParsed;
    });
    useStore.setState({ addMcpServerFromCommand, parseMcpCommand });

    render(<McpManagerPage />);
    await act(async () => {
      fireEvent.click(screen.getByText('粘贴命令'));
    });
    const textarea = screen.getByPlaceholderText(/粘贴 MCP 启动命令/);
    await act(async () => {
      fireEvent.change(textarea, {
        target: { value: 'npx -y @anthropic/mcp-server-slack' },
      });
      fireEvent.click(screen.getByText('解析命令'));
    });
    await waitFor(() => {
      expect(parseMcpCommand).toHaveBeenCalledWith('npx -y @anthropic/mcp-server-slack');
    });
    expect(screen.getByText('Slack')).toBeTruthy();
    expect(screen.getByLabelText('输入 SLACK_TOKEN')).toBeTruthy();

    await act(async () => {
      fireEvent.change(screen.getByLabelText('输入 SLACK_TOKEN'), {
        target: { value: 'xoxb-slack-token-5678' },
      });
      fireEvent.click(screen.getByText('安装命令'));
    });
    await waitFor(() => {
      expect(addMcpServerFromCommand).toHaveBeenCalledWith(
        'npx -y @anthropic/mcp-server-slack',
        'Slack',
        [{ key: 'SLACK_TOKEN', value: 'xoxb-slack-token-5678', sensitive: true }],
      );
    });
  });
});
