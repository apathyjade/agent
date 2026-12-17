import { beforeEach, describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';

vi.mock('../../api/tauri', () => ({
  decomposeMessage: vi.fn(),
  getPlanDetail: vi.fn(),
  cancelPlan: vi.fn(),
  updatePlanStep: vi.fn(),
  removePlanStep: vi.fn(),
  setSessionIntentDomain: vi.fn(),
  executePlanStream: vi.fn(),
  getSession: vi.fn(),
  getMessages: vi.fn(),
  getRequestContext: vi.fn(),
  getSessionIntentState: vi.fn(),
  getPendingClarification: vi.fn(),
  getSessionTaskState: vi.fn(),
  createSession: vi.fn(),
  updateSessionTaskMode: vi.fn().mockResolvedValue(undefined),
  listChildSessions: vi.fn().mockResolvedValue([]),
}));

import * as api from '../../api/tauri';
import { createSessionSlice } from '../sessionSlice';
import type { SessionSlice } from '../sessionSlice';
import { parseTaskState } from '../../types';

const apiMock = vi.mocked(api);

function testStore() {
  const sendMessageStream = vi.fn().mockResolvedValue(undefined);
  const store = create<SessionSlice>((...args) => ({
    ...createSessionSlice(...(args as Parameters<typeof createSessionSlice>)),
    // 流式发送由另一个 slice 提供，这里注入替身以便断言「消息是否发送」。
    ...({
      sendMessageStream,
      setLoading: vi.fn(),
    } as unknown as SessionSlice),
  }));
  return { store, sendMessageStream };
}

function seedSession(store: ReturnType<typeof testStore>['store']) {
  store.setState({
    currentSession: {
      id: 'session-1',
      title: '测试',
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    },
  });
}

const emptyResult = {
  plan_id: null,
  intents: [],
  confidence: 0,
  uncertain: false,
  unavailable: false,
};

describe('sessionSlice plan confirmation', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('发送即显示：拆解前就出现用户消息，落库后替换为真实 id', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      ...emptyResult,
      user_message: {
        id: 'db-msg-1',
        session_id: 'session-1',
        role: 'user',
        content: '你好',
        created_at: '2026-12-06T00:00:00Z',
      },
    });
    const { store } = testStore();
    seedSession(store);

    await store.getState().requestPlan('你好');

    const messages = store.getState().messages;
    expect(messages).toHaveLength(1);
    expect(messages[0].content).toBe('你好');
    expect(messages[0].id).toBe('db-msg-1');
    expect(store.getState().planUserMessageId).toBe('db-msg-1');
  });

  it('取消确认保留已发送的消息', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      ...emptyResult,
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '实现功能',
          instruction: '实现 CSV 导出',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: [],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
    });
    apiMock.getPlanDetail.mockResolvedValue(null);
    const { store } = testStore();
    seedSession(store);

    await store.getState().requestPlan('实现 CSV 导出');
    await store.getState().cancelPlanConfirmation();

    expect(store.getState().messages.map((message) => message.content)).toContain('实现 CSV 导出');
  });

  it('零意图时不弹确认卡，返回 chat', async () => {
    apiMock.decomposeMessage.mockResolvedValue(emptyResult);
    const { store } = testStore();
    seedSession(store);

    const outcome = await store.getState().requestPlan('今天天气怎么样');

    expect(outcome).toBe('chat');
    expect(apiMock.decomposeMessage).toHaveBeenCalledWith(
      'session-1',
      '今天天气怎么样',
      expect.any(String),
      undefined,
    );
    expect(apiMock.getPlanDetail).not.toHaveBeenCalled();
    expect(store.getState().planConfirmOpen).toBe(false);
    expect(store.getState().planId).toBeNull();
  });

  it('合法零意图不弹确认卡，但下一条消息仍会重新拆解', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-empty',
      intents: [],
      confidence: 0,
      uncertain: false,
      unavailable: false,
    });
    const { store } = testStore();
    seedSession(store);

    const outcome = await store.getState().requestPlan('你好');

    expect(outcome).toBe('chat');
    expect(store.getState().planConfirmOpen).toBe(false);
    expect(store.getState().currentSession?.active_plan_id).toBe('plan-empty');

    // 意图缓存已移除：每条消息都会重新路由。
    const again = await store.getState().requestPlan('继续说');
    expect(again).toBe('chat');
    expect(apiMock.decomposeMessage).toHaveBeenCalledTimes(2);
  });

  it('分解器不可用时提示用户、不弹确认卡、也不缓存', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: null,
      intents: [],
      confidence: 0,
      uncertain: false,
      unavailable: true,
    });
    const { store } = testStore();
    seedSession(store);

    const outcome = await store.getState().requestPlan('实现导出');

    expect(outcome).toBe('chat');
    expect(store.getState().planConfirmOpen).toBe(false);
    expect(store.getState().currentSession?.active_plan_id).toBeFalsy();
    expect((store.getState() as unknown as { error?: string }).error).toContain('不可用');
    // 下一条消息应重试拆解，而不是被固化成零意图会话。
    apiMock.decomposeMessage.mockResolvedValue({ ...emptyResult, plan_id: 'plan-1' });
    await store.getState().requestPlan('再试一次');
    expect(apiMock.decomposeMessage).toHaveBeenCalledTimes(2);
  });

  it('拆解失败时退化为普通聊天，消息仍可发送', async () => {
    apiMock.decomposeMessage.mockRejectedValue(new Error('model down'));
    const { store } = testStore();
    seedSession(store);

    const outcome = await store.getState().requestPlan('实现导出');

    expect(outcome).toBe('chat');
    expect(store.getState().planConfirmOpen).toBe(false);
  });

  it('会话已有 active_plan_id 时仍然重新拆解', async () => {
    apiMock.decomposeMessage.mockResolvedValue(emptyResult);
    const { store } = testStore();
    store.setState({
      currentSession: {
        id: 'session-1',
        title: '测试',
        model_id: 'model-1',
        created_at: '',
        updated_at: '',
        active_plan_id: 'plan-1',
      },
    });

    const outcome = await store.getState().requestPlan('继续说');

    expect(outcome).toBe('chat');
    expect(apiMock.decomposeMessage).toHaveBeenCalledTimes(1);
  });

  it('有意图时打开确认卡并带上步骤 id', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '实现功能',
          instruction: '实现 CSV 导出',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: ['read'],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail.mockResolvedValue({
      plan: {
        id: 'plan-1',
        session_id: 'session-1',
        source: { type: 'dynamic', goal: '', generated_by: 'intent_decomposition' },
        steps: [
          {
            id: 'step-1',
            label: '实现功能',
            execution: {
              type: 'agent_task',
              instruction: '实现 CSV 导出',
              allowed_tools: ['read'],
            },
            status: 'pending',
            intent_id: 'test.a',
            confidence: 0.9,
            uncertain: false,
          },
        ],
        status: 'pending',
        created_at: '',
        finished_at: null,
      },
      step_records: [],
    });

    const { store } = testStore();
    seedSession(store);

    const outcome = await store.getState().requestPlan('实现 CSV 导出');

    expect(outcome).toBe('confirm');
    expect(store.getState().planConfirmOpen).toBe(true);
    expect(store.getState().planId).toBe('plan-1');
    expect(store.getState().planIntents).toHaveLength(1);
    expect(store.getState().planIntents[0].step_id).toBe('step-1');
    expect(store.getState().planDraftContent).toBe('实现 CSV 导出');
  });

  it('重新规划会丢弃旧计划并重新拆解', async () => {
    const intentPayload = {
      intent_id: 'test.a',
      intent_name: '实现功能',
      instruction: '实现 CSV 导出',
      confidence: 0.9,
      uncertain: false,
      allowed_tools: [],
      model_id: null,
      max_iterations: null,
      path: 'fast',
      probe_evidence: null,
    };
    apiMock.decomposeMessage.mockResolvedValueOnce({
      plan_id: 'plan-1',
      intents: [intentPayload],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail.mockResolvedValue(null);

    const { store } = testStore();
    seedSession(store);
    await store.getState().requestPlan('实现 CSV 导出');

    apiMock.decomposeMessage.mockResolvedValueOnce({
      plan_id: 'plan-2',
      intents: [intentPayload],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    await store.getState().replanPlan();

    expect(apiMock.cancelPlan).toHaveBeenCalledWith('plan-1');
    expect(apiMock.decomposeMessage).toHaveBeenCalledTimes(2);
    expect(store.getState().planId).toBe('plan-2');
    expect(store.getState().planConfirmOpen).toBe(true);
  });

  it('取消确认时丢弃计划且不发送消息', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '实现功能',
          instruction: '实现 CSV 导出',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: [],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail.mockResolvedValue(null);

    const { store, sendMessageStream } = testStore();
    seedSession(store);
    await store.getState().requestPlan('实现 CSV 导出');

    await store.getState().cancelPlanConfirmation();

    expect(apiMock.cancelPlan).toHaveBeenCalledWith('plan-1');
    expect(sendMessageStream).not.toHaveBeenCalled();
    expect(store.getState().planConfirmOpen).toBe(false);
    expect(store.getState().planId).toBeNull();
  });

  it('确认计划只触发 execute_plan，不重发消息也不追加用户气泡', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '实现功能',
          instruction: '实现 CSV 导出',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: [],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail.mockResolvedValue(null);
    apiMock.executePlanStream.mockResolvedValue('');

    const { store, sendMessageStream } = testStore();
    seedSession(store);
    await store.getState().requestPlan('实现 CSV 导出');
    const messagesBefore = store.getState().messages.length;

    await store.getState().confirmPlan();

    expect(apiMock.executePlanStream).toHaveBeenCalledWith(
      'session-1',
      'plan-1',
      expect.any(Function),
    );
    expect(sendMessageStream).not.toHaveBeenCalled();
    expect(store.getState().messages).toHaveLength(messagesBefore);
    expect(store.getState().currentSession?.active_plan_id).toBe('plan-1');
  });

  it('确认执行失败时退出运行态并记录错误', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '实现功能',
          instruction: '实现 CSV 导出',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: [],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail.mockResolvedValue(null);

    const { store } = testStore();
    seedSession(store);
    await store.getState().requestPlan('实现 CSV 导出');
    apiMock.executePlanStream.mockRejectedValue(new Error('boom'));

    await store.getState().confirmPlan();

    expect(store.getState().executionStatus.type).toBe('failed');
  });

  it('计划执行流正常结束后退出运行态并同步计划终态', async () => {
    apiMock.decomposeMessage.mockResolvedValue({
      plan_id: 'plan-1',
      intents: [
        {
          intent_id: 'test.a',
          intent_name: '排查修复',
          instruction: '排查登录失败',
          confidence: 0.9,
          uncertain: false,
          allowed_tools: [],
          model_id: null,
          max_iterations: null,
          path: 'fast',
          probe_evidence: null,
        },
      ],
      confidence: 0.9,
      uncertain: false,
      unavailable: false,
    });
    apiMock.getPlanDetail
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce({
        plan: {
          id: 'plan-1',
          session_id: 'session-1',
          source: { type: 'dynamic', goal: '排查登录失败', generated_by: 'decomposer' },
          steps: [
            {
              id: 'step-1',
              label: '排查修复',
              execution: { type: 'agent_task', instruction: '排查登录失败' },
              status: 'completed',
            },
          ],
          status: 'completed',
          created_at: '2026-12-17T00:00:00Z',
          finished_at: '2026-12-17T00:01:00Z',
        },
        step_records: [],
      });
    apiMock.executePlanStream.mockResolvedValue('done');

    const { store } = testStore();
    seedSession(store);
    await store.getState().requestPlan('排查登录失败');
    await store.getState().confirmPlan();

    expect(store.getState().executionStatus.type).toBe('completed');
    expect(store.getState().activePlan?.steps[0].status).toBe('completed');
  });

  it('切换会话时回填待答澄清提示', async () => {
    apiMock.getSession.mockResolvedValue({
      id: 'session-1',
      title: '测试',
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    });
    apiMock.getMessages.mockResolvedValue([]);
    apiMock.getRequestContext.mockResolvedValue(null);
    apiMock.getSessionIntentState.mockResolvedValue({
      domain_id: null,
      domain_name: null,
      mode: 'none',
    });
    apiMock.getPendingClarification.mockResolvedValue({
      question: '你想做哪个功能？',
      round: 1,
      max_rounds: 3,
    });

    const { store } = testStore();
    await store.getState().selectSession('session-1');

    expect(apiMock.getPendingClarification).toHaveBeenCalledWith('session-1');
    expect(store.getState().clarifyPrompt).toEqual({
      question: '你想做哪个功能？',
      round: 1,
      max_rounds: 3,
    });
  });

  it('无待答澄清时清空提示', async () => {
    apiMock.getSession.mockResolvedValue({
      id: 'session-1',
      title: '测试',
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    });
    apiMock.getMessages.mockResolvedValue([]);
    apiMock.getRequestContext.mockResolvedValue(null);
    apiMock.getSessionIntentState.mockResolvedValue({
      domain_id: null,
      domain_name: null,
      mode: 'none',
    });
    apiMock.getPendingClarification.mockResolvedValue(null);

    const { store } = testStore();
    store.setState({ clarifyPrompt: { question: '旧问题', round: 1, max_rounds: 3 } });
    await store.getState().selectSession('session-1');

    expect(store.getState().clarifyPrompt).toBeNull();
  });
});

