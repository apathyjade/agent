import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { MemoryManagerPage } from '../MemoryManagerPage';
import { useStore } from '../../../store';
import * as api from '../../../api/management';
import type { MemoryConfig, MemoryFilesView, McpConnectionInfo } from '../../../types';

vi.mock('../../../api/management', () => ({
  getMemoryConfig: vi.fn(),
  updateMemoryConfig: vi.fn(),
  readMemoryFile: vi.fn(),
  writeMemoryFile: vi.fn(),
  listMcpConnections: vi.fn(),
}));

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

const fileConfig: MemoryConfig = { provider: 'file', mcp: null };

const filesView: MemoryFilesView = {
  global_path: '/home/u/.config/agent/memory/MEMORY.md',
  global_content: '全局记忆内容',
  project_path: '/work/memory/MEMORY.md',
  project_content: '项目记忆内容',
};

const connection: McpConnectionInfo = {
  id: 'c1',
  name: 'mem0',
  status: 'ready',
  tool_count: 2,
  tools: [],
  stats: {
    uptime_seconds: 10,
    total_calls: 0,
    error_count: 0,
    avg_latency_ms: 0,
  },
};

describe('MemoryManagerPage provider 配置与文件编辑', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      memoryConfig: null,
      memoryFiles: null,
      memoryLoading: false,
      memorySaving: false,
      memoryError: null,
    });
    vi.mocked(api.getMemoryConfig).mockResolvedValue(fileConfig);
    vi.mocked(api.readMemoryFile).mockResolvedValue(filesView);
    vi.mocked(api.listMcpConnections).mockResolvedValue([connection]);
    vi.mocked(api.updateMemoryConfig).mockImplementation(async (config) => config);
    vi.mocked(api.writeMemoryFile).mockResolvedValue({ path: '/tmp/MEMORY.md' });
  });

  afterEach(() => {
    cleanup();
  });

  it('加载配置与记忆文件并展示全局/项目内容', async () => {
    render(<MemoryManagerPage />);

    await waitFor(() => expect(api.getMemoryConfig).toHaveBeenCalled());
    await waitFor(() => expect(api.readMemoryFile).toHaveBeenCalled());

    const globalArea = (await screen.findByLabelText('全局记忆内容')) as HTMLTextAreaElement;
    const projectArea = screen.getByLabelText('项目记忆内容') as HTMLTextAreaElement;
    expect(globalArea.value).toBe('全局记忆内容');
    expect(projectArea.value).toBe('项目记忆内容');
    expect(screen.getByText(filesView.global_path)).toBeTruthy();
    expect(screen.getByText(filesView.project_path ?? '')).toBeTruthy();
  });

  it('切到 mcp 并保存时提交完整配置', async () => {
    render(<MemoryManagerPage />);
    await screen.findByLabelText('全局记忆内容');

    fireEvent.change(screen.getByLabelText('记忆 Provider'), { target: { value: 'mcp' } });
    fireEvent.change(screen.getByLabelText('MCP 服务器'), { target: { value: 'mem0' } });
    fireEvent.change(screen.getByLabelText('召回工具名'), { target: { value: 'recall' } });
    fireEvent.change(screen.getByLabelText('召回 limit_arg'), { target: { value: 'limit' } });
    fireEvent.change(screen.getByLabelText('写入工具名'), { target: { value: 'remember' } });
    fireEvent.change(screen.getByLabelText('写入 content_shape'), {
      target: { value: 'messages' },
    });
    fireEvent.change(screen.getByLabelText('召回 extra_args'), {
      target: { value: '{"user_id":"u1"}' },
    });
    fireEvent.click(screen.getByRole('button', { name: '保存设置' }));

    await waitFor(() =>
      expect(api.updateMemoryConfig).toHaveBeenCalledWith({
        provider: 'mcp',
        mcp: {
          server: 'mem0',
          recall: {
            tool: 'recall',
            query_arg: 'query',
            limit_arg: 'limit',
            extra_args: { user_id: 'u1' },
          },
          remember: {
            tool: 'remember',
            content_arg: 'content',
            content_shape: 'messages',
            extra_args: {},
          },
        },
      }),
    );
  });

  it('extra_args 非法 JSON 时展示错误且不提交', async () => {
    render(<MemoryManagerPage />);
    await screen.findByLabelText('全局记忆内容');

    fireEvent.change(screen.getByLabelText('记忆 Provider'), { target: { value: 'mcp' } });
    fireEvent.change(screen.getByLabelText('MCP 服务器'), { target: { value: 'mem0' } });
    fireEvent.change(screen.getByLabelText('召回工具名'), { target: { value: 'recall' } });
    fireEvent.change(screen.getByLabelText('写入工具名'), { target: { value: 'remember' } });
    fireEvent.change(screen.getByLabelText('召回 extra_args'), { target: { value: 'not json' } });
    fireEvent.click(screen.getByRole('button', { name: '保存设置' }));

    expect(await screen.findByText('召回 extra_args 不是合法 JSON')).toBeTruthy();
    expect(api.updateMemoryConfig).not.toHaveBeenCalled();
  });

  it('保存全局记忆文件调用 writeMemoryFile', async () => {
    render(<MemoryManagerPage />);
    const globalArea = await screen.findByLabelText('全局记忆内容');

    fireEvent.change(globalArea, { target: { value: '新的全局记忆' } });
    fireEvent.click(screen.getByRole('button', { name: '保存全局记忆' }));

    await waitFor(() =>
      expect(api.writeMemoryFile).toHaveBeenCalledWith('global', '新的全局记忆'),
    );
  });
});
