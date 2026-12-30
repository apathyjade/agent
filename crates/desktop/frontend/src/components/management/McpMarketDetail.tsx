import { useState } from 'react';
import { Download, Globe, Loader2, Terminal, X } from 'lucide-react';
import { useStore } from '../../store';
import type { McpEnvValue, McpMarketItem } from '../../types';

function riskClass(risk: string): string {
  if (risk === 'high') {
    return 'bg-red-100 text-red-600 dark:bg-red-900/40 dark:text-red-400';
  }
  if (risk === 'warning') {
    return 'bg-amber-100 text-amber-600 dark:bg-amber-900/40 dark:text-amber-400';
  }
  return 'bg-green-100 text-green-600 dark:bg-green-900/40 dark:text-green-400';
}

export function McpMarketDetail({ item, onClose }: { item: McpMarketItem; onClose: () => void }) {
  const installMcpFromMarket = useStore((s) => s.installMcpFromMarket);
  const installing = useStore((s) => s.mcpMarketInstalling);
  const error = useStore((s) => s.mcpMarketError);
  const clearMcpError = useStore((s) => s.clearMcpError);
  const [name, setName] = useState(item.name);
  const [envValues, setEnvValues] = useState<Record<string, string>>({});

  const requiredMissing = item.required_env.some(
    (env) => env.required && !(envValues[env.key] ?? '').trim(),
  );

  const handleInstall = async () => {
    const env: McpEnvValue[] = [];
    for (const required of item.required_env) {
      const value = (envValues[required.key] ?? '').trim();
      if (!value) continue;
      env.push({ key: required.key, value, sensitive: required.sensitive });
    }
    const ok = await installMcpFromMarket(item.id, name, env);
    if (ok) onClose();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm">
      <div className="w-[580px] max-h-[82vh] flex flex-col rounded-2xl border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800 shadow-2xl">
        <div className="flex items-start justify-between gap-3 px-5 py-4 border-b border-gray-100 dark:border-gray-700">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h2 className="text-lg font-semibold text-gray-900 dark:text-gray-100 truncate">
                {item.name}
              </h2>
              <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-purple-100 text-purple-600 dark:bg-purple-900/40 dark:text-purple-300">
                {item.source}
              </span>
              <span className="text-[10px] px-1.5 py-0.5 rounded-full bg-gray-100 text-gray-500 dark:bg-gray-700 dark:text-gray-300">
                {item.transport === 'streamable_http' ? 'Streamable HTTP' : 'stdio'}
              </span>
            </div>
            <p className="mt-1 text-xs text-gray-500 dark:text-gray-400">{item.description}</p>
          </div>
          <button
            onClick={onClose}
            className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-gray-600 transition-colors"
            title="关闭"
          >
            <X size={18} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-5 space-y-4">
          <div className="rounded-xl border border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-700/50 p-3 space-y-1.5">
            {item.transport === 'streamable_http' && item.url ? (
              <div className="flex items-center gap-2 text-xs text-gray-700 dark:text-gray-300 break-all">
                <Globe size={13} className="flex-shrink-0 text-purple-500" />
                <span className="font-mono">{item.url}</span>
              </div>
            ) : (
              <div className="flex items-center gap-2 text-xs text-gray-700 dark:text-gray-300 break-all">
                <Terminal size={13} className="flex-shrink-0 text-purple-500" />
                <span className="font-mono">
                  {item.command} {item.args.join(' ')}
                </span>
              </div>
            )}
            {item.package && (
              <div className="text-[11px] text-gray-500 dark:text-gray-400 font-mono">
                {item.package}
              </div>
            )}
            {typeof item.stars === 'number' && (
              <div className="text-[11px] text-gray-500 dark:text-gray-400">
                Star 数：{item.stars}
              </div>
            )}
          </div>

          {item.tags.length > 0 && (
            <div className="flex flex-wrap gap-1">
              {item.tags.map((tag) => (
                <span
                  key={tag}
                  className="text-[10px] px-2 py-0.5 rounded-full bg-purple-50 text-purple-600 dark:bg-purple-900/30 dark:text-purple-300"
                >
                  #{tag}
                </span>
              ))}
            </div>
          )}

          {item.tools.length > 0 && (
            <div>
              <h3 className="text-xs font-medium text-gray-600 dark:text-gray-300 mb-2">
                工具预览（{item.tools.length}）
              </h3>
              <div className="space-y-1.5">
                {item.tools.map((tool) => (
                  <div
                    key={tool.name}
                    className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-gray-50 dark:bg-gray-700/50 text-xs"
                  >
                    <span className="font-mono text-gray-700 dark:text-gray-200 truncate">
                      {tool.name}
                    </span>
                    <span className="flex-1 truncate text-[11px] text-gray-400">
                      {tool.description}
                    </span>
                    <span className={`text-[10px] px-1.5 py-0.5 rounded ${riskClass(tool.risk)}`}>
                      {tool.risk === 'high'
                        ? '高风险'
                        : tool.risk === 'warning'
                          ? '需确认'
                          : '安全'}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          <div>
            <label
              htmlFor="market-install-name"
              className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1 block"
            >
              名称
            </label>
            <input
              id="market-install-name"
              type="text"
              value={name}
              onChange={(event) => setName(event.target.value)}
              className="w-full rounded-lg border border-gray-200 dark:border-gray-600 bg-white dark:bg-gray-900 px-3 py-2 text-xs text-gray-800 dark:text-gray-100 focus:outline-none focus:ring-2 focus:ring-purple-500"
            />
          </div>

          {item.required_env.length > 0 && (
            <div className="space-y-2">
              <h3 className="text-xs font-medium text-gray-600 dark:text-gray-300">所需环境变量</h3>
              {item.required_env.map((env) => (
                <div key={env.key}>
                  <label
                    htmlFor={`market-env-${env.key}`}
                    className="text-xs font-medium text-gray-500 dark:text-gray-400 mb-1 block"
                  >
                    {env.key}
                    {env.required ? ' *' : ''}
                    {env.description ? ` — ${env.description}` : ''}
                  </label>
                  <input
                    id={`market-env-${env.key}`}
                    aria-label={`输入 ${env.key}`}
                    type={env.sensitive ? 'password' : 'text'}
                    value={envValues[env.key] ?? ''}
                    onChange={(event) =>
                      setEnvValues((prev) => ({ ...prev, [env.key]: event.target.value }))
                    }
                    placeholder={env.description || env.key}
                    className="w-full rounded-lg border border-gray-200 dark:border-gray-600 bg-white dark:bg-gray-900 px-3 py-2 text-xs text-gray-800 dark:text-gray-100 focus:outline-none focus:ring-2 focus:ring-purple-500"
                  />
                </div>
              ))}
            </div>
          )}

          {error && (
            <div className="rounded-lg border border-red-100 dark:border-red-800 bg-red-50 dark:bg-red-900/20 p-2.5 text-xs text-red-600 dark:text-red-400 flex items-center justify-between gap-2">
              <span>{error}</span>
              <button onClick={clearMcpError} className="underline flex-shrink-0">
                关闭
              </button>
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-gray-100 dark:border-gray-700 px-5 py-3">
          <button
            onClick={onClose}
            className="px-3 py-2 rounded-lg text-xs text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-700"
          >
            取消
          </button>
          <button
            onClick={() => void handleInstall()}
            disabled={installing || requiredMissing}
            className="flex items-center gap-1.5 px-4 py-2 rounded-lg bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white text-xs font-medium transition-all"
          >
            {installing ? (
              <>
                <Loader2 size={13} className="animate-spin" /> 安装中...
              </>
            ) : (
              <>
                <Download size={13} /> 一键安装
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
}
