import { Check } from 'lucide-react';
import type { McpConnectionInfo } from '../../types';

export function McpBindingPanel({
  connections,
  linked,
  onChange,
  saving = false,
}: {
  connections: McpConnectionInfo[];
  linked: string[];
  onChange: (next: string[]) => void;
  saving?: boolean;
}) {
  const allNames = connections.map((conn) => conn.name);
  const explicit = linked.length > 0;
  const isChecked = (name: string) =>
    !explicit || linked.some((item) => item.toLowerCase() === name.toLowerCase());

  const toggle = (name: string) => {
    const current = explicit ? linked : allNames;
    const next = isChecked(name)
      ? current.filter((item) => item.toLowerCase() !== name.toLowerCase())
      : [...current, name];
    if (next.length === allNames.length) {
      onChange([]);
    } else {
      onChange(next);
    }
  };

  if (connections.length === 0) {
    return (
      <div className="text-xs text-gray-400 dark:text-gray-500 py-3 text-center">
        暂无可绑定的 MCP 服务
      </div>
    );
  }

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between text-[11px] text-gray-400">
        <span>
          {explicit ? `仅启用已选的 ${linked.length} 个服务` : '未选择时启用全部 MCP 服务'}
        </span>
        {explicit && (
          <button
            type="button"
            onClick={() => onChange([])}
            disabled={saving}
            className="text-purple-500 hover:text-purple-600 disabled:opacity-40"
          >
            恢复全部
          </button>
        )}
      </div>
      <div className="space-y-1.5">
        {connections.map((conn) => {
          const checked = isChecked(conn.name);
          return (
            <button
              key={conn.id}
              type="button"
              onClick={() => toggle(conn.name)}
              disabled={saving}
              className={`w-full flex items-center gap-2 px-3 py-2 rounded-lg border text-left transition-colors disabled:opacity-50 ${
                checked
                  ? 'border-purple-200 dark:border-purple-800 bg-purple-50 dark:bg-purple-900/20'
                  : 'border-gray-100 dark:border-gray-700 bg-gray-50 dark:bg-gray-700/50'
              }`}
            >
              <span
                className={`w-4 h-4 rounded flex items-center justify-center flex-shrink-0 ${
                  checked
                    ? 'bg-purple-600 text-white'
                    : 'bg-white dark:bg-gray-800 border border-gray-300 dark:border-gray-600'
                }`}
              >
                {checked && <Check size={11} />}
              </span>
              <span className="flex-1 min-w-0">
                <span className="block text-xs font-medium text-gray-800 dark:text-gray-100 truncate">
                  {conn.name}
                </span>
                <span className="block text-[10px] text-gray-400">
                  {conn.transport === 'streamable_http' ? 'Streamable HTTP' : 'stdio'} ·{' '}
                  {conn.status}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
