import { useEffect, useRef, useState } from 'react';
import {
  PlugZap,
  Plug,
  Unplug,
  Trash2,
  Plus,
  Loader2,
  RefreshCw,
  Terminal,
  RotateCw,
  AlertTriangle,
  XCircle,
  Clock,
  Pause,
  X,
  Package,
  CheckCircle2,
  ShieldAlert,
  ScrollText,
  Store,
} from 'lucide-react';
import { useStore } from '../../store';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import type {
  McpConnectionStatus,
  McpEnvValue,
  McpTemplate,
  McpTemplateEnv,
} from '../../types';
import { McpTrustDialog } from './McpTrustDialog';
import { McpAuditLogPage } from './McpAuditLogPage';
import { McpEnvEditor } from './McpEnvEditor';
import { McpMarketPage } from './McpMarketPage';

const STATUS_CONFIG: Record<
  McpConnectionStatus,
  { icon: typeof Plug; color: string; label: string }
> = {
  ready: {
    icon: CheckCircle2,
    color: 'text-green-600 bg-green-100 dark:bg-green-900/40',
    label: '运行中',
  },
  degraded: {
    icon: AlertTriangle,
    color: 'text-amber-600 bg-amber-100 dark:bg-amber-900/40',
    label: '降级',
  },
  starting: {
    icon: Loader2,
    color: 'text-blue-600 bg-blue-100 dark:bg-blue-900/40',
    label: '启动中',
  },
  waiting: { icon: Clock, color: 'text-blue-600 bg-blue-100 dark:bg-blue-900/40', label: '等待中' },
  stopping: { icon: Pause, color: 'text-gray-500 bg-gray-200 dark:bg-gray-600', label: '停止中' },
  stopped: { icon: Unplug, color: 'text-gray-500 bg-gray-200 dark:bg-gray-600', label: '已断开' },
  disabled: { icon: XCircle, color: 'text-gray-400 bg-gray-100 dark:bg-gray-700', label: '已禁用' },
  untrusted: {
    icon: ShieldAlert,
    color: 'text-amber-600 bg-amber-100 dark:bg-amber-900/40',
    label: '待信任',
  },
  error: {
    icon: AlertTriangle,
    color: 'text-red-600 bg-red-100 dark:bg-red-900/40',
    label: '错误',
  },
};

function getStatusConfig(status: McpConnectionStatus) {
  return STATUS_CONFIG[status] || STATUS_CONFIG.stopped;
}

function buildEnvEntries(
  definitions: McpTemplateEnv[],
  values: Record<string, string>,
): McpEnvValue[] {
  return definitions
    .map((definition) => ({
      key: definition.key,
      value: (values[definition.key] ?? '').trim(),
      sensitive: definition.sensitive,
    }))
    .filter((entry) => entry.value.length > 0);
}

function formatUptime(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return `${h}h ${m}m`;
}

