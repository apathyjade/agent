import { AlertTriangle, Loader2, ShieldAlert, X } from 'lucide-react';
import { useStore } from '../../store';

export function McpTrustDialog({ serverId }: { serverId: string }) {
  const info = useStore((s) => s.mcpTrustInfo);
  const loading = useStore((s) => s.mcpTrustLoading);
  const confirmMcpTrust = useStore((s) => s.confirmMcpTrust);
  const revokeMcpTrust = useStore((s) => s.revokeMcpTrust);
  const closeMcpTrustDialog = useStore((s) => s.closeMcpTrustDialog);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm">
      <div className="bg-white dark:bg-gray-800 rounded-2xl shadow-2xl border border-gray-200 dark:border-gray-700 w-[560px] max-h-[80vh] flex flex-col">
        <div className="flex items-center justify-between px-5 py-3 border-b border-gray-100 dark:border-gray-700">
          <div className="flex items-center gap-2">
            <ShieldAlert size={18} className="text-amber-500" />
            <span className="text-sm font-medium text-gray-900 dark:text-gray-100">
              首次连接信任确认
            </span>
          </div>
          <button
            onClick={closeMcpTrustDialog}
            className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-gray-600 transition-colors"
            title="关闭"
          >
            <X size={16} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-5 space-y-3 text-sm">
          {loading && !info && (
            <div className="flex items-center gap-2 text-gray-400 py-4">
              <Loader2 size={14} className="animate-spin" />
              加载服务器信息...
            </div>
          )}
          {info && (
            <>
              <div className="p-3 rounded-lg bg-amber-50 dark:bg-amber-900/20 border border-amber-100 dark:border-amber-800 text-xs text-amber-700 dark:text-amber-400 flex items-start gap-2">
                <AlertTriangle size={14} className="mt-0.5 flex-shrink-0" />
                <span>
                  该 MCP 服务器将在本机执行命令并访问外部 API。请确认来源可信后再继续。
                </span>
              </div>
              <div className="space-y-1">
                <div className="text-xs text-gray-500">服务器名称</div>
                <div className="font-medium text-gray-900 dark:text-gray-100">{info.server_name}</div>
              </div>
              <div className="space-y-1">
                <div className="text-xs text-gray-500">服务器 Hash</div>
                <div className="font-mono text-xs break-all text-gray-700 dark:text-gray-300">
                  {info.server_hash}
                </div>
              </div>
              <div className="space-y-1">
                <div className="text-xs text-gray-500">启动命令</div>
                <div className="font-mono text-xs px-2 py-1.5 rounded bg-gray-100 dark:bg-gray-900 text-gray-800 dark:text-gray-200 break-all">
                  {info.command} {info.args.join(' ')}
                </div>
              </div>
              {info.env.length > 0 && (
                <div className="space-y-1">
                  <div className="text-xs text-gray-500">环境变量（脱敏）</div>
                  <div className="space-y-1">
                    {info.env.map((entry) => (
                      <div
                        key={entry.key}
                        className="flex items-center justify-between text-xs px-2 py-1 rounded bg-gray-50 dark:bg-gray-700/50"
                      >
                        <span className="font-mono text-gray-700 dark:text-gray-300">{entry.key}</span>
                        <span className="font-mono text-gray-500">{entry.value ?? '未设置'}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
              <div className="space-y-1">
                <div className="text-xs text-gray-500">
                  可用工具（{info.tools.length}）
                </div>
                {info.tools.length === 0 ? (
                  <div className="text-xs text-gray-400">连接后将加载工具列表</div>
                ) : (
                  <div className="space-y-1">
                    {info.tools.map((tool) => (
                      <div
                        key={tool.name}
                        className="text-xs px-2 py-1 rounded bg-gray-50 dark:bg-gray-700/50"
                      >
                        <span className="font-mono text-gray-800 dark:text-gray-200">{tool.name}</span>
                        {tool.description && (
                          <span className="text-gray-400 ml-2">{tool.description}</span>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </>
          )}
        </div>

        <div className="flex items-center justify-between gap-2 px-5 py-3 border-t border-gray-100 dark:border-gray-700">
          <div>
            {info?.trusted && (
              <button
                onClick={() => revokeMcpTrust(info.server_hash)}
                className="text-xs text-red-500 hover:text-red-600 underline"
              >
                撤销信任
              </button>
            )}
          </div>
          <div className="flex gap-2">
            <button
              onClick={closeMcpTrustDialog}
              className="px-4 py-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-700 dark:text-gray-300 rounded-lg text-sm transition-colors"
            >
              拒绝
            </button>
            {!info?.trusted && (
              <button
                onClick={() => confirmMcpTrust(serverId, 1)}
                disabled={loading}
                className="px-4 py-2 bg-amber-600 hover:bg-amber-700 disabled:opacity-50 text-white rounded-lg text-sm transition-colors font-medium"
              >
                信任并连接（风险自担）
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
