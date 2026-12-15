import { useEffect, useRef } from 'react';
import { Minus, Square, X } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import { Col, Row } from '@jelper/component';
import { ModuleBar } from './components/common/ModuleBar';
import { Sidebar } from './components/common/Sidebar';
import { ChatArea } from './components/session/ChatArea';
import { WelcomePage } from './components/common/WelcomePage';
import { ProjectDetailPanel } from './components/management/ProjectDetailPanel';
import { SkillManagerPage } from './components/management/SkillManagerPage';
import { McpManagerPage } from './components/management/McpManagerPage';
import { ToolManagerPage } from './components/management/ToolManagerPage';
import { AgentsPanel } from './components/management/AgentsPanel';
import { MemoryManagerPage } from './components/management/MemoryManagerPage';
import { PersonaManagerPage } from './components/management/PersonaManagerPage';
import { IntentManagerPage } from './components/management/IntentManagerPage';
import { RuntimeManagerPage } from './components/management/RuntimeManagerPage';
import { SettingsPage } from './components/settings/SettingsPage';
import { WorkflowManagerPage } from './components/management/WorkflowManagerPage';
import { ToastContainer } from './components/common/Toast';
import { useStore } from './store';
import { setWindowPosition } from './api/tauri';
import type { PlanProgressEvent, ExecutionLogEntry, TaskMode, TaskState } from './types';
import type { LlmTraceEvent, SessionLogEvent, SessionLogDoneEvent } from './api/session';
import type { IntentResolvedEvent } from './api/intent';
import './styles/global.css';

