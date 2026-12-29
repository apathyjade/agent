import { describe, it, expect, beforeEach, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { PromptCatalogSection } from '../PromptCatalogSection';
import { useStore } from '../../../store';
import type { PromptCatalogItem } from '../../../api/prompts';

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

function item(
  id: string,
  title: string,
  category: string,
  source: PromptCatalogItem['source'] = 'builtin',
  invalid = false,
): PromptCatalogItem {
  return {
    id,
    title,
    category,
    description: '',
    source,
    body: `${title} 正文`,
    invalid,
  };
}

const catalog: PromptCatalogItem[] = [
  item('task_protocol.common', '任务协议通用', 'task_protocol'),
  item('task_protocol.auto', '任务协议 auto', 'task_protocol'),
  item('task_protocol.todo', '任务协议 todo', 'task_protocol'),
  item('task_protocol.dag', '任务协议 dag', 'task_protocol'),
  item('role.editor', '编辑角色', 'role', 'global'),
  item('role.runner', '执行角色', 'role', 'global', true),
];

describe('PromptCatalogSection', () => {
  const fetchPromptCatalog = vi.fn();
  const savePromptOverride = vi.fn(() => Promise.resolve());
  const resetPromptOverride = vi.fn(() => Promise.resolve());
  const resetAllPromptOverrides = vi.fn(() => Promise.resolve());

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      promptCatalog: catalog,
      promptCatalogLoading: false,
      promptCatalogError: null,
      fetchPromptCatalog,
      savePromptOverride,
      resetPromptOverride,
      resetAllPromptOverrides,
    });
  });

  it('按分类分组显示任务协议条目', () => {
    render(<PromptCatalogSection />);

    expect(screen.getByText('任务协议')).toBeDefined();
    expect(screen.getByText('角色')).toBeDefined();
    expect(screen.getByText('任务协议通用')).toBeDefined();
    expect(screen.getByText('任务协议 auto')).toBeDefined();
    expect(screen.getByText('任务协议 todo')).toBeDefined();
    expect(screen.getByText('任务协议 dag')).toBeDefined();
  });

  it('不再展示已移除的 routing 提示词分类与文案', () => {
    useStore.setState({
      promptCatalog: [...catalog, item('legacy.scope', '旧范围', 'routing')],
    });
    render(<PromptCatalogSection />);

    expect(screen.queryByText(/路由/)).toBeNull();
  });

  it('恢复默认先确认再删除全局覆盖', async () => {
    render(<PromptCatalogSection />);

    fireEvent.click(screen.getByText('编辑角色'));
    fireEvent.click(screen.getByRole('button', { name: /恢复默认/ }));

    expect(resetPromptOverride).not.toHaveBeenCalled();

    fireEvent.click(screen.getByText('确认恢复'));

    await waitFor(() => expect(resetPromptOverride).toHaveBeenCalledWith('role.editor', 'global'));
  });

  it('内置默认条目禁用恢复按钮', () => {
    render(<PromptCatalogSection />);

    fireEvent.click(screen.getByText('任务协议通用'));
    const button = screen.getByRole('button', { name: /恢复默认/ }) as HTMLButtonElement;

    expect(button.disabled).toBe(true);
  });

  it('展示覆盖无效徽标', () => {
    render(<PromptCatalogSection />);

    expect(screen.getByText('覆盖无效')).toBeDefined();
  });

  it('选中后正文默认只读且保存禁用', () => {
    render(<PromptCatalogSection />);

    fireEvent.click(screen.getByText('编辑角色'));

    const textarea = screen.getByRole('textbox') as HTMLTextAreaElement;
    expect(textarea.readOnly).toBe(true);

    const saveButton = screen.getByRole('button', { name: /保存/ }) as HTMLButtonElement;
    expect(saveButton.disabled).toBe(true);
  });

  it('确认编辑后解锁正文并展示契约提示', async () => {
    render(<PromptCatalogSection />);

    fireEvent.click(screen.getByText('编辑角色'));
    fireEvent.click(screen.getByRole('button', { name: /^编辑$/ }));

    expect(screen.getByText(/确认编辑「编辑角色」/)).toBeDefined();

    fireEvent.click(screen.getByText('确认编辑'));

    await waitFor(() => {
      const textarea = screen.getByRole('textbox') as HTMLTextAreaElement;
      expect(textarea.readOnly).toBe(false);
    });

    const saveButton = screen.getByRole('button', { name: /保存/ }) as HTMLButtonElement;
    expect(saveButton.disabled).toBe(false);
  });

  it('切换条目后回到只读', async () => {
    render(<PromptCatalogSection />);

    fireEvent.click(screen.getByText('编辑角色'));
    fireEvent.click(screen.getByRole('button', { name: /^编辑$/ }));
    fireEvent.click(screen.getByText('确认编辑'));

    await waitFor(() =>
      expect((screen.getByRole('textbox') as HTMLTextAreaElement).readOnly).toBe(false),
    );

    fireEvent.click(screen.getByText('执行角色'));

    await waitFor(() =>
      expect((screen.getByRole('textbox') as HTMLTextAreaElement).readOnly).toBe(true),
    );
  });
});
