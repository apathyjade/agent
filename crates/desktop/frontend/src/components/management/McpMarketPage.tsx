import { useEffect } from 'react';
import { ChevronLeft, ChevronRight, Loader2, Search, Star, Store } from 'lucide-react';
import { useStore } from '../../store';
import type { McpMarketSource } from '../../types';
import { McpMarketDetail } from './McpMarketDetail';

const SOURCES: Array<{ id: McpMarketSource; label: string }> = [
  { id: 'builtin', label: '精选' },
  { id: 'smithery', label: 'Smithery' },
  { id: 'npm', label: 'npm' },
  { id: 'community', label: '社区' },
];

export function McpMarketPage() {
  const items = useStore((s) => s.mcpMarketItems);
  const query = useStore((s) => s.mcpMarketQuery);
  const source = useStore((s) => s.mcpMarketSource);
  const page = useStore((s) => s.mcpMarketPage);
  const degraded = useStore((s) => s.mcpMarketDegraded);
  const loading = useStore((s) => s.mcpMarketLoading);
  const error = useStore((s) => s.mcpMarketError);
  const detail = useStore((s) => s.mcpMarketDetail);
  const detailLoading = useStore((s) => s.mcpMarketDetailLoading);
  const searchMcpMarket = useStore((s) => s.searchMcpMarket);
  const setMcpMarketQuery = useStore((s) => s.setMcpMarketQuery);
  const openMcpMarketDetail = useStore((s) => s.openMcpMarketDetail);
  const closeMcpMarketDetail = useStore((s) => s.closeMcpMarketDetail);
  const clearMcpError = useStore((s) => s.clearMcpError);

  useEffect(() => {
    void searchMcpMarket({ page: 1 });
  }, [searchMcpMarket]);

  const handleSourceChange = (next: McpMarketSource) => {
    void searchMcpMarket({ source: next, page: 1 });
  };

  const handleSearch = () => {
    void searchMcpMarket({ page: 1 });
  };

  const handlePage = (nextPage: number) => {
    void searchMcpMarket({ page: Math.max(1, nextPage) });
  };

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-1 border-b border-gray-100 dark:border-gray-700">
        {SOURCES.map((entry) => (
          <button
            key={entry.id}
            onClick={() => handleSourceChange(entry.id)}
            className={`flex items-center gap-1.5 px-3 py-2 text-sm border-b-2 -mb-px transition-colors ${
              source === entry.id
                ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                : 'border-transparent text-gray-500 hover:text-gray-700 dark:hover:text-gray-300'
            }`}
          >
            {entry.id === 'builtin' && <Store size={14} />}
            {entry.label}
          </button>
        ))}
      </div>

      <div className="flex items-center gap-2">
        <div className="relative flex-1">
          <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-gray-400" />
          <input
            type="text"
            aria-label="搜索 MCP 市场"
            value={query}
            onChange={(event) => setMcpMarketQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') handleSearch();
            }}
            placeholder="搜索 MCP 服务..."
            className="w-full rounded-lg border border-gray-200 dark:border-gray-600 bg-white dark:bg-gray-900 pl-9 pr-3 py-2 text-xs text-gray-800 dark:text-gray-100 focus:outline-none focus:ring-2 focus:ring-purple-500"
          />
        </div>
        <button
          onClick={handleSearch}
          disabled={loading}
          className="px-4 py-2 rounded-lg bg-purple-600 hover:bg-purple-700 disabled:opacity-50 text-white text-xs font-medium transition-colors"
        >
          搜索
        </button>
      </div>

      {degraded && (
        <div
          role="status"
          className="px-3 py-2 rounded-lg border border-amber-100 dark:border-amber-800 bg-amber-50 dark:bg-amber-900/20 text-xs text-amber-600 dark:text-amber-400"
        >
          远程市场暂不可用，已降级为空列表。
        </div>
      )}

      {error && (
        <div className="p-3 rounded-lg border border-red-100 dark:border-red-800 bg-red-50 dark:bg-red-900/20 text-sm text-red-600 dark:text-red-400 flex items-center justify-between">
          <span>{error}</span>
          <button onClick={clearMcpError} className="underline text-xs ml-2">
            关闭
          </button>
        </div>
      )}

      {loading && (
        <div className="flex items-center justify-center py-6 text-gray-400">
          <Loader2 size={16} className="animate-spin mr-2" />
          <span className="text-sm">加载市场...</span>
        </div>
      )}

      {!loading && items.length === 0 && !degraded && (
        <div className="p-8 text-center text-gray-400 dark:text-gray-500">
          <Store size={30} className="mx-auto mb-2 opacity-50" />
          <p className="text-sm">没有找到匹配的 MCP 服务</p>
        </div>
      )}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
        {!loading &&
          items.map((item) => (
            <button
              key={`${item.source}-${item.id}`}
              onClick={() => void openMcpMarketDetail(item.id, item.source as McpMarketSource)}
              className="text-left p-4 rounded-xl border border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-700/50 hover:border-purple-300 dark:hover:border-purple-700 transition-colors"
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100 truncate">
                    {item.name}
                  </h4>
                  <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5 line-clamp-2">
                    {item.description}
                  </p>
                </div>
                <span className="flex-shrink-0 text-[10px] px-1.5 py-0.5 rounded-full bg-purple-100 text-purple-600 dark:bg-purple-900/40 dark:text-purple-300">
                  {item.transport === 'streamable_http' ? 'HTTP' : 'stdio'}
                </span>
              </div>
              <div className="mt-2 flex flex-wrap items-center gap-1">
                {item.tags.slice(0, 4).map((tag) => (
                  <span
                    key={tag}
                    className="text-[10px] px-1.5 py-0.5 rounded bg-gray-100 text-gray-500 dark:bg-gray-600 dark:text-gray-300"
                  >
                    {tag}
                  </span>
                ))}
                {typeof item.stars === 'number' && (
                  <span className="ml-auto inline-flex items-center gap-1 text-[10px] text-gray-400">
                    <Star size={10} /> {item.stars}
                  </span>
                )}
              </div>
              <div className="mt-2 text-[11px] text-gray-400">
                {item.tools.length} 个工具 · {item.required_env.length} 个环境变量
              </div>
            </button>
          ))}
      </div>

      {!loading && items.length > 0 && (
        <div className="flex items-center justify-between text-xs text-gray-500 dark:text-gray-400">
          <span>第 {page} 页</span>
          <div className="flex items-center gap-1">
            <button
              onClick={() => handlePage(page - 1)}
              disabled={page <= 1}
              className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 disabled:opacity-40"
              title="上一页"
            >
              <ChevronLeft size={14} />
            </button>
            <button
              onClick={() => handlePage(page + 1)}
              disabled={items.length < 20}
              className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 disabled:opacity-40"
              title="下一页"
            >
              <ChevronRight size={14} />
            </button>
          </div>
        </div>
      )}

      {detailLoading && (
        <div className="flex items-center gap-1.5 text-xs text-gray-400">
          <Loader2 size={12} className="animate-spin" /> 加载详情...
        </div>
      )}
      {detail && <McpMarketDetail item={detail} onClose={closeMcpMarketDetail} />}
    </div>
  );
}