function LogViewerModal({ serverId, serverName }: { serverId: string; serverName: string }) {
  const logEntries = useStore((s) => s.logEntries);
  const logLoading = useStore((s) => s.logLoading);
  const closeLogViewer = useStore((s) => s.closeLogViewer);
  const fetchMcpLogs = useStore((s) => s.fetchMcpLogs);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [logEntries]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm">
      <div className="bg-white dark:bg-gray-800 rounded-2xl shadow-2xl border border-gray-200 dark:border-gray-700 w-[640px] max-h-[480px] flex flex-col">
        <div className="flex items-center justify-between px-5 py-3 border-b border-gray-100 dark:border-gray-700">
          <div className="flex items-center gap-2">
            <Terminal size={16} className="text-gray-400" />
            <span className="text-sm font-medium text-gray-900 dark:text-gray-100">
              {serverName} — stderr 日志
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={() => fetchMcpLogs(serverId)}
              className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-purple-500 transition-colors"
              title="刷新"
            >
              <RefreshCw size={14} />
            </button>
            <button
              onClick={closeLogViewer}
              className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-gray-600 transition-colors"
            >
              <XCircle size={16} />
            </button>
          </div>
        </div>

        <div
          ref={scrollRef}
          className="flex-1 overflow-y-auto p-4 font-mono text-xs space-y-0.5 bg-gray-950 text-gray-300 rounded-b-2xl"
        >
          {logLoading && (
            <div className="flex items-center gap-2 text-gray-500 py-2">
              <Loader2 size={12} className="animate-spin" />
              加载中...
            </div>
          )}
          {!logLoading && logEntries.length === 0 && (
            <div className="text-gray-500 py-2 text-center">暂无日志输出</div>
          )}
          {logEntries.map((line, i) => {
            const isError =
              line.includes('[error]') || line.includes('Error') || line.includes('ERR');
            const isWarn =
              line.includes('[warn]') || line.includes('WARN') || line.includes('Warning');
            return (
              <div
                key={i}
                className={`${isError ? 'text-red-400' : isWarn ? 'text-amber-400' : 'text-gray-300'}`}
              >
                {line}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export function McpManagerPage() {
  const mcpConnections = useStore((s) => s.mcpConnections);
  const fetchMcpConnections = useStore((s) => s.fetchMcpConnections);
  const addMcpServer = useStore((s) => s.addMcpServer);
  const removeMcpServer = useStore((s) => s.removeMcpServer);
  const connectMcpServer = useStore((s) => s.connectMcpServer);
  const disconnectMcpServer = useStore((s) => s.disconnectMcpServer);
  const mcpLoading = useStore((s) => s.mcpLoading);
  const mcpError = useStore((s) => s.mcpError);
  const addMcpDialogOpen = useStore((s) => s.addMcpDialogOpen);
  const newMcpName = useStore((s) => s.newMcpName);
  const newMcpCommand = useStore((s) => s.newMcpCommand);
  const newMcpArgs = useStore((s) => s.newMcpArgs);
  const setNewMcpName = useStore((s) => s.setNewMcpName);
  const setNewMcpCommand = useStore((s) => s.setNewMcpCommand);
  const setNewMcpArgs = useStore((s) => s.setNewMcpArgs);
  const setAddMcpDialogOpen = useStore((s) => s.setAddMcpDialogOpen);
  const clearMcpError = useStore((s) => s.clearMcpError);
  const updateToolConfig = useStore((s) => s.updateToolConfig);
  const restartMcpServer = useStore((s) => s.restartMcpServer);
  const logViewerServerId = useStore((s) => s.logViewerServerId);
  const logViewerOpen = useStore((s) => s.logViewerOpen);
  const openLogViewer = useStore((s) => s.openLogViewer);
  const mcpRuntimeSuggestion = useStore((s) => s.mcpRuntimeSuggestion);
  const mcpRuntimeChecking = useStore((s) => s.mcpRuntimeChecking);
  const setCurrentView = useStore((s) => s.setCurrentView);
  const openMcpTrustDialog = useStore((s) => s.openMcpTrustDialog);
  const mcpTrustDialogServerId = useStore((s) => s.mcpTrustDialogServerId);
  const openMcpEnvEditor = useStore((s) => s.openMcpEnvEditor);
  const mcpEnvEditorServerId = useStore((s) => s.mcpEnvEditorServerId);
  const mcpTemplates = useStore((s) => s.mcpTemplates);
  const mcpTemplatesLoading = useStore((s) => s.mcpTemplatesLoading);
  const mcpParsedCommand = useStore((s) => s.mcpParsedCommand);
  const mcpParseLoading = useStore((s) => s.mcpParseLoading);
  const mcpParseError = useStore((s) => s.mcpParseError);
  const fetchMcpTemplates = useStore((s) => s.fetchMcpTemplates);
  const parseMcpCommand = useStore((s) => s.parseMcpCommand);
  const installMcpTemplate = useStore((s) => s.installMcpTemplate);
  const addMcpServerFromCommand = useStore((s) => s.addMcpServerFromCommand);
  const clearMcpParsedCommand = useStore((s) => s.clearMcpParsedCommand);

  const [expandedConnId, setExpandedConnId] = useState<string | null>(null);
  const [pollError, setPollError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<'servers' | 'market' | 'audit'>('servers');
  const [addTab, setAddTab] = useState<'templates' | 'paste' | 'manual'>('templates');
  const [selectedTemplateId, setSelectedTemplateId] = useState<string | null>(null);
  const [templateEnvValues, setTemplateEnvValues] = useState<Record<string, string>>({});
  const [pasteInput, setPasteInput] = useState('');
  const [pasteName, setPasteName] = useState('');
  const [pasteEnvValues, setPasteEnvValues] = useState<Record<string, string>>({});
  const envEditorConnection = mcpConnections.find((c) => c.id === mcpEnvEditorServerId) ?? null;
  const selectedTemplate = mcpTemplates.find((t) => t.id === selectedTemplateId) ?? null;

  useEffect(() => {
    if (addMcpDialogOpen) {
      void fetchMcpTemplates();
    }
  }, [addMcpDialogOpen, fetchMcpTemplates]);

  const handleSelectTemplate = (template: McpTemplate) => {
    setSelectedTemplateId(template.id);
    setTemplateEnvValues({});
  };

  const handleParseCommand = async () => {
    const parsed = await parseMcpCommand(pasteInput);
    if (parsed) {
      setPasteName(parsed.suggested_name);
      setPasteEnvValues({});
    }
  };

  useEffect(() => {
    const POLL_INTERVAL_MS = 5000;
    let interval: number | null = null;
    let cancelled = false;

    const reportPollError = (err: unknown) => {
      if (cancelled) return;
      setPollError(err instanceof Error ? err.message : String(err));
    };

    const poll = () => {
      if (cancelled) return;
      try {
        Promise.resolve(fetchMcpConnections()).then(() => {
          if (!cancelled) setPollError(null);
        }, reportPollError);
      } catch (err) {
        reportPollError(err);
      }
    };

    const stop = () => {
      if (interval !== null) {
        clearInterval(interval);
        interval = null;
      }
    };

    const start = () => {
      stop();
      poll();
      interval = window.setInterval(poll, POLL_INTERVAL_MS);
    };

    const handleVisibilityChange = () => {
      if (document.visibilityState === 'visible') {
        start();
      } else {
        stop();
      }
    };

    if (document.visibilityState === 'visible') {
      start();
    }
    document.addEventListener('visibilitychange', handleVisibilityChange);

    return () => {
      cancelled = true;
      stop();
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    };
  }, [fetchMcpConnections]);

  const handleViewLogs = async (id: string) => {
    await openLogViewer(id);
  };

  return (
    <ManagerPageLayout
      icon={<PlugZap size={20} className="text-white" />}
      title="MCP 连接管理"
      subtitle={`共 ${mcpConnections.length} 个服务器`}
      headerActions={
        <button
          onClick={() => setAddMcpDialogOpen(true)}
          className="flex items-center gap-1.5 px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 text-white rounded-lg text-sm transition-all shadow-sm hover:shadow-md font-medium"
        >
          <Plus size={15} />
          添加 Server
        </button>
      }
    >
      <div className="max-w-3xl mx-auto space-y-3">
        <div className="flex items-center gap-1 border-b border-gray-100 dark:border-gray-700">
          <button
            onClick={() => setActiveTab('servers')}
            className={`flex items-center gap-1.5 px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
              activeTab === 'servers'
                ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
            }`}
          >
            <PlugZap size={14} /> 服务器
          </button>
          <button
            onClick={() => setActiveTab('market')}
            className={`flex items-center gap-1.5 px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
              activeTab === 'market'
                ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
            }`}
          >
            <Store size={14} /> 市场
          </button>
          <button
            onClick={() => setActiveTab('audit')}
            className={`flex items-center gap-1.5 px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
              activeTab === 'audit'
                ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
            }`}
          >
            <ScrollText size={14} /> 审计日志
          </button>
        </div>

        {activeTab === 'market' && <McpMarketPage />}

        {activeTab === 'audit' && <McpAuditLogPage />}

        {activeTab === 'servers' && mcpConnections.length === 0 && !mcpLoading && (
          <div className="p-8 text-center text-gray-400 dark:text-gray-500">
            <PlugZap size={32} className="mx-auto mb-2 opacity-50" />
            <p className="text-sm">暂无 MCP Server 连接</p>
            <p className="text-xs mt-1">
              添加一个 MCP Server 后，其工具将自动出现在 Agent 的工具列表中
            </p>
          </div>
        )}

        {activeTab === 'servers' && mcpConnections.map((conn) => {
          const statusCfg = getStatusConfig(conn.status);
          const StatusIcon = statusCfg.icon;

          return (
            <div
              key={conn.id}
              className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700"
            >
              <div className="flex items-center gap-4">
                <div
                  className={`w-9 h-9 rounded-lg flex items-center justify-center flex-shrink-0 ${statusCfg.color}`}
                >
                  {conn.status === 'starting' || conn.status === 'waiting' ? (
                    <Loader2 size={18} className="animate-spin" />
                  ) : (
                    <StatusIcon size={18} />
                  )}
                </div>

                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2">
                    <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100 truncate">
                      {conn.name}
                    </h4>
                    <span
                      className={`text-xs px-1.5 py-0.5 rounded-full ${
                        conn.status === 'ready'
                          ? 'bg-green-100 text-green-600 dark:bg-green-900/40 dark:text-green-400'
                          : conn.status === 'degraded'
                            ? 'bg-amber-100 text-amber-600 dark:bg-amber-900/40 dark:text-amber-400'
                            : conn.status === 'error'
                              ? 'bg-red-100 text-red-600 dark:bg-red-900/40 dark:text-red-400'
                              : conn.status === 'starting' || conn.status === 'waiting'
                                ? 'bg-blue-100 text-blue-600 dark:bg-blue-900/40 dark:text-blue-400'
                                : 'bg-gray-200 text-gray-500 dark:bg-gray-600 dark:text-gray-400'
                      }`}
                    >
                      {statusCfg.label}
                      {conn.status === 'ready' ? ` · ${conn.tool_count} 工具` : ''}
                    </span>
                  </div>

                  {conn.status_detail && (
                    <p className="text-xs text-red-500 dark:text-red-400 mt-1 truncate max-w-md">
                      {conn.status_detail}
                    </p>
                  )}

                  <div className="flex items-center gap-1 mt-1">
                    <button
                      onClick={() => setExpandedConnId(expandedConnId === conn.id ? null : conn.id)}
                      className="text-xs text-purple-500 hover:text-purple-600"
                    >
                      {expandedConnId === conn.id ? '收起' : `工具 (${conn.tools?.length || 0} 个)`}
                    </button>
                    <span className="text-gray-300 dark:text-gray-600">·</span>
                    <button
                      onClick={() => handleViewLogs(conn.id)}
                      className="text-xs text-purple-500 hover:text-purple-600"
                    >
                      日志
                    </button>
                    <span className="text-gray-300 dark:text-gray-600">·</span>
                    <button
                      onClick={() => openMcpEnvEditor(conn.id)}
                      className="text-xs text-purple-500 hover:text-purple-600"
                    >
                      环境变量
                    </button>
                    {conn.status === 'untrusted' && (
                      <>
                        <span className="text-gray-300 dark:text-gray-600">·</span>
                        <button
                          onClick={() => void openMcpTrustDialog(conn.id)}
                          className="text-xs text-amber-600 dark:text-amber-400 hover:text-amber-700 font-medium"
                        >
                          查看并信任
                        </button>
                      </>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-1 flex-shrink-0">
                  {conn.status === 'untrusted' ? null : conn.status === 'ready' || conn.status === 'degraded' ? (
                    <>
                      <button
                        onClick={() => restartMcpServer(conn.id)}
                        className="p-1.5 rounded-lg hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-400 hover:text-blue-500 transition-colors"
                        title="重启"
                      >
                        <RotateCw size={14} />
                      </button>
                      <button
                        onClick={() => disconnectMcpServer(conn.id)}
                        className="p-1.5 rounded-lg hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-400 hover:text-red-500 transition-colors"
                        title="断开"
                      >
                        <Unplug size={14} />
                      </button>
                    </>
                  ) : conn.status === 'starting' || conn.status === 'waiting' ? (
                    <span className="text-xs text-gray-400 px-2">连接中...</span>
                  ) : (
                    <button
                      onClick={() => connectMcpServer(conn.id)}
                      className="p-1.5 rounded-lg hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-400 hover:text-green-500 transition-colors"
                      title="连接"
                    >
                      <Plug size={14} />
                    </button>
                  )}
                  <button
                    onClick={() => removeMcpServer(conn.id)}
                    className="p-1.5 rounded-lg hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-400 hover:text-red-500 transition-colors"
                    title="移除"
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </div>

              {(conn.status === 'ready' || conn.status === 'degraded') && (
                <div className="mt-2 pt-2 border-t border-gray-100 dark:border-gray-600">
                  <div className="flex gap-4 text-[10px] text-gray-400">
                    <span className="flex items-center gap-1">
                      <Clock size={10} /> {formatUptime(conn.stats.uptime_seconds)}
                    </span>
                    <span>调用 {conn.stats.total_calls} 次</span>
                    <span className={conn.stats.error_count > 0 ? 'text-red-400' : ''}>
                      错误 {conn.stats.error_count} 次
                    </span>
                    <span>延迟 {conn.stats.avg_latency_ms?.toFixed(0)}ms</span>
                  </div>
                </div>
              )}

              {expandedConnId === conn.id && conn.tools?.length > 0 && (
                <div className="mt-3 pt-3 border-t border-gray-100 dark:border-gray-600 space-y-1">
                  {conn.tools.map((tool) => (
                    <div
                      key={tool.name}
                      className="flex items-center gap-2 px-2 py-1.5 rounded bg-gray-100/50 dark:bg-gray-700/50 text-xs"
                    >
                      <span className="flex-1 truncate text-gray-700 dark:text-gray-300">
                        {tool.name}
                      </span>
                      <label className="relative inline-flex items-center cursor-pointer">
                        <input
                          type="checkbox"
                          checked={tool.enabled}
                          onChange={() => {
                            updateToolConfig(conn.id, tool.name, !tool.enabled, tool.confirmation);
                          }}
                          className="sr-only peer"
                        />
                        <div className="w-8 h-4 bg-gray-300 peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full after:content-[''] after:absolute after:top-[0.5px] after:left-[0.5px] after:bg-white after:rounded-full after:h-3 after:w-3 after:transition-all peer-checked:bg-purple-600"></div>
                      </label>
                      <span
                        className={`text-[10px] px-1 py-0.5 rounded ${
                          tool.confirmation === 'auto_allow'
                            ? 'bg-green-100 text-green-600'
                            : 'bg-amber-100 text-amber-600'
                        }`}
                      >
                        {tool.confirmation === 'auto_allow' ? '自动' : '确认'}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}

        {mcpLoading && (
          <div className="flex items-center justify-center py-4 text-gray-400">
            <Loader2 size={16} className="animate-spin mr-2" />
            <span className="text-sm">处理中...</span>
          </div>
        )}

        {pollError && (
          <div
            role="status"
            className="px-3 py-2 bg-amber-50 dark:bg-amber-900/20 border border-amber-100 dark:border-amber-800 rounded-lg text-xs text-amber-600 dark:text-amber-400"
          >
            自动刷新失败：{pollError}
          </div>
        )}

        {mcpError && (
          <div className="p-3 bg-red-50 dark:bg-red-900/20 border border-red-100 dark:border-red-800 rounded-lg text-sm text-red-600 dark:text-red-400 flex items-center justify-between">
            <span>{mcpError}</span>
            <button onClick={clearMcpError} className="underline text-xs ml-2">
              关闭
            </button>
          </div>
        )}
      </div>

      {logViewerOpen && logViewerServerId && (
        <LogViewerModal
          serverId={logViewerServerId}
          serverName={mcpConnections.find((c) => c.id === logViewerServerId)?.name || ''}
        />
      )}

      {mcpTrustDialogServerId && <McpTrustDialog serverId={mcpTrustDialogServerId} />}

      {envEditorConnection && <McpEnvEditor connection={envEditorConnection} />}

      {addMcpDialogOpen && (
        <div className="fixed inset-0 bg-black/40 backdrop-blur-sm flex items-center justify-center z-50">
          <div className="bg-white dark:bg-gray-800 rounded-2xl w-[480px] shadow-2xl animate-in fade-in zoom-in-95 duration-200">
            <div className="flex items-center justify-between p-5 border-b border-gray-100 dark:border-gray-700">
              <div className="flex items-center gap-2">
                <div className="w-8 h-8 rounded-lg bg-purple-100 dark:bg-purple-900/40 flex items-center justify-center">
                  <Package size={16} className="text-purple-600 dark:text-purple-400" />
                </div>
                <h2 className="text-lg font-semibold text-gray-900 dark:text-gray-100">
                  添加 MCP Server
                </h2>
              </div>
              <button
                onClick={() => setAddMcpDialogOpen(false)}
                className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 transition-colors text-gray-400 hover:text-gray-600 dark:hover:text-gray-300"
              >
                <X size={18} />
              </button>
            </div>

            <div className="px-5 pt-4">
              <div className="flex items-center gap-1 border-b border-gray-100 dark:border-gray-700">
                <button
                  onClick={() => setAddTab('templates')}
                  className={`px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
                    addTab === 'templates'
                      ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                      : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
                  }`}
                >
                  从模板添加
                </button>
                <button
                  onClick={() => setAddTab('paste')}
                  className={`px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
                    addTab === 'paste'
                      ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                      : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
                  }`}
                >
                  粘贴命令
                </button>
                <button
                  onClick={() => setAddTab('manual')}
                  className={`px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
                    addTab === 'manual'
                      ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                      : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
                  }`}
                >
                  手动配置
                </button>
              </div>
            </div>

            <div className="p-5 space-y-4 max-h-[70vh] overflow-y-auto">
              {addTab === 'templates' && (
                <div className="space-y-3">
                  {mcpTemplatesLoading && (
                    <div className="flex items-center gap-1.5 text-xs text-gray-400 py-2">
                      <Loader2 size={12} className="animate-spin" />
                      加载模板...
                    </div>
                  )}
                  {!mcpTemplatesLoading && mcpTemplates.length === 0 && (
                    <div className="text-xs text-gray-400 py-2 text-center">暂无内置模板</div>
                  )}
                  {mcpTemplates.map((template) => (
                    <div
                      key={template.id}
                      className="p-3 rounded-xl border border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-700/50 space-y-2"
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                            {template.name}
                          </h4>
                          <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
                            {template.description}
                          </p>
                        </div>
                        <button
                          onClick={() => handleSelectTemplate(template)}
                          className="flex-shrink-0 px-2.5 py-1.5 rounded-lg bg-purple-600 hover:bg-purple-700 text-white text-xs font-medium transition-colors"
                        >
                          使用模板
                        </button>
                      </div>
                      {template.tools.length > 0 && (
                        <div className="flex flex-wrap gap-1">
                          {template.tools.map((tool) => (
                            <span
                              key={tool.name}
                              title={tool.description}
                              className={`text-[10px] px-1.5 py-0.5 rounded ${
                                tool.risk === 'high'
                                  ? 'bg-red-100 text-red-600 dark:bg-red-900/40 dark:text-red-400'
                                  : tool.risk === 'warning'
                                    ? 'bg-amber-100 text-amber-600 dark:bg-amber-900/40 dark:text-amber-400'
                                    : 'bg-green-100 text-green-600 dark:bg-green-900/40 dark:text-green-400'
                              }`}
                            >
                              {tool.name}
                            </span>
                          ))}
                        </div>
                      )}
                      {template.required_env.length > 0 && (
                        <div className="text-[11px] text-gray-500 dark:text-gray-400">
                          需要环境变量：{template.required_env.map((env) => env.key).join('、')}
                        </div>
                      )}
                      {selectedTemplate?.id === template.id && (
                        <div className="pt-2 border-t border-gray-200 dark:border-gray-600 space-y-2">
                          {selectedTemplate.required_env.map((env) => (
                            <div key={env.key}>
                              <label
                                htmlFor={`template-env-${env.key}`}
                                className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1 block"
                              >
                                {env.key}
                                {env.description ? ` — ${env.description}` : ''}
                              </label>
                              <input
                                id={`template-env-${env.key}`}
                                aria-label={`输入 ${env.key}`}
                                type={env.sensitive ? 'password' : 'text'}
                                value={templateEnvValues[env.key] ?? ''}
                                onChange={(e) =>
                                  setTemplateEnvValues((prev) => ({
                                    ...prev,
                                    [env.key]: e.target.value,
                                  }))
                                }
                                placeholder={env.description || env.key}
                                className="w-full bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-xs focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                              />
                            </div>
                          ))}
                          <button
                            onClick={() =>
                              void installMcpTemplate(
                                selectedTemplate.id,
                                selectedTemplate.name,
                                buildEnvEntries(selectedTemplate.required_env, templateEnvValues),
                              )
                            }
                            disabled={mcpLoading}
                            className="w-full flex items-center justify-center gap-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2 rounded-lg text-sm transition-all font-medium"
                          >
                            {mcpLoading ? (
                              <>
                                <Loader2 size={14} className="animate-spin" /> 安装中...
                              </>
                            ) : (
                              <>
                                <PlugZap size={14} /> 安装模板
                              </>
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}

              {addTab === 'paste' && (
                <div className="space-y-3">
                  <div>
                    <label
                      htmlFor="mcp-paste-command"
                      className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1.5 block"
                    >
                      粘贴启动命令
                    </label>
                    <textarea
                      id="mcp-paste-command"
                      value={pasteInput}
                      onChange={(e) => {
                        setPasteInput(e.target.value);
                        clearMcpParsedCommand();
                      }}
                      rows={3}
                      placeholder="粘贴 MCP 启动命令，例如 npx -y @anthropic/mcp-server-slack"
                      className="w-full bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-xs font-mono focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                    />
                  </div>
                  <button
                    onClick={() => void handleParseCommand()}
                    disabled={!pasteInput.trim() || mcpParseLoading}
                    className="w-full flex items-center justify-center gap-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 disabled:opacity-50 text-gray-700 dark:text-gray-300 px-4 py-2 rounded-lg text-sm transition-colors font-medium"
                  >
                    {mcpParseLoading ? (
                      <>
                        <Loader2 size={14} className="animate-spin" /> 解析中...
                      </>
                    ) : (
                      '解析命令'
                    )}
                  </button>
                  {mcpParseError && (
                    <div className="p-2.5 bg-red-50 dark:bg-red-900/30 border border-red-200 dark:border-red-800 rounded-lg text-xs text-red-700 dark:text-red-400">
                      {mcpParseError}
                    </div>
                  )}
                  {mcpParsedCommand && (
                    <div className="p-3 rounded-xl border border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-700/50 space-y-3">
                      <div>
                        <div className="text-sm font-medium text-gray-900 dark:text-gray-100">
                          {mcpParsedCommand.suggested_name}
                        </div>
                        <div className="text-xs font-mono text-gray-500 dark:text-gray-400 mt-0.5 break-all">
                          {mcpParsedCommand.command} {mcpParsedCommand.args.join(' ')}
                        </div>
                        {mcpParsedCommand.template_id && (
                          <div className="text-[11px] text-purple-600 dark:text-purple-400 mt-1">
                            已匹配模板：{mcpParsedCommand.template_id}
                          </div>
                        )}
                      </div>
                      <div>
                        <label
                          htmlFor="mcp-paste-name"
                          className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1 block"
                        >
                          名称
                        </label>
                        <input
                          id="mcp-paste-name"
                          type="text"
                          value={pasteName}
                          onChange={(e) => setPasteName(e.target.value)}
                          className="w-full bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-xs focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100"
                        />
                      </div>
                      {mcpParsedCommand.required_env.map((env) => (
                        <div key={env.key}>
                          <label
                            htmlFor={`paste-env-${env.key}`}
                            className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1 block"
                          >
                            {env.key}
                            {env.description ? ` — ${env.description}` : ''}
                          </label>
                          <input
                            id={`paste-env-${env.key}`}
                            aria-label={`输入 ${env.key}`}
                            type={env.sensitive ? 'password' : 'text'}
                            value={pasteEnvValues[env.key] ?? ''}
                            onChange={(e) =>
                              setPasteEnvValues((prev) => ({
                                ...prev,
                                [env.key]: e.target.value,
                              }))
                            }
                            placeholder={env.description || env.key}
                            className="w-full bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-xs focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                          />
                        </div>
                      ))}
                      <button
                        onClick={() =>
                          void addMcpServerFromCommand(
                            pasteInput.trim(),
                            pasteName.trim() || mcpParsedCommand.suggested_name,
                            buildEnvEntries(mcpParsedCommand.required_env, pasteEnvValues),
                          )
                        }
                        disabled={mcpLoading}
                        className="w-full flex items-center justify-center gap-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2 rounded-lg text-sm transition-all font-medium"
                      >
                        {mcpLoading ? (
                          <>
                            <Loader2 size={14} className="animate-spin" /> 安装中...
                          </>
                        ) : (
                          <>
                            <PlugZap size={14} /> 安装命令
                          </>
                        )}
                      </button>
                    </div>
                  )}
                </div>
              )}

              {addTab === 'manual' && (
                <>
                  <div>
                    <label className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1.5 block">
                      名称
                    </label>
                    <input
                      type="text"
                      value={newMcpName}
                      onChange={(e) => setNewMcpName(e.target.value)}
                      placeholder="给这个 MCP Server 起个名字"
                      className="w-full bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                    />
                  </div>
                  <div>
                    <label className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1.5 block">
                      命令
                    </label>
                    <input
                      type="text"
                      value={newMcpCommand}
                      onChange={(e) => setNewMcpCommand(e.target.value)}
                      placeholder="如: npx, python, node"
                      className="w-full bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                    />
                  </div>
                  <div>
                    <label className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1.5 block">
                      参数
                    </label>
                    <input
                      type="text"
                      value={newMcpArgs}
                      onChange={(e) => setNewMcpArgs(e.target.value)}
                      placeholder="如: -y @anthropic/mcp-server-filesystem"
                      className="w-full bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-500"
                    />
                  </div>

                  {newMcpCommand.trim() && (
                    <>
                      {mcpRuntimeChecking ? (
                        <div className="flex items-center gap-1.5 text-xs text-gray-400">
                          <Loader2 size={12} className="animate-spin" />
                          检测运行时环境...
                        </div>
                      ) : mcpRuntimeSuggestion?.runtime_type ? (
                        <div
                          className={`flex items-center gap-1.5 text-xs px-2 py-1.5 rounded-lg ${
                            mcpRuntimeSuggestion.available
                              ? 'bg-green-50 dark:bg-green-900/20 text-green-600 dark:text-green-400'
                              : 'bg-amber-50 dark:bg-amber-900/20 text-amber-600 dark:text-amber-400'
                          }`}
                        >
                          {mcpRuntimeSuggestion.available ? (
                            <CheckCircle2 size={12} />
                          ) : (
                            <AlertTriangle size={12} />
                          )}
                          <span>
                            {mcpRuntimeSuggestion.display_name}
                            {mcpRuntimeSuggestion.available
                              ? ` ${mcpRuntimeSuggestion.version || ''} — 可用`
                              : ' — 未安装'}
                          </span>
                          {!mcpRuntimeSuggestion.available && (
                            <button
                              onClick={() => setCurrentView('runtime-manager')}
                              className="underline ml-1 hover:text-purple-600"
                            >
                              去安装
                            </button>
                          )}
                        </div>
                      ) : null}
                    </>
                  )}

                  <div className="flex gap-2 pt-2">
                    <button
                      onClick={addMcpServer}
                      disabled={!newMcpName.trim() || !newMcpCommand.trim() || mcpLoading}
                      className="flex-1 flex items-center justify-center gap-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2.5 rounded-lg text-sm transition-all font-medium"
                    >
                      {mcpLoading ? (
                        <>
                          <Loader2 size={14} className="animate-spin" /> 连接中...
                        </>
                      ) : (
                        <>
                          <PlugZap size={14} /> 连接
                        </>
                      )}
                    </button>
                    <button
                      onClick={() => setAddMcpDialogOpen(false)}
                      className="px-4 py-2.5 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-700 dark:text-gray-300 rounded-lg text-sm transition-colors"
                    >
                      取消
                    </button>
                  </div>
                </>
              )}

              {mcpError && (
                <div className="p-3 bg-red-50 dark:bg-red-900/30 border border-red-200 dark:border-red-800 rounded-lg text-sm text-red-700 dark:text-red-400 flex items-start gap-2">
                  <AlertTriangle size={14} className="flex-shrink-0 mt-0.5" />
                  <span>{mcpError}</span>
                </div>
              )}

              {addTab !== 'manual' && (
                <div className="flex gap-2">
                  <button
                    onClick={() => setAddMcpDialogOpen(false)}
                    className="flex-1 px-4 py-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-700 dark:text-gray-300 rounded-lg text-sm transition-colors"
                  >
                    关闭
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </ManagerPageLayout>
  );
}
