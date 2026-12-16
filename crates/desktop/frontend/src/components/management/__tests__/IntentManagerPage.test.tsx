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
  getRoutingConfig: vi.fn(),
  setRoutingConfig: vi.fn(),
}));

vi.mock('../../../api/management', () => ({
  listInstalledSkills: vi.fn(),
  listMcpConnections: vi.fn(),
}));

import * as api from '../../../api/intent';
import type { IntentDomainInfo, IntentInfo } from '../../../api/intent';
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
    workflow: '',
    allowed_tools: [],
    skills: [],
    mcp_servers: [],
    default_agent: '',
    scope: 'global',
    enabled: true,
    version: 1,
    confidence_threshold: 0.7,
    fallback_intent: '',
    path: 'fast',
    system_prompt_appendix: '',
    model_id: '',
    max_iterations: null,
    preferred_roles: [],
    model_override: '',
    budget_cap: null,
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
    vi.mocked(api.getRoutingConfig).mockResolvedValue({
      per_turn_routing: true,
      orchestrate: false,
      clarify_max_rounds: 3,
      route_timeout_ms: 8000,
    });
    vi.mocked(api.setRoutingConfig).mockImplementation(async (config) => ({
      per_turn_routing: config.per_turn_routing ?? true,
      orchestrate: config.orchestrate ?? false,
      clarify_max_rounds: config.clarify_max_rounds ?? 3,
      route_timeout_ms: config.route_timeout_ms ?? 8000,
    }));
  });

  it('renders the routing mode card and saves config', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    expect(await screen.findByText('路由模式')).toBeTruthy();
    const rounds = await screen.findByLabelText('澄清最大轮次');
    await user.clear(rounds);
    await user.type(rounds, '5');
    await user.click(screen.getByRole('button', { name: '保存路由配置' }));

    await waitFor(() => {
      expect(api.setRoutingConfig).toHaveBeenCalledWith(
        expect.objectContaining({ clarify_max_rounds: 5 }),
      );
    });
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
        allowed_tools: ['file_system', 'custom_tool'],
      }),
    ]);
    vi.mocked(api.updateIntent).mockResolvedValue(makeIntent());

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    // An imported tool name outside the built-in set must stay visible and checked.
    const customTool = screen.getByLabelText('工具 custom_tool') as HTMLInputElement;
    expect(customTool.checked).toBe(true);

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

  it('creates an intent without sending fallback_intent', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([]);
    vi.mocked(api.createIntent).mockResolvedValue(makeIntent());

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByRole('button', { name: '新建意图' }));
    fireEvent.change(screen.getByLabelText('名称'), { target: { value: '写周报' } });
    await user.click(screen.getByRole('button', { name: '创建' }));

    await waitFor(() => expect(api.createIntent).toHaveBeenCalledTimes(1));
    const [domainId, payload] = vi.mocked(api.createIntent).mock.calls[0];
    expect(domainId).toBe('domain-1');
    expect(payload.name).toBe('写周报');
    expect(payload).not.toHaveProperty('fallback_intent');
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

  it('does not render a fallback intent control in the intent editor', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({ id: 'intent-1', name: '规划方案', fallback_intent: 'intent-2' }),
      makeIntent({ id: 'intent-2', name: '闲聊对话', sort_order: 1 }),
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(screen.queryByLabelText('兜底意图')).toBeNull();
    expect(screen.queryByText('兜底意图')).toBeNull();
  });

  it('does not render an auto_escalate control in the intent editor', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(screen.queryByLabelText(/自动升级/i)).toBeNull();
    expect(screen.queryByText(/auto_escalate/i)).toBeNull();
  });

  it('sends role config fields when editing an intent', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([makeIntent({ name: '规划方案' })]);
    vi.mocked(api.updateIntent).mockResolvedValue(makeIntent());

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));
    await user.click(screen.getByLabelText('角色 探查'));
    fireEvent.change(screen.getByLabelText('模型覆盖'), { target: { value: 'gpt-5' } });
    fireEvent.change(screen.getByLabelText('轮数上限'), { target: { value: '4' } });
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(api.updateIntent).toHaveBeenCalledTimes(1));
    expect(api.updateIntent).toHaveBeenCalledWith('intent-1', {
      preferred_roles: ['explorer'],
      model_override: 'gpt-5',
      budget_cap: 4,
    });
  });

  it('shows legacy model fields when the new config is empty', async () => {
    vi.mocked(api.listIntentDomains).mockResolvedValue([makeDomain()]);
    vi.mocked(api.getActiveIntentDomain).mockResolvedValue(makeDomain());
    vi.mocked(api.listIntents).mockResolvedValue([
      makeIntent({ name: '规划方案', model_id: 'legacy-model', max_iterations: 7 }),
    ]);

    const user = userEvent.setup();
    render(<IntentManagerPage />);

    await user.click(await screen.findByText('规划方案'));

    expect(screen.getByText(/旧字段仍生效：model_id=legacy-model/)).toBeTruthy();
    expect(screen.getByText(/max_iterations=7/)).toBeTruthy();
  });
});
