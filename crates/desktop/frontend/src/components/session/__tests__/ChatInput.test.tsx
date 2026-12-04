import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useStore } from '../../../store';
import { ChatInput } from '../ChatInput';

const baseSession = {
  id: 'session-1',
  title: '测试',
  model_id: 'm1',
  created_at: '',
  updated_at: '',
};

describe('ChatInput intent domain gate', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useStore.setState({
      currentSession: baseSession,
      messages: [],
      intentDomainId: null,
      intentDomainName: null,
      intentDomainMode: 'none',
      personas: [],
      fetchPersonas: vi.fn(),
    });
  });

  it('blocks sending and prompts to pick a domain before the first message', async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    render(<ChatInput onSend={onSend} />);

    const textarea = screen.getByRole('textbox');
    await user.type(textarea, '你好');
    await user.click(screen.getByLabelText('发送'));

    expect(onSend).not.toHaveBeenCalled();
    expect(screen.getByText('先选择意图领域')).toBeTruthy();
    // 阻止发送后输入内容保留，方便用户选完领域再发。
    expect((textarea as HTMLTextAreaElement).value).toBe('你好');
  });

  it('sends normally once a domain is pinned', async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    useStore.setState({
      intentDomainId: 'domain-1',
      intentDomainName: '程序开发',
      intentDomainMode: 'pinned',
    });
    render(<ChatInput onSend={onSend} />);

    const textarea = screen.getByRole('textbox');
    await user.type(textarea, '你好');
    await user.click(screen.getByLabelText('发送'));

    expect(onSend).toHaveBeenCalledWith('你好');
    expect(screen.queryByText('先选择意图领域')).toBeNull();
  });
});
