import { useEffect, useMemo, useState } from 'react';
import { Wrench, Loader2, Search, RotateCcw, AlertTriangle, Lock } from 'lucide-react';
import { useStore } from '../../store';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import { ShellProcessPanel } from './ShellProcessPanel';
import { listTools, toggleTool, resetTools } from '../../api/config';
import type { ToolInfo } from '../../types';

// ── 分类配置 ──

const CATEGORY_ORDER = ['file', 'exec', 'net', 'time', 'mcp', 'other'];

const CATEGORY_LABELS: Record<string, string> = {
  file: '文件',
  exec: '执行',
  net: '网络',
  time: '时间',
  mcp: '外部',
  other: '其他',
};

function normalizeCategory(category: string): string {
  return CATEGORY_ORDER.includes(category) ? category : 'other';
}

// ── 徽标 ──

interface BadgeConfig {
  label: string;
  className: string;
}

function getBadges(tool: ToolInfo): BadgeConfig[] {
  const badges: BadgeConfig[] = [];
  if (tool.read_only) {
    badges.push({
      label: '只读',
      className: 'bg-green-100 text-green-600 dark:bg-green-900/40 dark:text-green-400',
    });
  }
  if (tool.destructive) {
    badges.push({
      label: '需确认',
      className: 'bg-amber-100 text-amber-600 dark:bg-amber-900/40 dark:text-amber-400',
    });
  }
  if (tool.open_world) {
    badges.push({
      label: '联网',
      className: 'bg-blue-100 text-blue-600 dark:bg-blue-900/40 dark:text-blue-400',
    });
  }
  if (tool.source !== 'builtin') {
    badges.push({
      label: tool.source,
      className: 'bg-purple-100 text-purple-600 dark:bg-purple-900/40 dark:text-purple-400',
    });
  }
  return badges;
}

// ── 主页面 ──

