import type { StateCreator } from 'zustand';
import type {
  Session,
  Message,
  SessionMode,
  ExecStatus,
  ExecutionPlan,
  PlanProgressEvent,
  ExecutionLogEntry,
  ToolInfo,
  SystemPrompt,
  TaskMode,
  TaskState,
} from '../types';
import type { IntentResolvedEvent, SessionIntentState, TurnIntentOutcome } from '../api/intent';
import type { DecomposedIntentPayload, PlanConfirmIntent, ScopePayload } from '../api/plan';
import type {
  LlmTraceEvent,
  LlmTraceSummary,
  SessionLogEvent,
  TurnLogEntry,
  TurnLogSummary,
} from '../api/session';
import { buildPlanConfirmIntents } from '../api/plan';
import { cancelSubagent } from '../api/agents';
import * as api from '../api/tauri';
import { parseTaskState } from '../types';
import { applyStreamChunk } from './streamChunk';

export interface SessionSlice {
  sessions: Session[];
  currentSession: Session | null;
  messages: Message[];

  // Execution state
  sessionMode: SessionMode;
  executionStatus: ExecStatus;
  activePlan: ExecutionPlan | null;
  planProgress: PlanProgressEvent | null;
  executionLogs: ExecutionLogEntry[];

  // Intent domain state for the active session
  intentDomainId: string | null;
  intentDomainName: string | null;
  intentDomainMode: 'pinned' | 'none';
  /** 请求领域选择器聚焦/展开的计数器；ChatInput 拦截发送时递增。 */
  intentDomainFocusNonce: number;
  requestIntentDomainFocus: () => void;
  currentTurnIntent: IntentResolvedEvent | null;
  /** 本回合意图路由结局（`turn_intent` 事件）；`null` 表示尚未收到。 */
  currentTurnOutcome: TurnIntentOutcome | null;
  /** 当前待回复的澄清问题；非空时聊天区展示澄清卡。 */
  clarifyPrompt: { question: string; round: number; max_rounds: number } | null;

  // 拆解确认（plan）状态
  /** 待确认计划的 id；确认后作为 `send_message_stream` 的 `plan_id`。 */
  planId: string | null;
  /** 确认卡里的意图行（每个可执行步骤一行）。 */
  planIntents: PlanConfirmIntent[];
  /** 拆解原始 payload，编辑/删除后用于重建意图名与探针证据。 */
  planPayloadIntents: DecomposedIntentPayload[];
  /** 本回合资源作用域快照（只读）；`null` 表示尚未拆解。 */
  planScope: ScopePayload | null;
  /** 最近一次拿到的计划快照（确认时写入 `activePlan`）。 */
  pendingPlan: ExecutionPlan | null;
  planConfirmOpen: boolean;
  planConfirmLoading: boolean;
  /** 等待确认的原始消息；取消即不发送。 */
  planDraftContent: string | null;
  /** 待确认消息已落库的 id；重新规划时据此复用，不重复落库。 */
  planUserMessageId: string | null;

  // ── 会话日志（回合时间线）──
  /** 本回合 id；由 `beginTurn` 生成并贯穿拆解 / 流式 / 执行。 */
  activeTurnId: string | null;
  /** 当前回合实时条目（随 `session_log` 事件追加）。 */
  liveTurnLog: { turnId: string; entries: TurnLogEntry[] } | null;
  sessionLogs: TurnLogSummary[];
  sessionLogOpen: boolean;
  llmTracesByTurn: Record<string, LlmTraceSummary[]>;
  panelWidth: number;

  // ── 子代理会话（内联卡片展开查看）──
  childSessions: Session[];
  /** 已加载的子会话消息缓存，按子会话 id 索引。 */
  childMessagesBySession: Record<string, Message[]>;
  fetchChildSessions: (parentId?: string) => Promise<void>;
  fetchChildMessages: (childId: string) => Promise<void>;
  cancelChildSession: (childId: string) => Promise<void>;
  /** 当前会话的清单 / DAG；由任务工具推送填充。 */
  taskState: TaskState | null;

