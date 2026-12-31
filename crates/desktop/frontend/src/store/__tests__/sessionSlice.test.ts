import { beforeEach, describe, expect, it, vi } from 'vitest';
import { create } from 'zustand';

vi.mock('../../api/tauri', () => ({
  getSession: vi.fn(),
  getMessages: vi.fn(),
  getRequestContext: vi.fn(),
  getPendingClarification: vi.fn(),
  getSessionTaskState: vi.fn(),
  createSession: vi.fn(),
  updateSessionConfig: vi.fn().mockResolvedValue(undefined),
  updateConversationMcp: vi.fn().mockResolvedValue([]),
  updateSessionTaskMode: vi.fn().mockResolvedValue(undefined),
  listChildSessions: vi.fn().mockResolvedValue([]),
}));

import * as api from '../../api/tauri';
import { createSessionSlice } from '../sessionSlice';
import type { SessionSlice } from '../sessionSlice';
import type { Message, Session } from '../../types';
import { parseTaskState } from '../../types';

const apiMock = vi.mocked(api);

function testStore() {
  const sendMessageStream = vi.fn().mockResolvedValue(undefined);
  const store = create<SessionSlice>((...args) => ({
    ...createSessionSlice(...(args as Parameters<typeof createSessionSlice>)),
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

describe('sessionSlice clarify prompt', () => {
  beforeEach(() => {
    vi.clearAllMocks();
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
    apiMock.getPendingClarification.mockResolvedValue(null);

    const { store } = testStore();
    store.setState({ clarifyPrompt: { question: '旧问题', round: 1, max_rounds: 3 } });
    await store.getState().selectSession('session-1');

    expect(store.getState().clarifyPrompt).toBeNull();
  });

  it('连续切换会话时旧会话慢响应不覆盖后选中的会话', async () => {
    let resolveA: ((value: Session | null) => void) | undefined;
    const makeSession = (id: string): Session => ({
      id,
      title: id,
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    });
    apiMock.getSession.mockImplementation((id: string) =>
      id === 'session-a'
        ? new Promise<Session | null>((resolve) => {
            resolveA = resolve;
          })
        : Promise.resolve(makeSession('session-b')),
    );
    apiMock.getMessages.mockImplementation((id: string) =>
      Promise.resolve<Message[]>([
        { id: `msg-${id}`, session_id: id, role: 'user', content: id, created_at: '' },
      ]),
    );
    apiMock.getRequestContext.mockResolvedValue(null);
    apiMock.getSessionTaskState.mockResolvedValue(null);
    apiMock.getPendingClarification.mockResolvedValue(null);

    const { store } = testStore();
    const slowA = store.getState().selectSession('session-a');
    await store.getState().selectSession('session-b');
    expect(store.getState().currentSession?.id).toBe('session-b');
    expect(store.getState().messages.map((m) => m.id)).toEqual(['msg-session-b']);

    resolveA?.(makeSession('session-a'));
    await slowA;

    expect(store.getState().currentSession?.id).toBe('session-b');
    expect(store.getState().messages.map((m) => m.id)).toEqual(['msg-session-b']);
  });

  it('旧会话迟到的任务状态不覆盖新会话', async () => {
    let resolveATask:
      ((value: Awaited<ReturnType<typeof api.getSessionTaskState>>) => void) | undefined;
    const makeSession = (id: string): Session => ({
      id,
      title: id,
      model_id: 'model-1',
      created_at: '',
      updated_at: '',
    });
    apiMock.getSession.mockImplementation((id: string) => Promise.resolve(makeSession(id)));
    apiMock.getMessages.mockResolvedValue([]);
    apiMock.getRequestContext.mockResolvedValue(null);
    apiMock.getSessionTaskState.mockImplementation((id: string) =>
      id === 'session-a'
        ? new Promise((resolve) => {
            resolveATask = resolve;
          })
        : Promise.resolve({
            session_id: 'session-b',
            mode: 'auto',
            payload: JSON.stringify({
              kind: 'todo',
              todos: [{ id: 'b', content: 'B 清单', status: 'pending' }],
            }),
            updated_at: '',
          }),
    );
    apiMock.getPendingClarification.mockResolvedValue(null);

    const { store } = testStore();
    const slowA = store.getState().selectSession('session-a');
    await store.getState().selectSession('session-b');
    expect(store.getState().currentSession?.id).toBe('session-b');
    expect(store.getState().taskState).toEqual({
      kind: 'todo',
      todos: [{ id: 'b', content: 'B 清单', status: 'pending' }],
    });

    resolveATask?.({
      session_id: 'session-a',
      mode: 'dag',
      payload: JSON.stringify({
        kind: 'todo',
        todos: [{ id: 'a', content: 'A 清单', status: 'pending' }],
      }),
      updated_at: '',
    });
    await slowA;

    expect(store.getState().currentSession?.id).toBe('session-b');
    expect(store.getState().taskState).toEqual({
      kind: 'todo',
      todos: [{ id: 'b', content: 'B 清单', status: 'pending' }],
    });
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

  it('忽略载荷中旧的 intent_id 字段', () => {
    const todoPayload = JSON.stringify({
      kind: 'todo',
      todos: [{ id: 'a', content: '实现功能', status: 'pending', intent_id: 'dev.implement' }],
    });
    expect(parseTaskState(todoPayload)).toEqual({
      kind: 'todo',
      todos: [{ id: 'a', content: '实现功能', status: 'pending' }],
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
        { id: 'n1', role: 'editor', instruction: '实现功能' },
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

describe('sessionSlice config and bindings', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiMock.updateSessionConfig.mockResolvedValue(undefined);
    apiMock.updateConversationMcp.mockResolvedValue([]);
  });

  it('updateSessionConfig 传递对象并更新当前会话配置', async () => {
    const { store } = testStore();
    seedSession(store);

    await store.getState().updateSessionConfig('session-1', { enabled_tools: [] });

    expect(apiMock.updateSessionConfig).toHaveBeenCalledWith('session-1', { enabled_tools: [] });
    expect(store.getState().currentSession?.config).toEqual({ enabled_tools: [] });
  });

  it('updateSessionMcpBindings 用归一化结果更新当前会话绑定', async () => {
    apiMock.updateConversationMcp.mockResolvedValue(['github']);
    const { store } = testStore();
    seedSession(store);

    const ok = await store.getState().updateSessionMcpBindings('session-1', [' github ', '']);

    expect(ok).toBe(true);
    expect(apiMock.updateConversationMcp).toHaveBeenCalledWith('session-1', [' github ', '']);
    expect(store.getState().currentSession?.linked_mcp_servers).toEqual(['github']);
  });
});