describe('parseTaskState', () => {
  it('解析 todo 清单载荷', () => {
    const payload = JSON.stringify({
      kind: 'todo',
      todos: [
        { id: 'a', content: '先做', status: 'pending' },
        { id: 'b', content: '已完成', status: 'completed' },
      ],
    });
    expect(parseTaskState(payload)).toEqual({
      kind: 'todo',
      todos: [
        { id: 'a', content: '先做', status: 'pending' },
        { id: 'b', content: '已完成', status: 'completed' },
      ],
    });
  });

  it('解析 dag 载荷的节点与边', () => {
    const payload = JSON.stringify({
      kind: 'dag',
      rationale: '先研究再实现',
      nodes: [
        {
          id: 'research',
          role: 'researcher',
          instruction: '调研',
          needs: [],
          status: 'completed',
          result: '结论',
        },
        {
          id: 'build',
          role: 'editor',
          instruction: '实现',
          needs: ['research'],
          status: 'pending',
          error: '未开始',
        },
      ],
      edges: [{ from: 'research', to: 'build' }],
    });
    expect(parseTaskState(payload)).toEqual({
      kind: 'dag',
      rationale: '先研究再实现',
      nodes: [
        {
          id: 'research',
          role: 'researcher',
          instruction: '调研',
          needs: [],
          status: 'completed',
          result: '结论',
        },
        {
          id: 'build',
          role: 'editor',
          instruction: '实现',
          needs: ['research'],
          status: 'pending',
          error: '未开始',
        },
      ],
      edges: [{ from: 'research', to: 'build' }],
    });
  });

  it('重复节点 id 只保留首次出现', () => {
    const payload = JSON.stringify({
      kind: 'dag',
      rationale: '去重',
      nodes: [
        { id: 'a', role: 'editor', instruction: '首次' },
        { id: 'a', role: 'editor', instruction: '重复' },
        { id: 'b', role: 'editor', instruction: '其它' },
      ],
      edges: [],
    });
    expect(parseTaskState(payload)).toEqual({
      kind: 'dag',
      rationale: '去重',
      nodes: [
        { id: 'a', role: 'editor', instruction: '首次' },
        { id: 'b', role: 'editor', instruction: '其它' },
      ],
      edges: [],
    });
  });

  it('保留 todo 与 dag 节点上的 intent_id 标签', () => {
    const todoPayload = JSON.stringify({
      kind: 'todo',
      todos: [{ id: 'a', content: '实现功能', status: 'pending', intent_id: 'dev.implement' }],
    });
    expect(parseTaskState(todoPayload)).toEqual({
      kind: 'todo',
      todos: [{ id: 'a', content: '实现功能', status: 'pending', intent_id: 'dev.implement' }],
    });

    const dagPayload = JSON.stringify({
      kind: 'dag',
      nodes: [
        { id: 'n1', role: 'editor', instruction: '实现功能', intent_id: 'dev.implement' },
        { id: 'n2', role: 'editor', instruction: '补充测试' },
      ],
    });
    expect(parseTaskState(dagPayload)).toEqual({
      kind: 'dag',
      nodes: [
        { id: 'n1', role: 'editor', instruction: '实现功能', intent_id: 'dev.implement' },
        { id: 'n2', role: 'editor', instruction: '补充测试' },
      ],
    });
  });

  it('非法 JSON、未知 kind 与旧文本返回 null', () => {
    expect(parseTaskState('not json')).toBeNull();
    expect(parseTaskState('{"kind":"bogus"}')).toBeNull();
    expect(parseTaskState('旧版纯文本清单')).toBeNull();
    expect(parseTaskState('{"kind":"todo","todos":[]}')).toEqual({
      kind: 'todo',
      todos: [],
    });
  });
});

