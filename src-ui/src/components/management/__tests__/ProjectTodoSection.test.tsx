import { beforeEach, describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';

import { ProjectTodoSection } from '../ProjectTodoSection';
import { useStore } from '../../../store';
import type { ExecutionPlan, PlanProgressEvent } from '../../../types';

function plan(): ExecutionPlan {
  return {
    id: 'plan-1',
    session_id: 'session-1',
    source: { type: 'dynamic', goal: '实现功能', generated_by: 'planner' },
    status: 'running',
    created_at: '2026-01-01T10:00:00Z',
    steps: [
      {
        id: 's1',
        label: '读取代码',
        execution: { type: 'llm_call', prompt: 'x' },
        status: 'completed',
        duration_ms: 1200,
      },
      {
        id: 's2',
        label: '写入测试',
        execution: { type: 'llm_call', prompt: 'x' },
        status: 'running',
      },
    ],
  };
}

describe('ProjectTodoSection', () => {
  beforeEach(() => {
    useStore.setState({ activePlan: null, planProgress: null, executionStatus: { type: 'idle' } });
  });

  it('渲染步骤、状态徽标与进度', () => {
    const progress: PlanProgressEvent = {
      plan_id: 'plan-1',
      session_id: 'session-1',
      event_type: 'step_completed',
      total_steps: 2,
      completed_steps: 1,
    };
    useStore.setState({ activePlan: plan(), planProgress: progress });

    render(<ProjectTodoSection />);

    expect(screen.getByText('读取代码')).toBeTruthy();
    expect(screen.getByText('写入测试')).toBeTruthy();
    expect(screen.getByText('已完成 1/2')).toBeTruthy();
    expect(screen.getByText('完成')).toBeTruthy();
    expect(screen.getByText('进行中')).toBeTruthy();
    expect(screen.getByText('1.2s')).toBeTruthy();
  });

  it('无执行计划时显示空态', () => {
    render(<ProjectTodoSection />);

    expect(screen.getByText('当前没有执行计划')).toBeTruthy();
  });
});
