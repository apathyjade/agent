import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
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
  getAgent: vi.fn(),
  saveAgent: vi.fn(),
  deleteAgent: vi.fn(),
  renderAgent: vi.fn(),
  parseAgent: vi.fn(),
}));

import { parseAgent, renderAgent, saveAgent } from '../../../api/agents';
import type { AgentDetail } from '../../../types';
import { AgentEditDrawer } from '../AgentEditDrawer';

const mkDetail = (over: Partial<AgentDetail> = {}): AgentDetail => ({
  id: 'reviewer',
  source: 'project',
  editable: true,
  raw: '---\ndescription: x\n---\nBody',
  description: 'x',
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

const renderDrawer = (props: {
  mode: 'create' | 'edit';
  detail: AgentDetail | null;
  onClose?: () => void;
  onSaved?: (detail: AgentDetail) => void;
}) => {
  const onClose = props.onClose ?? vi.fn();
  const onSaved = props.onSaved ?? vi.fn();
  const result = render(
    <AgentEditDrawer
      open
      mode={props.mode}
      detail={props.detail}
      onClose={onClose}
      onSaved={onSaved}
    />,
  );
  return { ...result, onClose, onSaved };
};

describe('AgentEditDrawer', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('新建表单保存时提交 project 来源与 fields', async () => {
    const saved = mkDetail({
      id: 'new-agent',
      description: '新说明',
      raw: '---\ndescription: 新说明\n---\n',
    });
    vi.mocked(saveAgent).mockResolvedValue(saved);
    const onSaved = vi.fn();
    const onClose = vi.fn();
    renderDrawer({ mode: 'create', detail: null, onSaved, onClose });

    fireEvent.change(screen.getByLabelText('agent-id'), { target: { value: 'new-agent' } });
    fireEvent.change(screen.getByLabelText('agent-description'), {
      target: { value: '新说明' },
    });
    fireEvent.click(screen.getByRole('button', { name: /保\s*存/ }));

    await waitFor(() => expect(saveAgent).toHaveBeenCalledTimes(1));
    const input = vi.mocked(saveAgent).mock.calls[0][0];
    expect(input.source).toBe('project');
    expect(input.id).toBe('new-agent');
    expect(input.mode).toBe('fields');
    expect(input.original_id).toBeUndefined();
    expect(input.fields?.description).toBe('新说明');
    expect(onSaved).toHaveBeenCalledWith(saved);
    expect(onClose).toHaveBeenCalled();
  });

  it('表单切源码调用 renderAgent 并展示原文', async () => {
    const raw = '---\ndescription: x\n---\nBody';
    vi.mocked(renderAgent).mockResolvedValue({ raw });
    renderDrawer({ mode: 'create', detail: null });

    fireEvent.click(screen.getByText('源码'));

    await waitFor(() => expect(renderAgent).toHaveBeenCalledTimes(1));
    const textarea = (await screen.findByLabelText('agent-raw')) as HTMLTextAreaElement;
    expect(textarea.value).toBe(raw);
  });

  it('源码切回表单调用 parseAgent，失败时留在源码模式', async () => {
    vi.mocked(renderAgent).mockResolvedValue({ raw: '---\ndescription: x\n---\n' });
    vi.mocked(parseAgent).mockRejectedValue(new Error('bad yaml'));
    renderDrawer({ mode: 'create', detail: null });

    fireEvent.click(screen.getByText('源码'));
    await screen.findByLabelText('agent-raw');

    fireEvent.click(screen.getByText('表单'));

    await waitFor(() => expect(parseAgent).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(vi.mocked(message.error)).toHaveBeenCalled());
    expect(screen.getByLabelText('agent-raw')).toBeTruthy();
  });

  it('编辑保存传 original_id 以支持改名', async () => {
    const detail = mkDetail();
    vi.mocked(saveAgent).mockResolvedValue(mkDetail({ id: 'team/reviewer' }));
    renderDrawer({ mode: 'edit', detail });

    fireEvent.change(screen.getByLabelText('agent-id'), {
      target: { value: 'team/reviewer' },
    });
    fireEvent.click(screen.getByRole('button', { name: /保\s*存/ }));

    await waitFor(() => expect(saveAgent).toHaveBeenCalledTimes(1));
    const input = vi.mocked(saveAgent).mock.calls[0][0];
    expect(input.original_id).toBe('reviewer');
    expect(input.id).toBe('team/reviewer');
  });

  it('内置项只读并提供复制按钮', async () => {
    const detail = mkDetail({
      id: 'planner',
      source: 'builtin',
      editable: false,
      description: '规划者',
    });
    vi.mocked(saveAgent).mockResolvedValue(
      mkDetail({ id: 'planner', source: 'global', editable: true, description: '规划者' }),
    );
    renderDrawer({ mode: 'edit', detail });

    expect(screen.queryByRole('button', { name: /保\s*存/ })).toBeNull();
    const copyGlobal = screen.getByRole('button', { name: '复制为全局' });
    expect(screen.getByRole('button', { name: '复制为项目' })).toBeTruthy();

    fireEvent.click(copyGlobal);

    await waitFor(() => expect(saveAgent).toHaveBeenCalledTimes(1));
    const input = vi.mocked(saveAgent).mock.calls[0][0];
    expect(input.source).toBe('global');
    expect(input.id).toBe('planner');
    expect(input.mode).toBe('fields');
    expect(input.fields?.description).toBe('规划者');
  });
});
