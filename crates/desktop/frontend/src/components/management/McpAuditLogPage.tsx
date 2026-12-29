import { useEffect, useState } from 'react';
import { ChevronLeft, ChevronRight, Download, Loader2, RefreshCw, Search, Trash2 } from 'lucide-react';
import { useStore } from '../../store';
import type { McpAuditLogFilter } from '../../types';

const PAGE_SIZE = 20;

function downloadText(filename: string, content: string, mime: string) {
  if (typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') return;
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  URL.revokeObjectURL(url);
}

export function McpAuditLogPage() {
  const logs = useStore((s) => s.mcpAuditLogs);
  const loading = useStore((s) => s.mcpAuditLoading);
  const error = useStore((s) => s.mcpAuditError);
  const fetchMcpAuditLogs = useStore((s) => s.fetchMcpAuditLogs);
  const exportMcpAuditLogs = useStore((s) => s.exportMcpAuditLogs);
  const clearMcpAuditLogs = useStore((s) => s.clearMcpAuditLogs);

  const [toolName, setToolName] = useState('');
  const [serverId, setServerId] = useState('');
  const [page, setPage] = useState(0);

  const buildFilter = (nextPage: number): McpAuditLogFilter => {
    const filter: McpAuditLogFilter = {
      limit: PAGE_SIZE,
      offset: nextPage * PAGE_SIZE,
    };
    if (toolName.trim()) filter.tool_name = toolName.trim();
    if (serverId.trim()) filter.server_id = serverId.trim();
    return filter;
  };

  useEffect(() => {
    void fetchMcpAuditLogs({ limit: PAGE_SIZE, offset: 0 });
  }, [fetchMcpAuditLogs]);

  const runQuery = (nextPage = 0) => {
    setPage(nextPage);
    void fetchMcpAuditLogs(buildFilter(nextPage));
  };

  const handleExport = async (format: 'csv' | 'json') => {
    const content = await exportMcpAuditLogs(buildFilter(0), format);
    if (content) {
      downloadText(
        `mcp-audit-logs.${format}`,
        content,
        format === 'csv' ? 'text/csv' : 'application/json',
      );
    }
  };

  return (
    <div className="max-w-4xl mx-auto space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-[180px]">
          <Search size={14} className="absolute left-2.5 top-2.5 text-gray-400" />
          <input
            type="text"
            value={toolName}
            onChange={(event) => setToolName(event.target.value)}
            placeholder="搜索工具名"
            className="w-full pl-8 pr-3 py-2 bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100"
          />
        </div>
        <input
          type="text"
          value={serverId}
          onChange={(event) => setServerId(event.target.value)}
          placeholder="服务器 ID"
          className="w-40 px-3 py-2 bg-gray-50 dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded-lg text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100"
        />
        <button
          onClick={() => runQuery(0)}
          className="px-3 py-2 bg-purple-600 hover:bg-purple-700 text-white rounded-lg text-sm"
        >
          查询
        </button>
        <button
          onClick={() => runQuery(page)}
          className="p-2 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-500"
          title="刷新"
        >
          <RefreshCw size={14} />
        </button>
        <button
          onClick={() => handleExport('csv')}
          className="flex items-center gap-1 px-3 py-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 rounded-lg text-sm text-gray-700 dark:text-gray-200"
        >
          <Download size={13} /> 导出 CSV
        </button>
        <button
          onClick={() => handleExport('json')}
          className="flex items-center gap-1 px-3 py-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 rounded-lg text-sm text-gray-700 dark:text-gray-200"
        >
          <Download size={13} /> 导出 JSON
        </button>
        <button
          onClick={() => void clearMcpAuditLogs(undefined)}
          className="flex items-center gap-1 px-3 py-2 bg-red-50 dark:bg-red-900/20 hover:bg-red-100 dark:hover:bg-red-900/40 rounded-lg text-sm text-red-600 dark:text-red-400"
        >
          <Trash2 size={13} /> 清空
        </button>
      </div>

      {error && (
        <div className="px-3 py-2 bg-red-50 dark:bg-red-900/20 border border-red-100 dark:border-red-800 rounded-lg text-xs text-red-600 dark:text-red-400">
          {error}
        </div>
      )}

      {loading && (
        <div className="flex items-center gap-2 text-xs text-gray-400 py-2">
          <Loader2 size={12} className="animate-spin" /> 加载审计日志...
        </div>
      )}

      {!loading && logs.length === 0 && (
        <div className="p-8 text-center text-gray-400 dark:text-gray-500 text-sm">
          暂无 MCP 审计记录
        </div>
      )}

      {logs.length > 0 && (
        <div className="overflow-x-auto border border-gray-100 dark:border-gray-700 rounded-xl">
          <table className="w-full text-xs">
            <thead className="bg-gray-50 dark:bg-gray-700/50 text-gray-500">
              <tr>
                <th className="text-left px-3 py-2">时间</th>
                <th className="text-left px-3 py-2">服务器</th>
                <th className="text-left px-3 py-2">工具</th>
                <th className="text-left px-3 py-2">状态</th>
                <th className="text-left px-3 py-2">耗时</th>
                <th className="text-left px-3 py-2">确认</th>
                <th className="text-left px-3 py-2">结果/错误</th>
              </tr>
            </thead>
            <tbody>
              {logs.map((log) => (
                <tr
                  key={log.id}
                  className="border-t border-gray-100 dark:border-gray-700 align-top"
                >
                  <td className="px-3 py-2 text-gray-500 whitespace-nowrap">
                    {log.created_at}
                  </td>
                  <td className="px-3 py-2 text-gray-700 dark:text-gray-300">
                    {log.server_name}
                  </td>
                  <td className="px-3 py-2 font-mono text-gray-900 dark:text-gray-100">
                    {log.tool_name}
                  </td>
                  <td className="px-3 py-2">
                    <span
                      className={
                        log.success
                          ? 'text-green-600 dark:text-green-400'
                          : 'text-red-600 dark:text-red-400'
                      }
                    >
                      {log.success ? '成功' : '失败'}
                    </span>
                  </td>
                  <td className="px-3 py-2 text-gray-600 dark:text-gray-400 whitespace-nowrap">
                    {log.duration_ms}ms
                  </td>
                  <td className="px-3 py-2 text-gray-600 dark:text-gray-400">
                    {log.user_confirmed ? '已确认' : '自动'}
                  </td>
                  <td className="px-3 py-2 text-gray-500 max-w-[260px] truncate">
                    {log.error_message || log.result_summary || ''}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <div className="flex items-center justify-end gap-2 text-xs text-gray-500">
        <button
          onClick={() => runQuery(Math.max(0, page - 1))}
          disabled={page === 0 || loading}
          className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 disabled:opacity-40"
          title="上一页"
        >
          <ChevronLeft size={14} />
        </button>
        <span>第 {page + 1} 页</span>
        <button
          onClick={() => runQuery(page + 1)}
          disabled={logs.length < PAGE_SIZE || loading}
          className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 disabled:opacity-40"
          title="下一页"
        >
          <ChevronRight size={14} />
        </button>
      </div>
    </div>
  );
}