  beginTurn: () => string;
  appendLiveLog: (payload: SessionLogEvent) => void;
  clearLiveLog: () => void;
  fetchSessionLogs: () => Promise<void>;
  openSessionLog: () => void;
  closeSessionLog: () => void;
  setPanelWidth: (width: number) => void;
  appendLlmTrace: (payload: LlmTraceEvent) => void;
  fetchLlmTraces: (turnId: string) => Promise<void>;

  requestPlan: (content: string, reuseUserMessage?: boolean) => Promise<'chat' | 'confirm'>;
  confirmPlan: () => Promise<void>;
  cancelPlanConfirmation: () => Promise<void>;
  replanPlan: () => Promise<void>;
  updatePlanIntent: (stepId: string, instruction: string) => Promise<void>;
  removePlanIntent: (stepId: string) => Promise<void>;

  fetchSessions: () => Promise<void>;
  /** 重新拉取当前会话的消息（子代理报告到达后调用）。 */
  refreshMessages: () => Promise<void>;
  createSession: (
    title: string,
    modelId: string,
    systemPrompt?: string,
    personaId?: string,
    projectId?: string,
    provider?: string,
  ) => Promise<void>;
  selectSession: (id: string) => Promise<void>;
  deleteSession: (id: string, force?: boolean) => Promise<void>;
  updateSessionTitle: (id: string, title: string) => Promise<void>;
  updateSessionModel: (id: string, modelId: string, provider?: string) => Promise<void>;
  clearSession: () => Promise<void>;
  newChat: () => void;
  sendMessage: (content: string) => Promise<void>;
  updateSessionConfig: (id: string, config: Record<string, unknown>) => Promise<void>;
  updateSessionWorkspace: (id: string, workspacePath: string | null) => Promise<void>;
  /** 修改会话任务模式；下一回合生效。 */
  setTaskMode: (id: string, mode: TaskMode) => Promise<void>;
  /** 接收 `task_state_updated` 推送的清单或 DAG。 */
  setTaskState: (taskState: TaskState | null) => void;

  // Intent domain actions
  fetchSessionIntentState: (sessionId: string) => Promise<void>;
  setSessionIntentDomain: (sessionId: string, domainId: string | null) => Promise<void>;
  setCurrentTurnIntent: (intent: IntentResolvedEvent | null) => void;

  // Execution actions
  setSessionMode: (mode: SessionMode) => void;
  setExecutionStatus: (status: ExecStatus) => void;
  setActivePlan: (plan: ExecutionPlan | null) => void;
  setPlanProgress: (progress: PlanProgressEvent | null) => void;
  addExecutionLog: (entry: ExecutionLogEntry) => void;
  clearExecutionLogs: () => void;
  clearExecution: () => void;
  retryPlanStep: (stepId: string) => Promise<void>;
  skipPlanStep: (stepId: string) => Promise<void>;

  // ── Tools state (merged from toolSlice) ──
  tools: ToolInfo[];
  fetchTools: () => Promise<void>;
  toggleTool: (name: string, enabled: boolean) => Promise<void>;

  // ── System prompts state (merged from promptSlice) ──
  systemPrompts: SystemPrompt[];
  fetchSystemPrompts: () => Promise<void>;
  createSystemPrompt: (name: string, content: string, isDefault: boolean) => Promise<void>;
  deleteSystemPrompt: (id: string) => Promise<void>;
  setDefaultSystemPrompt: (id: string) => Promise<void>;
}

