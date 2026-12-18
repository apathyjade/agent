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

describe('ChatInput send', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useStore.setState({
      currentSession: baseSession,
      messages: [],
      personas: [],
      fetchPersonas: vi.fn(),
    });
  });

  it('sends normally on the first message', async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    render(<ChatInput onSend={onSend} />);

    const textarea = screen.getByRole('textbox');
    await user.type(textarea, '你好');
    await user.click(screen.getByLabelText('发送'));

    expect(onSend).toHaveBeenCalledWith('你好');
  });
});
