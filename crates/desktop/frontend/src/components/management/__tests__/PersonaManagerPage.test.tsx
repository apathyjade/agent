import { describe, it, expect, beforeEach, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { PersonaManagerPage } from '../PersonaManagerPage';
import { useStore } from '../../../store';
import * as api from '../../../api/tauri';
import type { PersonaInfo } from '../../../types';

vi.mock('../../../api/tauri', () => ({
  listPersonas: vi.fn(),
  createPersona: vi.fn(),
  updatePersona: vi.fn(),
  deletePersona: vi.fn(),
}));

vi.mock('../../common/ManagerPageLayout', () => ({
  ManagerPageLayout: ({
    children,
    headerActions,
  }: {
    children: React.ReactNode;
    headerActions?: React.ReactNode;
  }) => (
    <div>
      {headerActions}
      {children}
    </div>
  ),
}));

function makePersona(): PersonaInfo {
  return {
    id: 'p1',
    name: 'Alex',
    title: '资深 Rust 开发者',
    emoji: '🧑‍💻',
    description: '专注系统编程',
    system_prompt: 'You are Alex.',
    temperature: 0.3,
    response_style: 'concise',
    model_provider: '',
    model_name: '',
    is_default: false,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  };
}

describe('PersonaManagerPage 创建/编辑提交', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({ personas: [], personaLoading: false, personaError: null });
    vi.mocked(api.listPersonas).mockResolvedValue([]);
  });

  it('创建虚拟人：校验通过后调用 createPersona', async () => {
    const created = makePersona();
    vi.mocked(api.createPersona).mockResolvedValue(created);
    render(<PersonaManagerPage />);

    fireEvent.click(screen.getByRole('button', { name: /新建虚拟人/ }));
    expect(screen.getByText('创建虚拟人')).toBeTruthy();

    fireEvent.change(screen.getByPlaceholderText('Alex'), { target: { value: 'Alex' } });
    fireEvent.change(
      screen.getByPlaceholderText('You are Alex, a senior Rust backend developer...'),
      { target: { value: 'You are Alex.' } },
    );
    fireEvent.click(screen.getByRole('button', { name: /创建/ }));

    await waitFor(() =>
      expect(api.createPersona).toHaveBeenCalledWith(
        expect.objectContaining({ name: 'Alex', system_prompt: 'You are Alex.' }),
      ),
    );
  });

  it('编辑虚拟人：修改后调用 updatePersona', async () => {
    const persona = makePersona();
    useStore.setState({ personas: [persona] });
    vi.mocked(api.updatePersona).mockResolvedValue({ ...persona, name: 'Alex2' });
    render(<PersonaManagerPage />);

    fireEvent.click(screen.getByRole('button', { name: /编辑/ }));
    expect(screen.getByText('编辑虚拟人')).toBeTruthy();

    const nameInput = screen.getByDisplayValue('Alex');
    fireEvent.change(nameInput, { target: { value: 'Alex2' } });
    fireEvent.click(screen.getByRole('button', { name: /保存/ }));

    await waitFor(() =>
      expect(api.updatePersona).toHaveBeenCalledWith(
        persona.id,
        expect.objectContaining({ name: 'Alex2', system_prompt: 'You are Alex.' }),
      ),
    );
  });
});