export const createSessionSlice: StateCreator<any, [], [], SessionSlice> = (set, get) => ({
  sessions: [],
  currentSession: null,
  messages: [],
  tools: [],
  systemPrompts: [],
  sessionMode: 'chat',
  executionStatus: { type: 'idle' },
  activePlan: null,
  planProgress: null,
  executionLogs: [],
  taskState: null,
  intentDomainId: null,
  intentDomainName: null,
  intentDomainMode: 'none',
  intentDomainFocusNonce: 0,
  currentTurnIntent: null,
  currentTurnOutcome: null,
  clarifyPrompt: null,
  planId: null,
  planIntents: [],
  planPayloadIntents: [],
  planScope: null,
  pendingPlan: null,
  planConfirmOpen: false,
  planConfirmLoading: false,
  planDraftContent: null,
  planUserMessageId: null,
  activeTurnId: null,
  liveTurnLog: null,
  sessionLogs: [],
  sessionLogOpen: false,
  childSessions: [],
  childMessagesBySession: {},
  llmTracesByTurn: {},
  panelWidth: (() => {
    try {
      const saved = Number(localStorage.getItem('session-log-panel-width'));
      return Number.isFinite(saved) && saved >= 360 && saved <= 900 ? saved : 480;
    } catch {
      return 480;
    }
  })(),

  fetchSessions: async () => {
    get().setLoading(true);
    try {
      const sessions = await api.listSessions(true);
      set({ sessions, loading: false });
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  refreshMessages: async () => {
    const id = get().currentSession?.id;
    if (!id) return;
    try {
      const messages = await api.getMessages(id);
      set({ messages });
    } catch (err) {
      console.error('Failed to refresh messages:', err);
    }
  },

  createSession: async (title, modelId, systemPrompt, personaId, projectId, provider) => {
    get().setLoading(true);
    try {
      const conv = await api.createSession(
        title,
        modelId,
        systemPrompt,
        personaId,
        projectId,
        provider,
      );
      await get().fetchSessionIntentState(conv.id);

      set((state: any) => ({
        sessions: [conv, ...state.sessions],
        currentSession: conv,
        messages: [],
        taskState: null,
        childSessions: [],
        childMessagesBySession: {},
        loading: false,
        error: null,
      }));
    } catch (err) {
      set({ error: String(err), loading: false });
      // 把失败抛给调用方（如欢迎页），由页面决定是否引导初始化 Git 或提示。
      throw err;
    }
  },

  selectSession: async (id) => {
    get().setLoading(true);
    try {
      const conv = await api.getSession(id);
      if (conv) {
        const messages = await api.getMessages(id);
        // Load persisted request context for this session
        const ctxJson = await api.getRequestContext(id);
        if (ctxJson) {
          try {
            get().setSessionMessages(JSON.parse(ctxJson));
          } catch (err) {
            console.error('Failed to parse session messages:', err);
          }
        }
        set({
          currentSession: conv,
          messages,
          currentTurnIntent: null,
          clarifyPrompt: null,
          childSessions: [],
          childMessagesBySession: {},
          loading: false,
        });
        await get().fetchSessionIntentState(id);
        void get().fetchChildSessions(id);
        // 恢复上次落库的清单 / DAG；解析失败按无状态处理，不影响聊天。
        try {
          const record = await api.getSessionTaskState(id);
          const task = record ? parseTaskState(record.payload) : null;
          set({ taskState: task });
        } catch (err) {
          console.error('Failed to fetch session task state:', err);
          set({ taskState: null });
        }
        // 刷新 / 切换会话后，从后端回填仍然待回答的澄清问题。
        try {
          const pending = await api.getPendingClarification(id);
          set({
            clarifyPrompt: pending
              ? { question: pending.question, round: pending.round, max_rounds: pending.max_rounds }
              : null,
          });
        } catch (err) {
          console.error('Failed to fetch pending clarification:', err);
          set({ clarifyPrompt: null });
        }
      }
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  deleteSession: async (id, force = false) => {
    get().setLoading(true);
    try {
      await api.deleteSession(id, force);
      const isCurrent = get().currentSession?.id === id;
      set((state: any) => ({
        sessions: state.sessions.filter((c: Session) => c.id !== id),
        currentSession: isCurrent ? null : state.currentSession,
        messages: isCurrent ? [] : state.messages,
        intentDomainId: isCurrent ? null : state.intentDomainId,
        intentDomainName: isCurrent ? null : state.intentDomainName,
        intentDomainMode: isCurrent ? 'none' : state.intentDomainMode,
        currentTurnIntent: isCurrent ? null : state.currentTurnIntent,
        planId: isCurrent ? null : state.planId,
        planIntents: isCurrent ? [] : state.planIntents,
        planScope: isCurrent ? null : state.planScope,
        planConfirmOpen: isCurrent ? false : state.planConfirmOpen,
        planDraftContent: isCurrent ? null : state.planDraftContent,
        loading: false,
      }));
      if (isCurrent) {
        // 删除当前会话后切换到会话初始页
        get().newChat();
      }
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  updateSessionTitle: async (id, title) => {
    try {
      await api.updateSessionTitle(id, title);
      set((state: any) => ({
        sessions: state.sessions.map((c: Session) => (c.id === id ? { ...c, title } : c)),
        currentSession:
          state.currentSession?.id === id
            ? { ...state.currentSession, title }
            : state.currentSession,
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  updateSessionModel: async (id, modelId, provider) => {
    try {
      await api.updateSessionModel(id, modelId, provider);
      set((state: any) => ({
        sessions: state.sessions.map((c: Session) =>
          c.id === id ? { ...c, model_id: modelId, provider: provider ?? c.provider } : c,
        ),
        currentSession:
          state.currentSession?.id === id
            ? {
                ...state.currentSession,
                model_id: modelId,
                provider: provider ?? state.currentSession.provider,
              }
            : state.currentSession,
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  clearSession: async () => {
    const { currentSession } = get();
    if (!currentSession) return;
    try {
      await api.clearSession(currentSession.id);
      set({ messages: [] });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  newChat: () => {
    set({
      currentSession: null,
      messages: [],
      taskState: null,
      intentDomainId: null,
      intentDomainName: null,
      intentDomainMode: 'none',
      currentTurnIntent: null,
      planId: null,
      planIntents: [],
      planScope: null,
      planConfirmOpen: false,
      planDraftContent: null,
      planUserMessageId: null,
      clarifyPrompt: null,
      childSessions: [],
      childMessagesBySession: {},
    });
  },

  sendMessage: async (content) => {
    const { currentSession } = get();
    if (!currentSession) return;

    const userMessage: Message = {
      id: Date.now().toString(),
      session_id: currentSession.id,
      role: 'user',
      content,
      created_at: new Date().toISOString(),
    };

    set((state: any) => ({
      messages: [...state.messages, userMessage],
      loading: true,
      error: null,
      currentTurnIntent: null,
    }));

    try {
      const assistantMsg = await api.sendMessage(currentSession.id, content);
      set((state: any) => ({
        messages: [...state.messages, assistantMsg],
        loading: false,
      }));
    } catch (err) {
      set({ error: String(err), loading: false });
    }
  },

  updateSessionConfig: async (id, config) => {
    try {
      const configStr = JSON.stringify(config);
      await api.updateSessionConfig(id, configStr);
      set((state: any) => ({
        sessions: state.sessions.map((s: any) => (s.id === id ? { ...s, config: configStr } : s)),
        currentSession:
          state.currentSession?.id === id
            ? { ...state.currentSession, config: configStr }
            : state.currentSession,
      }));
    } catch (err) {
      console.error('Failed to update session config:', err);
    }
  },

  setTaskMode: async (id, mode) => {
    try {
      await api.updateSessionTaskMode(id, mode);
      // 切模式只影响下一回合；旧模式的清单/DAG 不再适用，清空面板。
      set((state: any) => {
        const isCurrent = state.currentSession?.id === id;
        return {
          sessions: state.sessions.map((s: any) => (s.id === id ? { ...s, task_mode: mode } : s)),
          currentSession: isCurrent
            ? { ...state.currentSession, task_mode: mode }
            : state.currentSession,
          ...(isCurrent ? { taskState: null } : {}),
        };
      });
    } catch (err) {
      console.error('Failed to update session task mode:', err);
    }
  },

  setTaskState: (taskState) => set({ taskState }),

  // ── Intent Domain Actions ──

  fetchSessionIntentState: async (sessionId) => {
    try {
      const state: SessionIntentState = await api.getSessionIntentState(sessionId);
      set({
        intentDomainId: state.domain_id,
        intentDomainName: state.domain_name,
        intentDomainMode: state.mode,
      });
    } catch (err) {
      console.error('Failed to fetch session intent state:', err);
    }
  },

  setSessionIntentDomain: async (sessionId, domainId) => {
    try {
      // 切换领域后旧的候选集合与待确认计划都失效：先丢弃计划，
      // 下一次发送时重新拆解（「触发重新规划」）。
      const stalePlanId = get().planId;
      if (stalePlanId) {
        try {
          await api.cancelPlan(stalePlanId);
        } catch (err) {
          console.error('Failed to cancel stale plan:', err);
        }
      }
      const state: SessionIntentState = await api.setSessionIntentDomain(sessionId, domainId);
      const session: Session | null = get().currentSession;
      set({
        // 后端已清除该会话的拆解缓存，本地同步，下一次发送重新拆解。
        currentSession: session ? { ...session, active_plan_id: null } : null,
        intentDomainId: state.domain_id,
        intentDomainName: state.domain_name,
        intentDomainMode: state.mode,
        currentTurnIntent: null,
        planId: null,
        planIntents: [],
        planPayloadIntents: [],
        planScope: null,
        pendingPlan: null,
        planConfirmOpen: false,
        planConfirmLoading: false,
        planDraftContent: null,
      });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  setCurrentTurnIntent: (intent) => set({ currentTurnIntent: intent }),

  requestIntentDomainFocus: () =>
    set((state: any) => ({ intentDomainFocusNonce: state.intentDomainFocusNonce + 1 })),

  // ── 会话日志 ──

  beginTurn: () => {
    const turnId =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID()
        : `turn-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    set({ activeTurnId: turnId, liveTurnLog: { turnId, entries: [] } });
    return turnId;
  },

  appendLiveLog: (payload) => {
    // 跨会话事件直接丢弃：抽屉只看当前会话。
    if (payload.session_id !== get().currentSession?.id) return;
    set((state: any) => {
      const live = state.liveTurnLog;
      const entries =
        live && live.turnId === payload.turn_id
          ? [...live.entries, payload.entry]
          : [payload.entry];
      return { liveTurnLog: { turnId: payload.turn_id, entries } };
    });
  },

  clearLiveLog: () => set({ liveTurnLog: null }),

  fetchSessionLogs: async () => {
    const sessionId = get().currentSession?.id;
    if (!sessionId) return;
    try {
      const logs = await api.getSessionTurnLogs(sessionId);
      set({ sessionLogs: logs });
    } catch (err) {
      console.error('Failed to fetch session turn logs:', err);
    }
  },

  openSessionLog: () => {
    set({ sessionLogOpen: true });
    void get().fetchSessionLogs();
  },

  closeSessionLog: () => set({ sessionLogOpen: false }),

  // ── 子代理会话 ──

  fetchChildSessions: async (parentId) => {
    const id = parentId ?? get().currentSession?.id;
    if (!id) return;
    try {
      const childSessions = await api.listChildSessions(id);
      // 会话已切换：丢弃过期结果，避免把别的父会话子列表写进当前视图。
      if (get().currentSession?.id !== id) return;
      set({ childSessions });
    } catch (err) {
      console.error('Failed to fetch child sessions:', err);
    }
  },

  fetchChildMessages: async (childId) => {
    try {
      const messages = await api.getMessages(childId);
      set((state: Pick<SessionSlice, 'childMessagesBySession'>) => ({
        childMessagesBySession: { ...state.childMessagesBySession, [childId]: messages },
      }));
    } catch (err) {
      console.error('Failed to fetch child session messages:', err);
    }
  },

  cancelChildSession: async (childId) => {
    try {
      await cancelSubagent(childId);
      await get().fetchChildSessions();
      if (get().childMessagesBySession[childId]) {
        await get().fetchChildMessages(childId);
      }
    } catch (err) {
      console.error('Failed to cancel child session:', err);
    }
  },

  setPanelWidth: (width) => {
    const panelWidth = Math.min(900, Math.max(360, Math.round(width)));
    set({ panelWidth });
    try {
      localStorage.setItem('session-log-panel-width', String(panelWidth));
    } catch {
      // 本地存储不可用时仍保留当前会话内宽度。
    }
  },

  appendLlmTrace: (payload) => {
    if (payload.session_id !== get().currentSession?.id) return;
    set((state: any) => {
      const current = state.llmTracesByTurn[payload.turn_id] ?? [];
      if (current.some((trace: LlmTraceSummary) => trace.seq === payload.trace.seq)) return {};
      return {
        llmTracesByTurn: {
          ...state.llmTracesByTurn,
          [payload.turn_id]: [...current, payload.trace].sort(
            (left: LlmTraceSummary, right: LlmTraceSummary) => left.seq - right.seq,
          ),
        },
      };
    });
  },

  fetchLlmTraces: async (turnId) => {
    try {
      const traces = await api.getSessionLlmTraces(turnId);
      set((state: any) => ({
        llmTracesByTurn: {
          ...state.llmTracesByTurn,
          [turnId]: traces,
        },
      }));
    } catch (err) {
      console.error('Failed to fetch LLM traces:', err);
    }
  },

  // ── 拆解确认（plan）──

  requestPlan: async (content, reuseUserMessage) => {
    const session: Session | null = get().currentSession;
    if (!session) return 'chat';

    set({ planConfirmLoading: true, error: null });
    // 发送即显示：先本地追加，拆解返回后用落库消息替换（真实 id）。
    const tempMessageId = reuseUserMessage ? null : `pending-${Date.now()}`;
    if (tempMessageId) {
      const userMessage: Message = {
        id: tempMessageId,
        session_id: session.id,
        role: 'user',
        content,
        created_at: new Date().toISOString(),
      };
      set({ messages: [...get().messages, userMessage] });
    }
    try {
      const turnId = get().activeTurnId ?? get().beginTurn();
      const result = await api.decomposeMessage(
        session.id,
        content,
        turnId,
        reuseUserMessage ? (get().planUserMessageId ?? undefined) : undefined,
      );
      const storedMessage = result.user_message;
      if (storedMessage) {
        set({
          planUserMessageId: storedMessage.id,
          ...(tempMessageId
            ? {
                messages: get().messages.map((message: Message) =>
                  message.id === tempMessageId ? storedMessage : message,
                ),
              }
            : {}),
        });
      }
      // 分解器不可用（超时 / 调用失败）：不弹确认卡，也不缓存——提示用户，
      // 本条消息照常按普通聊天发送，下一条消息会重试拆解。
      if (result.unavailable) {
        set({
          planConfirmLoading: false,
          error: '意图拆解服务暂时不可用，本条消息按普通聊天处理。',
        });
        return 'chat';
      }
      // 合法零意图：后端已落 0 步缓存计划，同步本地指向后后续消息不再拆解。
      if (!result.plan_id) {
        set({ planConfirmLoading: false });
        return 'chat';
      }
      if (result.intents.length === 0) {
        set({
          currentSession: { ...session, active_plan_id: result.plan_id },
          planConfirmLoading: false,
        });
        return 'chat';
      }

      // 计划详情提供 step_id（删步骤 / 改指令需要）；拿不到时降级为只读快照。
      let plan: ExecutionPlan | null = null;
      try {
        const detail = await api.getPlanDetail(result.plan_id);
        plan = detail?.plan ?? null;
      } catch (err) {
        console.error('Failed to load plan detail:', err);
      }

      set({
        currentSession: { ...session, active_plan_id: result.plan_id },
        planId: result.plan_id,
        planDraftContent: content,
        planPayloadIntents: result.intents,
        planScope: result.scope ?? null,
        planIntents: buildPlanConfirmIntents(plan, result.intents),
        pendingPlan: plan,
        planConfirmOpen: true,
        planConfirmLoading: false,
      });
      return 'confirm';
    } catch (err) {
      // 拆解失败不能让消息发不出去：退化为普通聊天。
      console.error('Failed to decompose message:', err);
      set({ planConfirmLoading: false });
      return 'chat';
    }
  },

  confirmPlan: async () => {
    const { planId, pendingPlan, currentSession } = get();
    if (!planId || !currentSession) return;

    // 确认后才把计划接上真实来源，供时间线与状态栏展示。
    set({
      currentSession: { ...currentSession, active_plan_id: planId },
      activePlan: pendingPlan,
      executionStatus: { type: 'running', step_index: 0, started_at: new Date().toISOString() },
      planProgress: null,
      planConfirmOpen: false,
      planConfirmLoading: false,
      planId: null,
      planIntents: [],
      planPayloadIntents: [],
      planScope: null,
      pendingPlan: null,
      planDraftContent: null,
      loading: true,
      isStreaming: true,
      streamingContent: '',
      activeToolCalls: [],
      error: null,
      clarifyPrompt: null,
    });

    try {
      // 计划已在后端落库，确认只触发执行；不再重发原始消息（避免重复用户气泡）。
      await api.executePlanStream(currentSession.id, planId, (chunk) =>
        applyStreamChunk(set, get, chunk, currentSession),
      );
    } catch (err) {
      // 执行入口失败时必须退出运行态，否则状态栏会一直停在「任务执行中」。
      set({
        error: String(err),
        loading: false,
        isStreaming: false,
        executionStatus: { type: 'failed', step_index: 0, error: String(err) },
      });
      return;
    }

    // 执行流正常结束：后端已落计划终态，前端必须同步收尾，否则状态栏会一直停在「执行中」。
    // （`plan_progress` 事件在统一回合入口重构后已不再发出。）
    let plan = get().activePlan;
    try {
      plan = (await api.getPlanDetail(planId))?.plan ?? plan;
    } catch (err) {
      console.error('Failed to refresh plan after execution:', err);
    }
    // 会话已切换：迟到的收尾不能写到新会话界面。
    if (get().currentSession?.id !== currentSession.id) return;
    if (plan?.status === 'cancelled') {
      set({ activePlan: null, executionStatus: { type: 'idle' }, planProgress: null });
      return;
    }
    if (plan?.status === 'failed') {
      const failedIndex = plan.steps.findIndex(
        (step: ExecutionPlan['steps'][number]) => step.status === 'failed',
      );
      set({
        activePlan: plan,
        executionStatus: {
          type: 'failed',
          step_index: Math.max(failedIndex, 0),
          error: plan.steps[failedIndex]?.error ?? '计划执行失败',
        },
      });
      return;
    }
    set({
      activePlan: plan,
      executionStatus: {
        type: 'completed',
        finished_at: plan?.finished_at ?? new Date().toISOString(),
      },
    });
  },

  cancelPlanConfirmation: async () => {
    const { planId, currentSession } = get();
    if (planId) {
      try {
        await api.cancelPlan(planId);
      } catch (err) {
        console.error('Failed to cancel plan:', err);
      }
    }
    // 取消 = 这条消息根本不发出去；后端已解除会话指向，本地同步清空。
    set({
      currentSession: currentSession ? { ...currentSession, active_plan_id: null } : null,
      planConfirmOpen: false,
      planConfirmLoading: false,
      planId: null,
      planIntents: [],
      planPayloadIntents: [],
      planScope: null,
      pendingPlan: null,
      planDraftContent: null,
      planUserMessageId: null,
      currentTurnIntent: null,
      activeTurnId: null,
      liveTurnLog: null,
    });
  },

  replanPlan: async () => {
    const { planId, planDraftContent, currentSession } = get();
    if (!planDraftContent) return;

    if (planId) {
      try {
        await api.cancelPlan(planId);
      } catch (err) {
        console.error('Failed to cancel plan before replan:', err);
      }
    }
    set({
      // 旧计划已丢弃，本地缓存指向也要清空，否则 requestPlan 会当成「已有拆解结果」。
      currentSession: currentSession ? { ...currentSession, active_plan_id: null } : null,
      planConfirmOpen: false,
      planConfirmLoading: true,
      planId: null,
      planIntents: [],
      planPayloadIntents: [],
      planScope: null,
      pendingPlan: null,
      currentTurnIntent: null,
    });

    const outcome = await get().requestPlan(planDraftContent, true);
    if (outcome === 'chat') {
      // 重新拆解后零意图：按普通聊天发送，用户本来就打算发这条消息。
      const personaId = (get().activePersonaId as string | null) ?? undefined;
      await get().sendMessageStream(planDraftContent, undefined, personaId, undefined, true);
    }
  },

  updatePlanIntent: async (stepId, instruction) => {
    const { planId, planPayloadIntents } = get();
    if (!planId || !stepId) return;
    set({ planConfirmLoading: true });
    try {
      const plan: ExecutionPlan = await api.updatePlanStep(planId, stepId, instruction);
      set({
        pendingPlan: plan,
        planIntents: buildPlanConfirmIntents(plan, planPayloadIntents),
        planConfirmLoading: false,
      });
    } catch (err) {
      set({ error: String(err), planConfirmLoading: false });
    }
  },

  removePlanIntent: async (stepId) => {
    const { planId, planPayloadIntents } = get();
    if (!planId || !stepId) return;
    set({ planConfirmLoading: true });
    try {
      const plan: ExecutionPlan = await api.removePlanStep(planId, stepId);
      set({
        pendingPlan: plan,
        planIntents: buildPlanConfirmIntents(plan, planPayloadIntents),
        planConfirmLoading: false,
      });
    } catch (err) {
      set({ error: String(err), planConfirmLoading: false });
    }
  },

  // ── Execution Actions ──

  setSessionMode: (mode) => set({ sessionMode: mode }),

  setExecutionStatus: (status) => set({ executionStatus: status }),

  setActivePlan: (plan) => set({ activePlan: plan }),

  setPlanProgress: (progress) => set({ planProgress: progress }),

  addExecutionLog: (entry) => {
    // Add execution log as a visible message in the chat
    const sessionId = get().currentSession?.id;
    if (!sessionId) return;
    const logMsg: Message = {
      id: `exec-log-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      session_id: sessionId,
      role: 'tool',
      content: `[${entry.step}] ${entry.message}`,
      created_at: entry.timestamp,
    };
    set((state: SessionSlice) => ({
      executionLogs: [...state.executionLogs, entry].slice(-200),
      messages: [...state.messages, logMsg],
    }));
  },

  updateSessionWorkspace: async (id, workspacePath) => {
    const state: SessionSlice = get();
    const session = state.sessions.find((s) => s.id === id);
    if (!session) return;
    let config: Record<string, unknown> = {};
    const rawConfig = session.config;
    if (rawConfig) {
      try {
        config = JSON.parse(rawConfig);
      } catch {
        config = {};
      }
    }
    if (workspacePath) {
      config.workspace_path = workspacePath;
    } else {
      delete config.workspace_path;
    }
    await get().updateSessionConfig(id, config);
  },

  clearExecutionLogs: () => set({ executionLogs: [] }),

  clearExecution: () =>
    set({ activePlan: null, executionStatus: { type: 'idle' }, planProgress: null }),

  retryPlanStep: async (stepId) => {
    const { activePlan, currentSession } = get();
    if (!activePlan || !currentSession) return;
    try {
      const detail = await api.retryPlanStep(currentSession.id, activePlan.id, stepId);
      // 后端返回最新计划详情，用它覆盖时间线快照。
      set({ activePlan: detail.plan, error: null });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  skipPlanStep: async (stepId) => {
    const { activePlan, currentSession } = get();
    if (!activePlan || !currentSession) return;
    try {
      const detail = await api.skipPlanStep(currentSession.id, activePlan.id, stepId);
      set({ activePlan: detail.plan, error: null });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  // ── Tools (merged from toolSlice) ──

  fetchTools: async () => {
    try {
      const tools = await api.listTools();
      set({ tools });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  toggleTool: async (name, enabled) => {
    try {
      await api.toggleTool(name, enabled);
      set((state: any) => ({
        tools: state.tools.map((t: any) => (t.name === name ? { ...t, enabled } : t)),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  // ── System prompts (merged from promptSlice) ──

  fetchSystemPrompts: async () => {
    try {
      const prompts = await api.listSystemPrompts();
      set({ systemPrompts: prompts });
    } catch (err) {
      set({ error: String(err) });
    }
  },

  createSystemPrompt: async (name, content, isDefault) => {
    try {
      const prompt = await api.createSystemPrompt(name, content, isDefault);
      set((state: any) => ({
        systemPrompts: [prompt, ...state.systemPrompts],
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  deleteSystemPrompt: async (id) => {
    try {
      await api.deleteSystemPrompt(id);
      set((state: any) => ({
        systemPrompts: state.systemPrompts.filter((p: any) => p.id !== id),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },

  setDefaultSystemPrompt: async (id) => {
    try {
      await api.setDefaultSystemPrompt(id);
      set((state: any) => ({
        systemPrompts: state.systemPrompts.map((p: any) => ({
          ...p,
          is_default: p.id === id,
        })),
      }));
    } catch (err) {
      set({ error: String(err) });
    }
  },
});
