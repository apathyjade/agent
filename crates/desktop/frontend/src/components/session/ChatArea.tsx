import { useState, useRef, useEffect, useCallback, useMemo, memo } from 'react';
import {
  Loader2,
  Sparkles,
  ArrowDown,
  FileText,
  History,
  XCircle,
} from 'lucide-react';
import { useStore } from '../../store';
import { MessageBubble, ToolCallCard } from './MessageBubble';
import { SubagentCard } from './SubagentCard';
import { SubagentDetailView } from './SubagentDetailView';
import { buildSessionTimeline, type TimelineSubagentItem } from './sessionTimeline';
import { ChatInput } from './ChatInput';
import { ExecutionStatusBar } from '../management/ExecutionStatusBar';
import { PlanTimeline } from './PlanTimeline';
import { phaseLabel } from './phaseLabel';
import { PlanConfirmDialog } from './PlanConfirmDialog';
import { SessionIntentSelector } from './SessionIntentSelector';
import { TaskPanel } from './TaskPanel';
import { IntentResolvedBadge, IntentUncertaintyNotice } from './IntentResolvedBadge';
import { ToolApprovalBar } from './ToolApprovalBar';
import { SessionLogPanel } from './SessionLogPanel';
import { ClarifyPrompt } from './ClarifyPrompt';
import { SessionGitBadge } from '../chat/SessionGitBadge';

interface SubagentStackEntry {
  item: TimelineSubagentItem;
  /** 该项位于哪个会话的消息流：null 表示主时间线，否则为父级子会话 id。 */
  parentSessionId: string | null;
}

const StreamingMessage = memo(function StreamingMessage({ content }: { content: string }) {
  return (
    <div className="flex gap-3">
      <div className="mt-0.5 flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-full bg-purple-100 text-purple-600 dark:bg-purple-900/50 dark:text-purple-300">
        <Sparkles size={14} />
      </div>
      <div className="min-w-0 flex-1 rounded-xl border border-gray-200/80 bg-white px-4 py-3 shadow-sm dark:border-gray-700 dark:bg-gray-800/50">
        <div className="mb-2 flex items-center gap-2 text-[11px] text-gray-400 dark:text-gray-500">
          <span className="font-semibold text-purple-600 dark:text-purple-400">Agent</span>
          <span className="tui-cursor">生成中</span>
        </div>
        <div className="text-sm leading-relaxed whitespace-pre-wrap break-words text-gray-800 dark:text-gray-100">
          {content}
          <span className="tui-cursor" />
        </div>
      </div>
    </div>
  );
});

const SummaryDivider = memo(function SummaryDivider({
  summary,
  messageCount,
}: {
  summary: string;
  messageCount: number;
}) {
  const [expanded, setExpanded] = useState(false);
  return (
    <div className="rounded-xl border border-amber-200/70 bg-amber-50/60 dark:border-amber-800/50 dark:bg-amber-900/10">
      <button
        type="button"
        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs select-none"
        onClick={() => setExpanded((v) => !v)}
      >
        <FileText size={12} className="text-amber-500" />
        <span className="font-medium text-amber-600 dark:text-amber-400">摘要</span>
        <span className="text-gray-400">{messageCount} messages compressed</span>
        <span className="ml-auto text-gray-400">{expanded ? '收起' : '展开'}</span>
      </button>
      {expanded && (
        <div className="border-t border-amber-200/60 px-3 py-2 text-xs leading-relaxed text-gray-600 dark:border-amber-800/40 dark:text-gray-300">
          {summary}
        </div>
      )}
    </div>
  );
});

