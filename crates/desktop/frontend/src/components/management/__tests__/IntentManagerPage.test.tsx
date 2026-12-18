import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

vi.mock('../../../api/intent', () => ({
  listIntentDomains: vi.fn(),
  getActiveIntentDomain: vi.fn(),
  createIntentDomain: vi.fn(),
  deleteIntentDomain: vi.fn(),
  setActiveIntentDomain: vi.fn(),
  listIntents: vi.fn(),
  createIntent: vi.fn(),
  updateIntent: vi.fn(),
  deleteIntent: vi.fn(),
  setIntentEnabled: vi.fn(),
  importIntentDomain: vi.fn(),
  exportIntentDomain: vi.fn(),
}));

vi.mock('../../../api/management', () => ({
  listInstalledSkills: vi.fn(),
  listMcpConnections: vi.fn(),
}));

vi.mock('../../../api/agents', () => ({
  listAgents: vi.fn(),
}));

vi.mock('../../../api/config', () => ({
  listTools: vi.fn(),
}));

import * as api from '../../../api/intent';
import type { IntentDomainInfo, IntentInfo } from '../../../api/intent';
import { listAgents } from '../../../api/agents';
import { listTools } from '../../../api/config';
import { listInstalledSkills, listMcpConnections } from '../../../api/management';
import { IntentManagerPage } from '../IntentManagerPage';

function makeDomain(overrides: Partial<IntentDomainInfo> = {}): IntentDomainInfo {
  return {
    id: 'domain-1',
    name: '程序开发',
    description: '内置的软件开发领域',
    is_active: true,
    source: 'builtin',
    version: 1,
    created_at: '',
    updated_at: '',
    ...overrides,
  };
}

function makeIntent(overrides: Partial<IntentInfo> = {}): IntentInfo {
  return {
    id: 'intent-1',
    domain_id: 'domain-1',
    name: '规划方案',
    description: '',
    examples: [],
    tool_permissions: {},
    skills: [],
    mcp_servers: [],
    enabled: true,
    version: 1,
    prompt_appendix: null,
    default_subagent: null,
    model_override: null,
    max_turns: null,
    sort_order: 0,
    created_at: '',
    updated_at: '',
    ...overrides,
  };
}

