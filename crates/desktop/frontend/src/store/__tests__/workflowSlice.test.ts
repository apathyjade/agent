import { beforeEach, describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';

vi.mock('../../api/tauri', () => ({
  listWorkflows: vi.fn().mockResolvedValue([]),
  runWorkflow: vi.fn().mockResolvedValue('run-123'),
  listWorkflowRuns: vi.fn().mockResolvedValue([]),
  getWorkflowRunDetail: vi.fn().mockResolvedValue({
    id: 'run-123',
    workflow_name: 'demo',
    status: 'completed',
    step_progress: '[{"step_id":"s1","status":"completed"}]',
    trigger_type: 'manual',
    started_at: '2026-12-29T00:00:00Z',
  }),
  setWorkflowVar: vi.fn().mockResolvedValue(undefined),
  deleteWorkflowVar: vi.fn().mockResolvedValue(undefined),
  listWorkflowVars: vi.fn().mockResolvedValue({}),
  setWorkflowSecret: vi.fn().mockResolvedValue(undefined),
  deleteWorkflowSecret: vi.fn().mockResolvedValue(undefined),
  listWorkflowSecrets: vi.fn().mockResolvedValue([]),
  generateWorkflow: vi.fn().mockResolvedValue('ok'),
  pauseWorkflowSchedule: vi.fn().mockResolvedValue(undefined),
  resumeWorkflowSchedule: vi.fn().mockResolvedValue(undefined),
}));

import * as api from '../../api/tauri';
import { createWorkflowSlice, type WorkflowSlice } from '../workflowSlice';

function testStore() {
  return create<WorkflowSlice>()((...args) => createWorkflowSlice(...args));
}

describe('workflowSlice', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('loads run detail after running a workflow', async () => {
    const store = testStore();
    await store.getState().runWorkflow('demo');
    expect(api.runWorkflow).toHaveBeenCalledWith('demo');
    expect(api.getWorkflowRunDetail).toHaveBeenCalledWith('run-123');
    expect(api.listWorkflowRuns).toHaveBeenCalled();
    expect(store.getState().workflowResult).toContain('run-123');
    expect(store.getState().workflowActiveRun?.id).toBe('run-123');
    expect(store.getState().workflowActiveRun?.step_progress).toContain('s1');
    expect(store.getState().workflowLoading).toBe(false);
  });
});