export function ChatArea() {
  const currentSession = useStore((s) => s.currentSession);
  const messages = useStore((s) => s.messages);
  const loading = useStore((s) => s.loading);
  const error = useStore((s) => s.error);
  const isStreaming = useStore((s) => s.isStreaming);
  const streamingContent = useStore((s) => s.streamingContent);
  const activeToolCalls = useStore((s) => s.activeToolCalls);
  const currentPhase = useStore((s) => s.currentPhase);
  const personas = useStore((s) => s.personas);
  const setError = useStore((s) => s.setError);
  const summaries = useStore((s) => s.summaries);
  const fetchSummaries = useStore((s) => s.fetchSummaries);
  const currentTurnIntent = useStore((s) => s.currentTurnIntent);
  const clarifyPrompt = useStore((s) => s.clarifyPrompt);
  const openSessionLog = useStore((s) => s.openSessionLog);
  const childSessions = useStore((s) => s.childSessions);
  const fetchChildSessions = useStore((s) => s.fetchChildSessions);
  const refreshSessionGitStatus = useStore((s) => s.refreshSessionGitStatus);

  // 切换会话时刷新该会话的 Git 状态。
  useEffect(() => {
    if (currentSession?.id) {
      void refreshSessionGitStatus(currentSession.id);
    }
  }, [currentSession?.id, refreshSessionGitStatus]);

  // 拆解确认卡（受控）
  const planConfirmOpen = useStore((s) => s.planConfirmOpen);
  const planId = useStore((s) => s.planId);
  const planIntents = useStore((s) => s.planIntents);
  const planScope = useStore((s) => s.planScope);
  const planConfirmLoading = useStore((s) => s.planConfirmLoading);
  const confirmPlan = useStore((s) => s.confirmPlan);
  const cancelPlanConfirmation = useStore((s) => s.cancelPlanConfirmation);
  const replanPlan = useStore((s) => s.replanPlan);
  const removePlanIntent = useStore((s) => s.removePlanIntent);
  const updatePlanIntent = useStore((s) => s.updatePlanIntent);
  const childMessagesBySession = useStore((s) => s.childMessagesBySession);

  const [isNearBottom, setIsNearBottom] = useState(true);
  const [showScrollButton, setShowScrollButton] = useState(false);
  const [subagentStack, setSubagentStack] = useState<SubagentStackEntry[]>([]);

  const messagesEndRef = useRef<HTMLDivElement>(null);
  const messagesContainerRef = useRef<HTMLDivElement>(null);
  const autoScrollTimeoutRef = useRef<number | null>(null);
  const savedScrollTopRef = useRef(0);
  const skipAutoScrollRef = useRef(false);

  const timeline = useMemo(
    () => buildSessionTimeline(messages, childSessions, summaries),
    [messages, childSessions, summaries],
  );

  // 子页面优先取所属时间线中的最新项刷新状态与回报，避免停留在打开时的旧快照。
  const viewingSubagent = useMemo(() => {
    const top = subagentStack[subagentStack.length - 1];
    if (!top) return null;
    const { item, parentSessionId } = top;
    if (parentSessionId === null) {
      return (
        timeline.find(
          (entry): entry is TimelineSubagentItem => entry.kind === 'subagent' && entry.id === item.id,
        ) ?? item
      );
    }
    const parentMessages = childMessagesBySession[parentSessionId];
    if (!parentMessages) return item;
    const childSessionsForParent = item.childSession ? [item.childSession] : [];
    return (
      buildSessionTimeline(parentMessages, childSessionsForParent).find(
        (entry): entry is TimelineSubagentItem => entry.kind === 'subagent' && entry.id === item.id,
      ) ?? item
    );
  }, [subagentStack, timeline, childMessagesBySession]);

  const openSubagent = useCallback(
    (item: TimelineSubagentItem, parentSessionId: string | null = null) => {
      if (subagentStack.length === 0 && messagesContainerRef.current) {
        savedScrollTopRef.current = messagesContainerRef.current.scrollTop;
      }
      setSubagentStack((stack) => [...stack, { item, parentSessionId }]);
    },
    [subagentStack.length],
  );

  const handleSubagentBack = useCallback(() => {
    // 回到主会话这一跳要跳过自动滚底，否则会覆盖稍后恢复的滚动位置。
    if (subagentStack.length === 1) skipAutoScrollRef.current = true;
    setSubagentStack((stack) => stack.slice(0, -1));
  }, [subagentStack.length]);

  // 仍在执行的调用显示在底部实时区；已落库的调用已进入时间线，不重复展示。
  const pendingToolCalls = useMemo(
    () => activeToolCalls.filter((tc) => tc.status === 'calling'),
    [activeToolCalls],
  );

  const scrollToBottom = useCallback((behavior: ScrollBehavior = 'smooth') => {
    if (messagesEndRef.current) {
      messagesEndRef.current.scrollIntoView({ behavior });
    }
  }, []);

  const handleScroll = useCallback(() => {
    const container = messagesContainerRef.current;
    if (!container) return;
    const { scrollTop, scrollHeight, clientHeight } = container;
    const distanceFromBottom = scrollHeight - scrollTop - clientHeight;
    const wasNearBottom = distanceFromBottom < 200;
    setIsNearBottom(wasNearBottom);
    setShowScrollButton(!wasNearBottom && (isStreaming || messages.length > 5));
  }, [isStreaming, messages.length]);

  useEffect(() => {
    if (skipAutoScrollRef.current) {
      skipAutoScrollRef.current = false;
      return;
    }
    if (!viewingSubagent && isNearBottom && (messages.length > 0 || streamingContent)) {
      if (autoScrollTimeoutRef.current) clearTimeout(autoScrollTimeoutRef.current);
      autoScrollTimeoutRef.current = window.setTimeout(() => scrollToBottom('auto'), 50);
    }
    return () => {
      if (autoScrollTimeoutRef.current) clearTimeout(autoScrollTimeoutRef.current);
    };
  }, [messages.length, streamingContent, activeToolCalls.length, isNearBottom, scrollToBottom, viewingSubagent]);

  // 返回主会话时恢复打开子页面前的滚动位置，恢复后清空避免跨会话误用。
  useEffect(() => {
    if (subagentStack.length === 0 && savedScrollTopRef.current > 0 && messagesContainerRef.current) {
      messagesContainerRef.current.scrollTop = savedScrollTopRef.current;
      savedScrollTopRef.current = 0;
    }
  }, [subagentStack.length]);

  useEffect(() => {
    if (currentSession?.id) {
      savedScrollTopRef.current = 0;
      skipAutoScrollRef.current = false;
      setSubagentStack([]);
      fetchSummaries(currentSession.id);
    }
  }, [currentSession?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (currentSession?.id) void fetchChildSessions(currentSession.id);
  }, [currentSession?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Esc key to cancel autonomous execution
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        const state = useStore.getState();
        if (state.activePlan) {
          state.clearExecution();
        }
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, []);

  const handleChatSend = useCallback(async (content: string) => {
    setIsNearBottom(true);
    setShowScrollButton(false);
    const state = useStore.getState();
    const pid = state.activePersonaId;
    // 先拆解：有意图则弹确认卡（消息暂不发送），零意图直接走普通聊天。
    const outcome = await state.requestPlan(content);
    if (outcome === 'chat') {
      await state.sendMessageStream(content, undefined, pid ?? undefined, undefined, true);
    }
  }, []);

  const handleRetry = useCallback(() => setError(null), [setError]);

  if (!currentSession) return null;

  return (
    <div className="h-full min-w-0 flex flex-row bg-gray-50/50 dark:bg-gray-900 transition-colors">
      <div className="h-full min-w-0 flex-1 flex flex-col">
      {/* Top status bar — session context badges */}
      <div className="flex items-center justify-between px-6 py-2.5 border-b border-gray-100 dark:border-gray-700 bg-white/80 dark:bg-gray-900/80 backdrop-blur-sm flex-shrink-0">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <SessionIntentSelector />
          <SessionGitBadge />
          {currentTurnIntent && <IntentResolvedBadge intent={currentTurnIntent} />}
          {currentSession.system_prompt && (
            <span className="px-2 py-0.5 bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap">
              提示词已加载
            </span>
          )}
          {(() => {
            const sessionPersona = currentSession.persona_id
              ? personas.find((p) => p.id === currentSession.persona_id)
              : null;
            return sessionPersona ? (
              <span className="inline-flex items-center gap-1 px-2 py-0.5 bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap">
                <span>{sessionPersona.emoji}</span>
                <span>{sessionPersona.name}</span>
              </span>
            ) : null;
          })()}
        </div>
        <div className="flex items-center gap-3 text-[11px] text-gray-400 dark:text-gray-500 flex-shrink-0 ml-3">
          <button
            type="button"
            onClick={openSessionLog}
            title="会话日志"
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded hover:bg-gray-100 dark:hover:bg-gray-800 text-gray-500 dark:text-gray-400"
          >
            <History size={12} />
            会话日志
          </button>
          <span>{messages.length} 条消息</span>
          {isStreaming && (
            <span className="flex items-center gap-1 text-purple-600">
              <Loader2 size={11} className="animate-spin" />
              生成中...
            </span>
          )}
        </div>
      </div>

      <IntentUncertaintyNotice intent={currentTurnIntent} />

      <TaskPanel />

      {/* Message stream */}
      <div
        ref={messagesContainerRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto relative"
      >
        <div className="px-6 py-6 max-w-4xl mx-auto">
          {viewingSubagent ? (
            <SubagentDetailView
              item={viewingSubagent}
              backLabel={subagentStack.length > 1 ? '返回上一级' : '返回主会话'}
              onBack={handleSubagentBack}
              onOpenSubagent={(item) => openSubagent(item, viewingSubagent.childSessionId)}
            />
          ) : messages.length === 0 && !isStreaming && !loading && !error ? (
            <div className="flex flex-col items-center justify-center py-24 text-center select-none">
              <Sparkles size={28} className="text-gray-300 dark:text-gray-600 mb-4" />
              <p className="text-sm text-gray-400 dark:text-gray-500 mb-1">暂无消息</p>
              <p className="text-xs text-gray-300 dark:text-gray-600">输入消息开始对话</p>
            </div>
          ) : (
            /* 单一时间线容器：历史消息、工具、子代理、摘要与流式实时内容统一排布，避免脱离时间线。 */
            <div className="space-y-3">
              {timeline.map((item) => {
                if (item.kind === 'message') {
                  return <MessageBubble key={item.message.id} message={item.message} />;
                }
                if (item.kind === 'tool') {
                  return (
                    <ToolCallCard
                      key={item.id}
                      name={item.name}
                      args={item.args}
                      result={item.result}
                      status={item.status}
                      createdAt={item.createdAt}
                    />
                  );
                }
                if (item.kind === 'summary') {
                  return (
                    <SummaryDivider
                      key={item.id}
                      summary={item.summary}
                      messageCount={item.messageCount}
                    />
                  );
                }
                return <SubagentCard key={item.id} item={item} onOpen={(it) => openSubagent(it, null)} />;
              })}

              {/* Phase indicator */}
              {isStreaming && currentPhase && activeToolCalls.length === 0 && !streamingContent && (
                <div className="flex items-center gap-2 px-1 py-2">
                  <Loader2 size={12} className="animate-spin text-purple-500" />
                  <span className="text-xs text-purple-500 dark:text-purple-400">
                    {phaseLabel(currentPhase)}
                  </span>
                </div>
              )}

              {/* 正在执行的工具调用 */}
              {isStreaming &&
                pendingToolCalls.map((tc) => (
                  <ToolCallCard
                    key={tc.id}
                    name={tc.name.replace(/_/g, ' ')}
                    args={tc.arguments ? JSON.stringify(tc.arguments) : ''}
                    result={tc.result || ''}
                    status={tc.status}
                  />
                ))}

              {/* Streaming content */}
              {isStreaming && streamingContent && (
                <StreamingMessage content={streamingContent} />
              )}

              {/* Loading */}
              {loading && !isStreaming && (
                <div className="flex items-center gap-2 px-1">
                  <Loader2 size={12} className="animate-spin text-purple-500" />
                  <span className="text-xs text-gray-400">思考中...</span>
                </div>
              )}

              {/* Error */}
              {error && (
                <div className="rounded-xl border border-red-200 bg-red-50 px-4 py-3 dark:border-red-800/60 dark:bg-red-900/20">
                  <div className="flex items-center gap-2 text-xs font-medium text-red-600 dark:text-red-400">
                    <XCircle size={13} />
                    <span>Error</span>
                  </div>
                  <div className="mt-1 text-sm text-red-600 dark:text-red-300">
                    {error}
                    <button
                      onClick={handleRetry}
                      className="ml-2 text-xs text-purple-600 hover:underline dark:text-purple-400"
                    >
                      重试
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}

          <div ref={messagesEndRef} />
        </div>

        {/* Scroll button */}
        {showScrollButton && (
          <button
            onClick={() => {
              scrollToBottom('smooth');
              setIsNearBottom(true);
              setShowScrollButton(false);
            }}
            className="absolute bottom-4 left-1/2 -translate-x-1/2 p-2 rounded-full bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-700 shadow-lg hover:bg-gray-50 dark:hover:bg-gray-700 transition-all z-10"
          >
            <ArrowDown size={18} className="text-gray-600 dark:text-gray-400" />
          </button>
        )}
      </div>

      {/* Execution status bar */}
      <ExecutionStatusBar />

      {/* Plan timeline */}
      <PlanTimeline />

      {/* 拆解结果确认卡 */}
      <PlanConfirmDialog
        open={planConfirmOpen}
        planId={planId}
        intents={planIntents}
        scope={planScope}
        loading={planConfirmLoading}
        onConfirm={confirmPlan}
        onCancel={cancelPlanConfirmation}
        onReplan={replanPlan}
        onRemoveIntent={removePlanIntent}
        onUpdateInstruction={updatePlanIntent}
      />

      {/* 澄清提示卡：意图路由要求澄清时展示在输入行上方 */}
      {clarifyPrompt && (
        <div className="border-t border-gray-100 dark:border-gray-700 bg-white dark:bg-gray-900 flex-shrink-0">
          <div className="max-w-4xl mx-auto px-6 py-2">
            <ClarifyPrompt
              question={clarifyPrompt.question}
              round={clarifyPrompt.round}
              max_rounds={clarifyPrompt.max_rounds}
              onDismiss={() => useStore.setState({ clarifyPrompt: null })}
            />
          </div>
        </div>
      )}

      {/* Input area */}
      <div className="border-t border-gray-100 dark:border-gray-700 bg-white dark:bg-gray-900 flex-shrink-0 transition-colors">
        <div className="max-w-4xl mx-auto px-6 py-3">
          {/* 工具审批：输入框上方的内联确认条，不弹窗 */}
          <ToolApprovalBar />
          <ChatInput onSend={handleChatSend} disabled={isStreaming} />
        </div>
      </div>
      </div>
      <SessionLogPanel />
    </div>
  );
}
