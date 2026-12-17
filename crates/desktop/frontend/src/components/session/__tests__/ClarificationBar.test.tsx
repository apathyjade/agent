import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ClarificationRequest } from '../../../types';
import { useStore } from '../../../store';

const { listeners } = vi.hoisted(() => ({
  listeners: [] as Array<(event: { payload: ClarificationRequest }) => void>,
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(
    async (_name: string, handler: (event: { payload: ClarificationRequest }) => void) => {
      listeners.push(handler);
      return () => {};
    },
  ),
}));

vi.mock('../../../api/rpc', () => ({ rpc: vi.fn(async () => undefined) }));

import { ClarificationBar } from '../ClarificationBar';
import { rpc } from '../../../api/rpc';

function request(overrides: Partial<ClarificationRequest> = {}): ClarificationRequest {
  return {
    id: 'clarification-1',
    title: '需要更多信息',
    questions: [
      {
        id: 'question-1',
        header: '偏好',
        prompt: '你更喜欢哪种方案？',
        options: [
          { label: '方案一', description: '快速完成' },
          { label: '方案二', description: '更稳妥' },
        ],
        multi: false,
        allow_freeform: false,
      },
    ],
    ...overrides,
  };
}

async function emit(payload: ClarificationRequest) {
  await act(async () => {
    for (const handler of listeners) {
      handler({ payload });
    }
  });
}

beforeEach(() => {
  listeners.length = 0;
  vi.mocked(rpc).mockClear();
  useStore.setState({ currentSession: null });
});

describe('ClarificationBar', () => {
  it('renders nothing without a request', () => {
    render(<ClarificationBar />);
    expect(screen.queryByTestId('clarification-bar')).toBeNull();
  });

  it('renders questions after the event', async () => {
    render(<ClarificationBar />);
    await emit(request());

    expect(screen.getByTestId('clarification-bar')).toBeTruthy();
    expect(screen.getByText('需要更多信息')).toBeTruthy();
    expect(screen.getByText('你更喜欢哪种方案？')).toBeTruthy();
    expect(screen.getByTestId('clarification-option-question-1-0')).toBeTruthy();
  });

  it('single question records one option', async () => {
    render(<ClarificationBar />);
    await emit(request());

    await userEvent.click(screen.getByTestId('clarification-option-question-1-1'));
    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    await userEvent.click(screen.getByTestId('clarification-submit'));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('clarification.respond', {
      id: 'clarification-1',
      outcome: {
        kind: 'answered',
        answers: [{ question_id: 'question-1', selected: ['方案一'] }],
      },
    });
  });

  it('multi question records several options', async () => {
    render(
      <ClarificationBar />,
    );
    await emit(
      request({
        questions: [
          {
            id: 'question-1',
            prompt: '选择需要的功能',
            options: [{ label: '搜索' }, { label: '导出' }],
            multi: true,
            allow_freeform: false,
          },
        ],
      }),
    );

    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    await userEvent.click(screen.getByTestId('clarification-option-question-1-1'));
    await userEvent.click(screen.getByTestId('clarification-submit'));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('clarification.respond', {
      id: 'clarification-1',
      outcome: {
        kind: 'answered',
        answers: [{ question_id: 'question-1', selected: ['搜索', '导出'] }],
      },
    });
  });

  it('combines selections with freeform text', async () => {
    render(<ClarificationBar />);
    await emit(
      request({
        questions: [
          {
            id: 'question-1',
            prompt: '选择并补充',
            options: [{ label: '方案一' }],
            multi: false,
            allow_freeform: true,
          },
        ],
      }),
    );

    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    const freeform = screen.getByTestId('clarification-freeform-question-1');
    expect(freeform.getAttribute('aria-label')).toBe('其他回答：选择并补充');
    await userEvent.type(freeform, '需要兼容旧版');
    await userEvent.click(screen.getByTestId('clarification-submit'));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('clarification.respond', {
      id: 'clarification-1',
      outcome: {
        kind: 'answered',
        answers: [
          { question_id: 'question-1', selected: ['方案一'], freeform: '需要兼容旧版' },
        ],
      },
    });
  });

  it('disables submit until every question is answered', async () => {
    render(
      <ClarificationBar />,
    );
    await emit(
      request({
        questions: [
          {
            id: 'question-1',
            prompt: '第一个问题',
            options: [{ label: '已回答' }],
            multi: false,
            allow_freeform: false,
          },
          {
            id: 'question-2',
            prompt: '第二个问题',
            options: [{ label: '待回答' }],
            multi: false,
            allow_freeform: false,
          },
        ],
      }),
    );

    const submit = screen.getByTestId('clarification-submit');
    expect(submit).toHaveProperty('disabled', true);
    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    expect(submit).toHaveProperty('disabled', true);
    await userEvent.click(screen.getByTestId('clarification-option-question-2-0'));
    expect(submit).toHaveProperty('disabled', false);
  });

  it('sends skipped outcome', async () => {
    render(<ClarificationBar />);
    await emit(request());

    await userEvent.click(screen.getByTestId('clarification-skip'));

    expect(vi.mocked(rpc)).toHaveBeenCalledWith('clarification.respond', {
      id: 'clarification-1',
      outcome: { kind: 'skipped' },
    });
    await waitFor(() => expect(screen.queryByTestId('clarification-bar')).toBeNull());
  });

  it('sends exact answered payload', async () => {
    render(<ClarificationBar />);
    await emit(request());
    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    await userEvent.click(screen.getByTestId('clarification-submit'));

    expect(vi.mocked(rpc)).toHaveBeenCalledTimes(1);
    expect(vi.mocked(rpc)).toHaveBeenCalledWith('clarification.respond', {
      id: 'clarification-1',
      outcome: {
        kind: 'answered',
        answers: [{ question_id: 'question-1', selected: ['方案一'] }],
      },
    });
  });

  it('shows requests from another session instead of dropping them', async () => {
    useStore.setState({
      currentSession: {
        id: 'current-session',
        title: '当前会话',
        model_id: 'test-model',
        created_at: '',
        updated_at: '',
      },
    });
    render(<ClarificationBar />);
    await emit(request({ session_id: 'other-session' }));

    expect(screen.getByText('来自其它会话')).toBeTruthy();
  });

  it('resets answers when queued requests reuse the same question id', async () => {
    render(<ClarificationBar />);
    await emit(request({ id: 'clarification-1' }));
    await emit(
      request({
        id: 'clarification-2',
        title: '第二个请求',
        questions: [
          {
            id: 'question-1',
            prompt: '另一个选择',
            options: [{ label: '新方案' }],
            multi: false,
            allow_freeform: false,
          },
        ],
      }),
    );

    await userEvent.click(screen.getByTestId('clarification-option-question-1-0'));
    await userEvent.click(screen.getByTestId('clarification-skip'));

    expect(await screen.findByText('第二个请求')).toBeTruthy();
    expect(screen.getByTestId('clarification-submit').hasAttribute('disabled')).toBe(true);
  });
});
