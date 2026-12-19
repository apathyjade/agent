import { describe, it, expect, beforeEach, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { SettingsModal } from '../SettingsModal';
import { useStore } from '../../../store';
import * as api from '../../../api/tauri';
import type { ProviderStatus } from '../../../types';

vi.mock('../../../api/tauri', () => ({
  listProviders: vi.fn(),
  getDefaultModel: vi.fn(),
  listSystemPrompts: vi.fn(),
  getRuntimeInstallDir: vi.fn(),
  getLifecycleConfig: vi.fn(),
  getSettings: vi.fn(),
  updateSettings: vi.fn(),
}));

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

function provider(id: string, name: string): ProviderStatus {
  return {
    id,
    name,
    client: 'openai',
    header_keys: [],
    is_custom: false,
    configured: true,
    base_url: '',
    enabled_models: [],
    available_models: [],
    requires_api_key: true,
  };
}

describe('SettingsModal', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({ providers: [], models: [], defaultModel: null, systemPrompts: [] });
    vi.mocked(api.getDefaultModel).mockResolvedValue(null);
    vi.mocked(api.listSystemPrompts).mockResolvedValue([]);
    vi.mocked(api.getRuntimeInstallDir).mockResolvedValue('');
    vi.mocked(api.getLifecycleConfig).mockResolvedValue({
      auto_title_enabled: true,
      title_model: null,
      auto_summarize_enabled: true,
      summarize_model: null,
      summarize_chunk_size: 20,
      auto_archive_enabled: false,
      archive_after_days: 30,
    });
  });

  it('关闭后数据变化，重开时重新加载并显示新数据', async () => {
    vi.mocked(api.listProviders).mockResolvedValue([provider('openai', 'OpenAI')]);
    const { rerender } = render(<SettingsModal isOpen onClose={() => {}} />);

    await waitFor(() => expect(screen.getByText('OpenAI')).toBeTruthy());
    const callsAfterFirstOpen = vi.mocked(api.listProviders).mock.calls.length;
    expect(callsAfterFirstOpen).toBeGreaterThan(0);

    // 关闭期间后端数据发生变化
    vi.mocked(api.listProviders).mockResolvedValue([provider('deepseek', 'DeepSeek')]);
    rerender(<SettingsModal isOpen={false} onClose={() => {}} />);
    expect(screen.queryByText('设置')).toBeNull();
    rerender(<SettingsModal isOpen onClose={() => {}} />);

    await waitFor(() => expect(screen.getByText('DeepSeek')).toBeTruthy());
    expect(vi.mocked(api.listProviders).mock.calls.length).toBeGreaterThan(callsAfterFirstOpen);
  });
});
