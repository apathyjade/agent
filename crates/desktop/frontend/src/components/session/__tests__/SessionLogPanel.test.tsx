import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

vi.mock('../../../api/session', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../../api/session')>()),
  getSessionTurnLog: vi.fn(),
  getSessionLlmTrace: vi.fn(),
}));

import { getSessionLlmTrace, getSessionTurnLog } from '../../../api/session';
import { SessionLogPanel } from '../SessionLogPanel';
import { useStore } from '../../../store';
import type {
  LlmTraceRecord,
  LlmTraceSummary,
  TurnLogRecord,
  TurnLogSummary,
} from '../../../types';

const getTraceMock = vi.mocked(getSessionLlmTrace);

function summary(): TurnLogSummary {
  return {
    turn_id: 'turn-1',
    session_id: 'session-1',
    status: 'completed',
    path: 'fast',
    question: '解释这段代码',
    model_id: 'model-1',
    persona_name: null,
    started_at: '2026-01-01T10:00:00Z',
    total_ms: 1200,
    entry_count: 2,
  };
}

function trace(): LlmTraceSummary {
  return {
    id: 'trace-1',
    turn_id: 'turn-1',
    session_id: 'session-1',
    seq: 1,
    stage: 'route',
    round: null,
    model_id: 'model-1',
    started_at: '2026-01-01T10:00:00Z',
    elapsed_ms: 120,
    request_tokens: 12,
    response_tokens: 34,
    is_truncated: false,
    is_error: false,
    error: null,
  };
}

describe('SessionLogPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(getSessionTurnLog).mockResolvedValue(null);
    useStore.setState({
      sessionLogOpen: true,
      sessionLogs: [summary()],
      llmTracesByTurn: { 'turn-1': [trace()] },
      liveTurnLog: null,
      currentSession: {
        id: 'session-1',
        title: '测试',
        model_id: 'model-1',
        created_at: '',
        updated_at: '',
      },
      fetchSessionLogs: vi.fn(),
      fetchLlmTraces: vi.fn(),
    });
  });

  it('渲染回合和 LLM 调用表格', async () => {
    render(<SessionLogPanel />);
    await userEvent.click(screen.getByText('解释这段代码'));

    expect(await screen.findByText('LLM 调用')).toBeTruthy();
    expect(screen.getByText('路由')).toBeTruthy();
    expect(screen.getByText('model-1')).toBeTruthy();
  });

  it('展开调用时按需加载原文且仅请求一次', async () => {
    const record: LlmTraceRecord = {
      ...trace(),
      request_json: '{"prompt":"hello"}',
      response_json: '{"answer":"world"}',
    };
    getTraceMock.mockResolvedValue(record);
    vi.mocked(getSessionTurnLog).mockResolvedValue({
      ...summary(),
      finished_at: null,
      entries: [],
    } satisfies TurnLogRecord);
    render(<SessionLogPanel />);
    await userEvent.click(screen.getByText('解释这段代码'));
    await userEvent.click(await screen.findByText('路由'));

    expect(await screen.findByText('请求原文')).toBeTruthy();
    expect(getTraceMock).toHaveBeenCalledTimes(1);
    expect(getTraceMock).toHaveBeenCalledWith('trace-1');
  });
});