describe('sessionSlice task mode', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiMock.updateSessionTaskMode.mockResolvedValue(undefined);
  });

  it('切换为 dag 模式并清空旧任务状态', async () => {
    const { store } = testStore();
    seedSession(store);
    store.setState({
      sessions: [
        {
          id: 'session-1',
          title: '测试',
          model_id: 'model-1',
          created_at: '',
          updated_at: '',
          task_mode: 'auto',
        },
      ],
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '旧清单', status: 'pending' }],
      },
    });

    await store.getState().setTaskMode('session-1', 'dag');

    expect(apiMock.updateSessionTaskMode).toHaveBeenCalledWith('session-1', 'dag');
    expect(store.getState().currentSession?.task_mode).toBe('dag');
    expect(store.getState().sessions[0].task_mode).toBe('dag');
    expect(store.getState().taskState).toBeNull();
  });

  it('切换非当前会话模式不清空当前任务状态', async () => {
    const { store } = testStore();
    store.setState({
      currentSession: {
        id: 'session-2',
        title: '当前',
        model_id: 'model-1',
        created_at: '',
        updated_at: '',
        task_mode: 'auto',
      },
      sessions: [
        {
          id: 'session-1',
          title: '其它',
          model_id: 'model-1',
          created_at: '',
          updated_at: '',
          task_mode: 'auto',
        },
      ],
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '当前清单', status: 'pending' }],
      },
    });

    await store.getState().setTaskMode('session-1', 'dag');

    expect(apiMock.updateSessionTaskMode).toHaveBeenCalledWith('session-1', 'dag');
    expect(store.getState().sessions[0].task_mode).toBe('dag');
    expect(store.getState().currentSession?.id).toBe('session-2');
    expect(store.getState().currentSession?.task_mode).toBe('auto');
    expect(store.getState().taskState).toEqual({
      kind: 'todo',
      todos: [{ id: 'a', content: '当前清单', status: 'pending' }],
    });
  });

  it('恢复会话时解析 dag 任务状态，非法载荷不崩溃', async () => {
    apiMock.getSession.mockResolvedValue({
      id: 'session-1',
      title: '测试',
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
      task_mode: 'dag',
    });
    apiMock.getMessages.mockResolvedValue([]);
    apiMock.getRequestContext.mockResolvedValue(null);
    apiMock.getSessionIntentState.mockResolvedValue({
      domain_id: null,
      domain_name: null,
      mode: 'none',
    });
    apiMock.getPendingClarification.mockResolvedValue(null);
    apiMock.getSessionTaskState.mockResolvedValue({
      session_id: 'session-1',
      mode: 'dag',
      payload: JSON.stringify({
        kind: 'dag',
        rationale: '拆解',
        nodes: [{ id: 'a', role: 'editor', instruction: '做事', needs: [], status: 'running' }],
        edges: [],
      }),
      updated_at: '',
    });

    const { store } = testStore();
    await store.getState().selectSession('session-1');
    expect(store.getState().taskState).toEqual({
      kind: 'dag',
      rationale: '拆解',
      nodes: [{ id: 'a', role: 'editor', instruction: '做事', needs: [], status: 'running' }],
      edges: [],
    });

    apiMock.getSessionTaskState.mockResolvedValue({
      session_id: 'session-1',
      mode: 'dag',
      payload: '旧版文本',
      updated_at: '',
    });
    await store.getState().selectSession('session-1');
    expect(store.getState().taskState).toBeNull();
  });

  it('newChat 清空上一会话的任务清单', () => {
    const { store } = testStore();
    seedSession(store);
    store.setState({
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '旧清单', status: 'pending' }],
      },
    });

    store.getState().newChat();

    expect(store.getState().taskState).toBeNull();
  });

  it('createSession 不把旧会话的任务清单挂到新会话', async () => {
    apiMock.createSession.mockResolvedValue({
      id: 'session-2',
      title: '新会话',
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    });
    apiMock.getSessionIntentState.mockResolvedValue({
      domain_id: null,
      domain_name: null,
      mode: 'none',
    });
    const { store } = testStore();
    seedSession(store);
    store.setState({
      taskState: {
        kind: 'todo',
        todos: [{ id: 'a', content: '旧清单', status: 'pending' }],
      },
    });

    await store.getState().createSession('新会话', 'model-1');

    expect(store.getState().currentSession?.id).toBe('session-2');
    expect(store.getState().taskState).toBeNull();
  });
});
