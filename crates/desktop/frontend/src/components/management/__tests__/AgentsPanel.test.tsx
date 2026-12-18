import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { message } from 'antd';

vi.mock('antd', async (importOriginal) => {
  const actual = await importOriginal<typeof import('antd')>();
  return {
    ...actual,
    message: {
      ...actual.message,
      error: vi.fn(),
      success: vi.fn(),
    },
  };
});

vi.mock('../../../api/agents', () => ({
  listAgents: vi.fn(),
  getAgent: vi.fn(),
  deleteAgent: vi.fn(),
  saveAgent: vi.fn(),
  renderAgent: vi.fn(),
  parseAgent: vi.fn(),
}));

import { deleteAgent, getAgent, listAgents } from '../../../api/agents';
import type { AgentDetail, AgentSummary } from '../../../types';
import { AgentsPanel } from '../AgentsPanel';

const summary = (over: Partial<AgentSummary> = {}): AgentSummary => ({
  id: 'planner',
  description: '规划任务',
  mode: 'primary',
  source: 'builtin',
  skills: [],
  mcp_servers: [],
  hidden: false,
  disabled: false,
  ...over,
});

const detail = (over: Partial<AgentDetail> = {}): AgentDetail => ({
  id: 'reviewer',
  source: 'project',
  editable: true,
  raw: '---\ndescription: 审阅\n---\nBody',
  description: '审阅',
  mode: 'subagent',
  model: null,
  tools: [],
  skills: [],
  mcp_servers: [],
  permissions: [],
  steps: null,
  hidden: false,
  color: null,
  disabled: false,
  system: 'Body',
  ...over,
});

describe('AgentsPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('渲染列表并在内置行隐藏删除按钮', async () => {
    vi.mocked(listAgents).mockResolvedValue([
      summary({ id: 'planner', description: '规划任务', source: 'builtin' }),
      summary({ id: 'reviewer', description: '审阅', source: 'project', mode: 'subagent' }),
    ]);
    render(<AgentsPanel />);

    await screen.findByText('reviewer');
    const plannerRow = screen.getByText('planner').closest('tr');
    const reviewerRow = screen.getByText('reviewer').closest('tr');
    expect(plannerRow).toBeTruthy();
    expect(reviewerRow).toBeTruthy();

    expect(within(plannerRow as HTMLElement).queryByRole('button', { name: /删\s*除/ })).toBeNull();
    expect(
      within(reviewerRow as HTMLElement).getByRole('button', { name: /删\s*除/ }),
    ).toBeTruthy();
  });

  it('点击新建打开抽屉', async () => {
    vi.mocked(listAgents).mockResolvedValue([]);
    render(<AgentsPanel />);

    fireEvent.click(screen.getByRole('button', { name: '新建 Agent' }));

    await screen.findByText('新建 Agent', { selector: '.ant-drawer-title' });
    expect(screen.getByText('结构化表单编辑')).toBeTruthy();
  });

  it('点击行调用 getAgent 并打开编辑抽屉', async () => {
    vi.mocked(listAgents).mockResolvedValue([
      summary({ id: 'reviewer', description: '审阅', source: 'project', mode: 'subagent' }),
    ]);
    vi.mocked(getAgent).mockResolvedValue(detail());
    render(<AgentsPanel />);

    fireEvent.click(await screen.findByText('reviewer'));

    await waitFor(() => expect(getAgent).toHaveBeenCalledWith('reviewer'));
    await screen.findByText('编辑 Agent：reviewer');
  });

  it('删除项目定义后刷新列表', async () => {
    vi.mocked(listAgents)
      .mockResolvedValueOnce([
        summary({ id: 'reviewer', description: '审阅', source: 'project', mode: 'subagent' }),
      ])
      .mockResolvedValueOnce([]);
    vi.mocked(deleteAgent).mockResolvedValue({ removed: true });
    render(<AgentsPanel />);

    const row = (await screen.findByText('reviewer')).closest('tr') as HTMLElement;
    fireEvent.click(within(row).getByRole('button', { name: /删\s*除/ }));

    const confirm = await screen.findByRole('button', { name: /^(OK|确\s*定)$/ });
    fireEvent.click(confirm);

    await waitFor(() => expect(deleteAgent).toHaveBeenCalledWith('project', 'reviewer'));
    await waitFor(() => expect(listAgents).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(vi.mocked(message.success)).toHaveBeenCalled());
  });
});
