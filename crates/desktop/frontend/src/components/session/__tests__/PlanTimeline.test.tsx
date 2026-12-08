import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useStore } from '../../../store';
import type { ExecutionPlan } from '../../../types';
import { PlanTimeline } from '../PlanTimeline';

function makePlan(): ExecutionPlan {
  return {
    id: 'plan-1',
    session_id: 'session-1',
    source: { type: 'dynamic', goal: '测试', generated_by: 'test' },
    status: 'running',
    created_at: '',
    steps: [
      {
        id: 'step-1',
        label: '失败步骤',
        status: 'failed',
        error: 'boom',
        execution: { type: 'agent_task', instruction: 'do it' },
      } as ExecutionPlan['steps'][number],
    ],
  };
}

describe('PlanTimeline', () => {
  const retryPlanStep = vi.fn().mockResolvedValue(undefined);
  const skipPlanStep = vi.fn().mockResolvedValue(undefined);

  beforeEach(() => {
    vi.clearAllMocks();
    useStore.setState({
      activePlan: makePlan(),
      planProgress: null,
      executionStatus: { type: 'running', step_index: 0, started_at: '' },
      currentSession: {
        id: 'session-1',
        title: '测试',
        model_id: 'model-1',
        created_at: '',
        updated_at: '',
      },
      retryPlanStep,
      skipPlanStep,
    });
  });

  it('对失败步骤显示重试与跳过并调用对应动作', async () => {
    const user = userEvent.setup();
    render(<PlanTimeline />);

    await user.click(screen.getByRole('button', { name: '重试' }));
    expect(retryPlanStep).toHaveBeenCalledWith('step-1');

    await user.click(screen.getByRole('button', { name: '跳过' }));
    expect(skipPlanStep).toHaveBeenCalledWith('step-1');
  });

  it('有计划理由时默认折叠，点击后展示原文', async () => {
    const user = userEvent.setup();
    useStore.setState({ activePlan: { ...makePlan(), rationale: '只改解析器，因为其他模块无依赖' } });
    render(<PlanTimeline />);

    expect(screen.queryByText('只改解析器，因为其他模块无依赖')).toBeNull();

    await user.click(screen.getByRole('button', { name: '拆解理由' }));

    expect(screen.getByText('只改解析器，因为其他模块无依赖')).toBeTruthy();
  });

  it('没有计划理由时不渲染折叠区块', () => {
    render(<PlanTimeline />);

    expect(screen.queryByRole('button', { name: '拆解理由' })).toBeNull();
  });
});