function App() {
  const fetchSessions = useStore((state) => state.fetchSessions);
  const fetchTools = useStore((state) => state.fetchTools);
  const fetchModels = useStore((state) => state.fetchModels);
  const darkMode = useStore((state) => state.darkMode);
  const currentSession = useStore((state) => state.currentSession);
  const currentView = useStore((state) => state.currentView);
  const activeProjectId = useStore((state) => state.activeProjectId);
  const sidebarOpen = useStore((state) => state.sidebarOpen);

  let appWindow: ReturnType<typeof getCurrentWindow> | null = null;
  try {
    appWindow = getCurrentWindow();
  } catch {
    // Not running in Tauri (e.g. browser dev)
  }
  const isDragging = useRef(false);
  const dragStart = useRef({ x: 0, y: 0, winX: 0, winY: 0 });
  const rafId = useRef(0);

  useEffect(() => {
    if (!appWindow) return;
    const handleMouseMove = (e: MouseEvent) => {
      if (!isDragging.current) return;
      cancelAnimationFrame(rafId.current);
      rafId.current = requestAnimationFrame(() => {
        const dx = e.screenX - dragStart.current.x;
        const dy = e.screenY - dragStart.current.y;
        setWindowPosition(dragStart.current.winX + dx, dragStart.current.winY + dy);
      });
    };
    const handleMouseUp = () => {
      isDragging.current = false;
      cancelAnimationFrame(rafId.current);
    };
    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);
    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
      cancelAnimationFrame(rafId.current);
    };
  }, [appWindow]);

  const handleTopbarMouseDown = async (e: React.MouseEvent) => {
    if (!appWindow) return;
    if ((e.target as HTMLElement).closest('[data-window-control]')) return;
    try {
      const pos = await appWindow.outerPosition();
      dragStart.current = { x: e.screenX, y: e.screenY, winX: pos.x, winY: pos.y };
      isDragging.current = true;
    } catch {
      // Not in Tauri
    }
  };

  useEffect(() => {
    fetchSessions();
    fetchTools();
    fetchModels();
  }, [fetchSessions, fetchTools, fetchModels]);

  // Init dark mode on mount
  useEffect(() => {
    if (darkMode) {
      document.documentElement.classList.add('dark');
    } else {
      document.documentElement.classList.remove('dark');
    }
  }, []);

  // Listen for plan_progress events from Tauri
  useEffect(() => {
    const unlisten = listen<PlanProgressEvent>('plan_progress', (event) => {
      const payload = event.payload;
      const store = useStore.getState();

      switch (payload.event_type) {
        case 'step_completed':
        case 'step_failed':
        case 'step_started':
          store.setPlanProgress(payload);
          break;
        case 'plan_completed':
          store.setExecutionStatus({ type: 'completed', finished_at: new Date().toISOString() });
          store.setPlanProgress(payload);
          break;
        case 'plan_failed':
          store.setExecutionStatus({
            type: 'failed',
            step_index: payload.step_index ?? 0,
            error: payload.error ?? 'Unknown error',
          });
          store.setPlanProgress(payload);
          break;
        case 'cancelled':
          store.setExecutionStatus({ type: 'idle' });
          store.setActivePlan(null);
          store.setPlanProgress(null);
          break;
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 子代理报告：只在报告所属会话就是当前会话时刷新消息，避免串进别的聊天流。
  useEffect(() => {
    const unlisten = listen<{ session_id: string; child_session_id?: string; content: string }>(
      'subagent_report',
      (event) => {
        const store = useStore.getState();
        if (event.payload.session_id !== store.currentSession?.id) {
          void store.fetchSessions();
          return;
        }
        void store.refreshMessages();
        void store.fetchChildSessions();
        if (event.payload.child_session_id) {
          void store.fetchChildMessages(event.payload.child_session_id);
        }
      },
    );
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Listen for execution_log events
  useEffect(() => {
    const unlisten = listen<ExecutionLogEntry>('execution_log', (event) => {
      useStore.getState().addExecutionLog(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 会话日志：实时条目按当前会话过滤后追加
  useEffect(() => {
    const unlisten = listen<SessionLogEvent>('session_log', (event) => {
      useStore.getState().appendLiveLog(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 会话日志：回合结束收起实时区，面板打开时刷新历史列表
  useEffect(() => {
    const unlisten = listen<SessionLogDoneEvent>('session_log_done', (event) => {
      const store = useStore.getState();
      if (event.payload.session_id !== store.currentSession?.id) return;
      store.clearLiveLog();
      if (store.sessionLogOpen) {
        void store.fetchSessionLogs();
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // LLM 调用事件只携带摘要；原文由面板在展开时按需请求。
  useEffect(() => {
    const unlisten = listen<LlmTraceEvent>('llm_trace', (event) => {
      useStore.getState().appendLlmTrace(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Listen for intent_resolved events and attach them to the current turn
  useEffect(() => {
    const unlisten = listen<IntentResolvedEvent>('intent_resolved', (event) => {
      const store = useStore.getState();
      if (event.payload.session_id === store.currentSession?.id) {
        store.setCurrentTurnIntent(event.payload);
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // 任务清单 / DAG 推送：只接受当前会话的状态，避免串台。
  useEffect(() => {
    const unlisten = listen<{ session_id: string; mode: TaskMode; task: TaskState }>(
      'task_state_updated',
      (event) => {
        const store = useStore.getState();
        if (event.payload.session_id === store.currentSession?.id) {
          store.setTaskState(event.payload.task);
        }
      },
    );
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const renderMainContent = () => {
    if (currentView === 'skill-manager') {
      return <SkillManagerPage />;
    }
    if (currentView === 'mcp-manager') {
      return <McpManagerPage />;
    }
    if (currentView === 'tool-manager') {
      return <ToolManagerPage />;
    }
    if (currentView === 'agents-manager') {
      return <AgentsPanel />;
    }
    if (currentView === 'memory-manager') {
      return <MemoryManagerPage />;
    }
    if (currentView === 'persona-manager') {
      return <PersonaManagerPage />;
    }
    if (currentView === 'intent-manager') {
      return <IntentManagerPage />;
    }
    if (currentView === 'runtime-manager') {
      return <RuntimeManagerPage />;
    }
    if (currentView === 'settings') {
      return <SettingsPage />;
    }
    if (currentView === 'workflows') {
      return <WorkflowManagerPage />;
    }
    const main = currentSession ? <ChatArea /> : <WelcomePage />;
    if (!activeProjectId) return main;
    return (
      <div className="flex h-full">
        <div className="flex-1 min-w-0 h-full">{main}</div>
        <ProjectDetailPanel />
      </div>
    );
  };

  return (
    <Col>
      {/* Top Bar — always visible, draggable for frameless window */}
      <Col.Item $fixed>
        <div
          onMouseDown={handleTopbarMouseDown}
          className="h-11 bg-white dark:bg-gray-800 border-b border-gray-200 dark:border-gray-700 flex items-center gap-3 px-4 select-none"
        >
          <div className="w-6 h-6 rounded-lg bg-gradient-to-br from-purple-500 to-indigo-500 flex items-center justify-center flex-shrink-0 shadow-sm">
            <span className="text-white text-[9px] font-bold">A</span>
          </div>
          <span className="text-sm font-semibold text-gray-800 dark:text-gray-200">Agent</span>
          <div className="flex-1" />
          <span className="text-[11px] text-gray-400 dark:text-gray-500">
            {currentView === 'skill-manager'
              ? '技能管理'
              : currentView === 'mcp-manager'
                ? 'MCP 连接'
                : currentView === 'agents-manager'
                ? 'Agent 管理'
                : currentView === 'tool-manager'
                  ? '工具管理'
                  : currentView === 'memory-manager'
                    ? '记忆系统'
                    : currentView === 'persona-manager'
                      ? '虚拟人管理'
                      : currentView === 'intent-manager'
                        ? '意图管理'
                        : currentView === 'runtime-manager'
                          ? '运行时管理'
                          : currentView === 'settings'
                            ? '系统设置'
                            : currentView === 'workflows'
                              ? '工作流'
                              : ''}
          </span>
          {/* Window controls */}
          <div data-window-control className="flex items-center h-full -mr-2">
            <button
              onClick={() => appWindow?.minimize()}
              className="w-11 h-full flex items-center justify-center text-gray-400 dark:text-gray-500 hover:text-gray-600 dark:hover:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-700 transition-colors"
            >
              <Minus size={14} />
            </button>
            <button
              onClick={() => appWindow?.toggleMaximize()}
              className="w-11 h-full flex items-center justify-center text-gray-400 dark:text-gray-500 hover:text-gray-600 dark:hover:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-700 transition-colors"
            >
              <Square size={12} />
            </button>
            <button
              onClick={() => appWindow?.close()}
              className="w-11 h-full flex items-center justify-center text-gray-400 dark:text-gray-500 hover:text-white hover:bg-red-500 transition-colors"
            >
              <X size={16} />
            </button>
          </div>
        </div>
      </Col.Item>

      {/* Main Row — Col.RowItem is both a Col item and a Row container (no extra <Row>) */}
      <Col.RowItem $scale={1}>
        <Row.Item $fixed>
          <ModuleBar />
        </Row.Item>

        {currentView === 'chat' && sidebarOpen && (
          <Row.Item $width={256} $fixed>
            <Sidebar />
          </Row.Item>
        )}

        <Row.Item $scale={1}>{renderMainContent()}</Row.Item>
      </Col.RowItem>

      <ToastContainer />
    </Col>
  );
}

export default App;