describe('IntentManagerPage', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(api.listIntentDomains).mockResolvedValue([]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(null);
    vi.mocked(api.listIntents).mockResolvedValue([]);
    vi.mocked(listInstalledSkills).mockResolvedValue([]);
    vi.mocked(listMcpConnections).mockResolvedValue([]);
    vi.mocked(listAgents).mockResolvedValue([]);
    vi.mocked(listTools).mockResolvedValue([]);
  });

  it('renders empty state when no active domain', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([
      makeDomain({ id: 'domain-1', is_active: false }),
    ]);

    render(<IntentManagerPage />);

    expect(await screen.findByText('没有默认领域')).toBeTruthy();
    expect(screen.getByText(/请选择或新建一个领域/)).toBeTruthy();
    // The right column (and its create-intent action) must not render without an active domain.
    expect(screen.queryByRole('button', { name: '新建意图' })).toBeNull();
  });

  it('disables the enable toggle on the last enabled intent', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({ id: 'intent-1', name: '规划方案', enabled: true }),
      makeIntent({ id: 'intent-2', name: '闲聊对话', enabled: false, sort_order: 1 }),
    ]);

    render(<IntentManagerPage />);

    const toggles = await screen.findAllByRole('switch');
    expect(toggles).toHaveLength(2);

    const enabledToggle = toggles.find((el) => el.getAttribute('aria-checked') === 'true');
    expect(enabledToggle).toBeTruthy();
    expect((enabledToggle as HTMLButtonElement).disabled).toBe(true);
    expect(enabledToggle?.getAttribute('title')).toContain('最后一个');
  });

  it('surfaces an error when a delete is rejected', async () => {
    const active = makeDomain({ id: 'domain-1', name: '程序开发', is_active: true });
    const other = makeDomain({
      id: 'domain-2',
      name: '写作',
      is_active: false,
      source: 'user',
      description: '',
    });

    vi.mocked(api.listIntentDomains).mockResolvedValue([active, other]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(active);
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent()]);
    vi.mocked(api.deleteIntentDomain).mockRejectedValue('领域内仍有意图，无法删除');

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByLabelText('删除领域 写作'));
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    expect(await screen.findByText(/领域内仍有意图/)).toBeTruthy();
  });

  it('sends only the changed field when editing a description', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({
        id: 'intent-1',
        name: '规划方案',
        description: '旧描述',
        tool_permissions: { file_system: 'allow', custom_tool: 'deny' },
      }),
    ]);
    vi.mocked(api.updateIntent).mockResolvedValue(makeIntent());

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    // An imported tool name outside the built-in set must stay visible with its permission.
    const customTool = screen.getByLabelText('工具 custom_tool') as HTMLSelectElement;
    expect(customTool.value).toBe('deny');

    const description = screen.getByLabelText('描述');
    fireEvent.change(description, { target: { value: '只改描述' } });
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(api.updateIntent).toHaveBeenCalledTimes(1));
    expect(api.updateIntent).toHaveBeenCalledWith('intent-1', { description: '只改描述' });
  });

  it('surfaces an error when an intent delete is rejected', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({ id: 'intent-1', name: '规划方案', enabled: true }),
    ]);
    vi.mocked(api.deleteIntent).mockRejectedValue('不能删除领域内最后一个启用的意图');

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));
    await user.click(screen.getByRole('button', { name: '删除意图' }));
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    expect(await screen.findByText(/最后一个启用的意图/)).toBeTruthy();
    expect(api.deleteIntent).toHaveBeenCalledWith('intent-1');
  });

  it('sends bound skills and mcp servers on create', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([]);
    vi.mocked(api.createIntent).mockResolvedValue(makeIntent());
    vi.mocked(listInstalledSkills).mockResolvedValue([
      {
        name: 'review',
        description: '',
        scope: 'global',
        agents: [],
        status: 'installed',
        has_skill_md: true,
      },
    ]);
    vi.mocked(listMcpConnections).mockResolvedValue([
      {
        id: 'mcp-1',
        name: 'linear',
        status: 'ready',
        tool_count: 0,
        tools: [],
        stats: {
          uptime_seconds: 0,
          total_calls: 0,
          error_count: 0,
          avg_latency_ms: 0,
        },
      },
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByRole('button', { name: '新建意图' }));
    fireEvent.change(screen.getByLabelText('名称'), { target: { value: '评审' } });
    await user.click(await screen.findByLabelText('技能 review'));
    await user.click(await screen.findByLabelText('服务器 linear'));
    await user.click(screen.getByRole('button', { name: '创建' }));

    await waitFor(() => expect(api.createIntent).toHaveBeenCalledTimes(1));
    const [, payload] = vi.mocked(api.createIntent).mock.calls[0];
    expect(payload.skills).toEqual(['review']);
    expect(payload.mcp_servers).toEqual(['linear']);
  });

  it('does not render obsolete intent fields in the intent editor', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(screen.queryByLabelText('兜底意图')).toBeNull();
    expect(screen.queryByLabelText('路径')).toBeNull();
    expect(screen.queryByLabelText(/自动升级/i)).toBeNull();
    expect(screen.queryByLabelText(/角色/)).toBeNull();
    expect(screen.queryByText(/旧字段仍生效/)).toBeNull();
    expect(screen.queryByText(/仅存储/)).toBeNull();
  });

  it('sends capability package fields when editing an intent', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);
    vi.mocked(api.updateIntent).mockResolvedValue(makeIntent());
    vi.mocked(listAgents).mockResolvedValue([
      {
        id: 'reviewer',
        description: '评审子 agent',
        mode: 'subagent',
        source: 'builtin',
        hidden: false,
        disabled: false,
      },
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));
    await user.selectOptions(screen.getByLabelText('工具 file_system'), 'allow');
    fireEvent.change(screen.getByLabelText('提示词附录'), { target: { value: '补充说明' } });
    await user.selectOptions(await screen.findByLabelText('默认执行子 agent'), 'reviewer');
    fireEvent.change(screen.getByLabelText('模型覆盖'), { target: { value: 'gpt-5' } });
    fireEvent.change(screen.getByLabelText('轮数上限'), { target: { value: '4' } });
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(api.updateIntent).toHaveBeenCalledTimes(1));
    expect(api.updateIntent).toHaveBeenCalledWith('intent-1', {
      tool_permissions: { file_system: 'allow' },
      prompt_appendix: '补充说明',
      default_subagent: 'reviewer',
      model_override: 'gpt-5',
      max_turns: 4,
    });
  });

  it('shows capability summary and dangling reference hints on intent cards', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({
        id: 'intent-1',
        name: '规划方案',
        tool_permissions: { file_system: 'allow' },
        skills: ['missing-skill'],
        mcp_servers: ['gone-server'],
        default_subagent: 'ghost-agent',
      }),
    ]);
    vi.mocked(listInstalledSkills).mockResolvedValue([
      {
        name: 'review',
        description: '',
        scope: 'global',
        agents: [],
        status: 'installed',
        has_skill_md: true,
      },
    ]);
    vi.mocked(listMcpConnections).mockResolvedValue([]);
    vi.mocked(listAgents).mockResolvedValue([]);

    render(<IntentManagerPage />);

    expect(await screen.findByText('1 项工具权限 · 1 个技能 · 1 个 MCP')).toBeTruthy();
    const badge = screen.getByText('3 处引用缺失');
    const details = badge.getAttribute('title') ?? '';
    expect(details).toMatch(/技能缺失：missing-skill/);
    expect(details).toMatch(/MCP 缺失：gone-server/);
    expect(details).toMatch(/子 agent 缺失：ghost-agent/);
  });

  it('lists real registry tools grouped by category with visible names', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);
    vi.mocked(listTools).mockResolvedValue([
      {
        name: 'read_file',
        description: '读取工作区文件内容',
        parameters: {},
        enabled: true,
        read_only: true,
        destructive: false,
        open_world: false,
        source: 'builtin',
        category: 'file',
        default_enabled: true,
      },
      {
        name: 'shell_exec',
        description: '在工作区执行命令',
        parameters: {},
        enabled: false,
        read_only: false,
        destructive: true,
        open_world: false,
        source: 'builtin',
        category: 'exec',
        default_enabled: false,
      },
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(await screen.findByText('read_file')).toBeTruthy();
    expect(screen.getByText('读取工作区文件内容')).toBeTruthy();
    expect(screen.getByText('shell_exec')).toBeTruthy();
    expect(screen.getByText('系统未启用')).toBeTruthy();
    expect(screen.getByLabelText('工具 read_file')).toBeTruthy();
    expect(screen.getByLabelText('工具 shell_exec')).toBeTruthy();
  });

  it('keeps imported unknown tool names in the permission list', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({
        name: '规划方案',
        tool_permissions: { legacy_tool: 'deny' },
      }),
    ]);
    vi.mocked(listTools).mockResolvedValue([
      {
        name: 'read_file',
        description: '读取工作区文件内容',
        parameters: {},
        enabled: true,
        read_only: true,
        destructive: false,
        open_world: false,
        source: 'builtin',
        category: 'file',
        default_enabled: true,
      },
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(await screen.findByText('legacy_tool')).toBeTruthy();
    expect((screen.getByLabelText('工具 legacy_tool') as HTMLSelectElement).value).toBe('deny');
  });

  it('shows the selected subagent description below the select', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);
    vi.mocked(listAgents).mockResolvedValue([
      {
        id: 'reviewer',
        description: '负责代码评审并给出可执行修改意见的子 agent',
        mode: 'subagent',
        source: 'builtin',
        hidden: false,
        disabled: false,
      },
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));
    const select = await screen.findByLabelText('默认执行子 agent');
    const option = select.querySelector('option[value="reviewer"]');
    expect(option?.textContent).toBe('reviewer');
    expect(screen.queryByText('负责代码评审并给出可执行修改意见的子 agent')).toBeNull();

    await user.selectOptions(select, 'reviewer');
    expect(screen.getByText('负责代码评审并给出可执行修改意见的子 agent')).toBeTruthy();
  });
});