export function ToolManagerPage() {
  const { addToast, setCurrentView } = useStore();
  const [tools, setTools] = useState<ToolInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [pending, setPending] = useState<string | null>(null);
  const [resetting, setResetting] = useState(false);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      setLoading(true);
      try {
        const next = await listTools();
        if (!cancelled) {
          setTools(next);
          setError(null);
        }
      } catch (e) {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : String(e));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const enabledCount = tools.filter((t) => t.enabled).length;

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return tools;
    return tools.filter(
      (t) => t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q),
    );
  }, [tools, query]);

  const groups = useMemo(() => {
    return CATEGORY_ORDER.map((category) => ({
      category,
      label: CATEGORY_LABELS[category],
      tools: filtered.filter((t) => normalizeCategory(t.category) === category),
    })).filter((group) => group.tools.length > 0);
  }, [filtered]);

  const handleToggle = async (tool: ToolInfo, checked: boolean) => {
    const previous = tool.enabled;
    setPending(tool.name);
    setTools((prev) => prev.map((t) => (t.name === tool.name ? { ...t, enabled: checked } : t)));
    try {
      await toggleTool(tool.name, checked);
      setError(null);
    } catch (e) {
      setTools((prev) => prev.map((t) => (t.name === tool.name ? { ...t, enabled: previous } : t)));
      addToast('error', e instanceof Error ? e.message : `切换 ${tool.name} 失败`);
    } finally {
      setPending(null);
    }
  };

  const handleReset = async () => {
    if (!window.confirm('恢复所有工具为默认启用状态？')) return;
    setResetting(true);
    try {
      const next = await resetTools();
      setTools(next);
      setError(null);
      addToast('success', '已恢复默认工具设置');
    } catch (e) {
      addToast('error', e instanceof Error ? e.message : '恢复默认失败');
    } finally {
      setResetting(false);
    }
  };

  return (
    <ManagerPageLayout
      icon={<Wrench size={20} className="text-white" />}
      title="工具管理"
      subtitle={`已启用 ${enabledCount} / ${tools.length}`}
      headerActions={
        <button
          onClick={() => void handleReset()}
          disabled={resetting || loading}
          className="flex items-center gap-1.5 px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 text-white rounded-lg text-sm transition-all shadow-sm hover:shadow-md font-medium disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {resetting ? <Loader2 size={15} className="animate-spin" /> : <RotateCcw size={15} />}
          恢复默认
        </button>
      }
      searchBar={
        <div className="relative">
          <Search size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-gray-400" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索工具名称或描述"
            className="w-full pl-8 pr-3 py-2 text-sm bg-gray-50 dark:bg-gray-700/50 border border-gray-200 dark:border-gray-700 rounded-lg text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500/40"
          />
        </div>
      }
    >
      <div className="max-w-3xl mx-auto space-y-4">
        {/* 外部工具入口：扩展工具通过 MCP 服务器接入，添加后自动出现在"外部"分组 */}
        <div className="flex items-center justify-between gap-3 p-3 bg-purple-50 dark:bg-purple-900/20 border border-purple-100 dark:border-purple-800 rounded-lg">
          <div className="text-xs text-gray-600 dark:text-gray-300">
            需要更多工具？通过 MCP 服务器添加外部工具，添加后会自动出现在&quot;外部&quot;分组。
          </div>
          <button
            onClick={() => setCurrentView('mcp-manager')}
            className="shrink-0 px-3 py-1.5 text-xs rounded-lg bg-white dark:bg-gray-700 border border-purple-200 dark:border-purple-700 text-purple-700 dark:text-purple-300 hover:bg-purple-100 dark:hover:bg-purple-900/40 transition-colors"
          >
            管理 MCP 服务器
          </button>
        </div>

        {/* 错误状态 */}
        {error && (
          <div className="flex items-center gap-2 p-3 bg-red-50 dark:bg-red-900/20 border border-red-200 dark:border-red-800 rounded-lg text-sm text-red-600 dark:text-red-400">
            <AlertTriangle size={15} />
            {error}
          </div>
        )}

        {/* 加载状态 */}
        {loading && (
          <div className="flex items-center justify-center gap-2 p-8 text-sm text-gray-400 dark:text-gray-500">
            <Loader2 size={16} className="animate-spin" />
            加载中...
          </div>
        )}

        {/* 空状态 */}
        {!loading && !error && groups.length === 0 && (
          <div className="p-8 text-center text-gray-400 dark:text-gray-500">
            <Wrench size={32} className="mx-auto mb-2 opacity-50" />
            <p className="text-sm">{query.trim() ? '没有匹配的工具' : '暂无可用工具'}</p>
          </div>
        )}

        {/* 分类分组 */}
        {!loading &&
          groups.map((group) => (
            <div key={group.category} className="space-y-2">
              <div className="flex items-center gap-2 px-1">
                <h3 className="text-xs font-medium text-gray-500 dark:text-gray-400">
                  {group.label}
                </h3>
                <span className="text-[10px] text-gray-400 dark:text-gray-500">
                  ({group.tools.length})
                </span>
              </div>
              {group.tools.map((tool) => {
                const badges = getBadges(tool);
                const locked = tool.source !== 'builtin';
                const busy = pending === tool.name;
                return (
                  <div
                    key={tool.name}
                    className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700"
                  >
                    <div className="flex items-start gap-4">
                      <div className="flex-1 min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100 truncate">
                            {tool.name}
                          </h4>
                          {badges.map((badge) => (
                            <span
                              key={badge.label}
                              className={`text-xs px-1.5 py-0.5 rounded-full ${badge.className}`}
                            >
                              {badge.label}
                            </span>
                          ))}
                        </div>
                        <p className="text-xs text-gray-500 dark:text-gray-400 mt-1 line-clamp-2">
                          {tool.description}
                        </p>
                        {locked && (
                          <p className="flex items-center gap-1 text-xs text-gray-400 dark:text-gray-500 mt-1">
                            <Lock size={11} />由 MCP 服务器配置控制
                          </p>
                        )}
                      </div>

                      <div className="flex items-center gap-2 flex-shrink-0">
                        {busy && <Loader2 size={14} className="animate-spin text-purple-500" />}
                        <button
                          type="button"
                          role="switch"
                          aria-checked={tool.enabled}
                          aria-label={`${tool.name} 启用开关`}
                          disabled={locked || busy}
                          onClick={() => void handleToggle(tool, !tool.enabled)}
                          className={`relative inline-flex items-center h-4 w-8 rounded-full transition-colors flex-shrink-0 disabled:opacity-50 disabled:cursor-not-allowed ${
                            tool.enabled ? 'bg-purple-600' : 'bg-gray-300 dark:bg-gray-600'
                          }`}
                        >
                          <span
                            className={`inline-block h-3 w-3 rounded-full bg-white transition-transform ${
                              tool.enabled ? 'translate-x-[17px]' : 'translate-x-[2px]'
                            }`}
                          />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          ))}

        {/* 后台进程区块 */}
        <div className="pt-4 border-t border-gray-100 dark:border-gray-700">
          <div className="flex items-center gap-2 px-1 mb-2">
            <h3 className="text-xs font-medium text-gray-500 dark:text-gray-400">后台进程</h3>
          </div>
          <ShellProcessPanel />
        </div>
      </div>
    </ManagerPageLayout>
  );
}
