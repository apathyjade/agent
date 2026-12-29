import { useState } from 'react';
import { Loader2, Plus, Trash2, X } from 'lucide-react';
import { useStore } from '../../store';
import type { McpConnectionInfo, McpEnvValue } from '../../types';

interface EnvRow {
  key: string;
  masked: string | null;
  sensitive: boolean;
  originalSensitive: boolean;
  isNew: boolean;
  removed: boolean;
  input: string;
}

function initialRows(connection: McpConnectionInfo): EnvRow[] {
  return (connection.env ?? []).map((entry) => ({
    key: entry.key,
    masked: entry.value ?? null,
    sensitive: entry.sensitive,
    originalSensitive: entry.sensitive,
    isNew: false,
    removed: false,
    input: '',
  }));
}

export function McpEnvEditor({ connection }: { connection: McpConnectionInfo }) {
  const updateMcpEnv = useStore((s) => s.updateMcpEnv);
  const closeMcpEnvEditor = useStore((s) => s.closeMcpEnvEditor);
  const saving = useStore((s) => s.mcpEnvSaving);
  const [rows, setRows] = useState<EnvRow[]>(() => initialRows(connection));

  const updateRow = (index: number, patch: Partial<EnvRow>) => {
    setRows((current) =>
      current.map((row, idx) => (idx === index ? { ...row, ...patch } : row)),
    );
  };

  const addRow = () => {
    setRows((current) => [
      ...current,
      {
        key: '',
        masked: null,
        sensitive: true,
        originalSensitive: true,
        isNew: true,
        removed: false,
        input: '',
      },
    ]);
  };

  const handleSave = async () => {
    const env: McpEnvValue[] = [];
    const remove: string[] = [];
    for (const row of rows) {
      if (row.removed) {
        if (!row.isNew && row.key) remove.push(row.key);
        continue;
      }
      const key = row.key.trim();
      if (!key) continue;
      const input = row.input.trim();
      if (row.isNew) {
        if (!input) continue;
        env.push({ key, value: input, sensitive: row.sensitive });
      } else if (input || row.sensitive !== row.originalSensitive) {
        env.push({ key, value: input || null, sensitive: row.sensitive });
      }
    }
    const result = await updateMcpEnv(connection.id, env, remove);
    if (result !== null) closeMcpEnvEditor();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm">
      <div className="bg-white dark:bg-gray-800 rounded-2xl shadow-2xl border border-gray-200 dark:border-gray-700 w-[560px] max-h-[80vh] flex flex-col">
        <div className="flex items-center justify-between px-5 py-3 border-b border-gray-100 dark:border-gray-700">
          <span className="text-sm font-medium text-gray-900 dark:text-gray-100">
            {connection.name} — 环境变量
          </span>
          <button
            onClick={closeMcpEnvEditor}
            className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-gray-600 transition-colors"
            title="关闭"
          >
            <X size={16} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-5 space-y-3">
          {rows.length === 0 && (
            <div className="text-xs text-gray-400 text-center py-3">
              尚未配置环境变量
            </div>
          )}
          {rows.map((row, index) => (
            <div
              key={`${row.key}-${index}`}
              className="p-3 rounded-lg bg-gray-50 dark:bg-gray-700/50 space-y-2"
            >
              <div className="flex items-center gap-2">
                {row.isNew ? (
                  <input
                    type="text"
                    value={row.key}
                    onChange={(event) => updateRow(index, { key: event.target.value })}
                    placeholder="变量名"
                    className="flex-1 px-2 py-1.5 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded text-xs font-mono dark:text-gray-100"
                  />
                ) : (
                  <span className="flex-1 font-mono text-xs text-gray-800 dark:text-gray-200">
                    {row.key}
                  </span>
                )}
                {!row.isNew && (
                  <span
                    className={`text-[10px] px-1.5 py-0.5 rounded-full ${
                      row.masked
                        ? 'bg-green-100 text-green-600 dark:bg-green-900/40 dark:text-green-400'
                        : 'bg-gray-200 text-gray-500 dark:bg-gray-600 dark:text-gray-400'
                    }`}
                  >
                    {row.removed ? '将删除' : row.masked ? '已设置' : '未设置'}
                  </span>
                )}
                <label className="flex items-center gap-1 text-[10px] text-gray-500">
                  <input
                    type="checkbox"
                    checked={row.sensitive}
                    onChange={(event) => updateRow(index, { sensitive: event.target.checked })}
                  />
                  敏感
                </label>
                <button
                  onClick={() =>
                    row.isNew
                      ? setRows((current) => current.filter((_, idx) => idx !== index))
                      : updateRow(index, { removed: !row.removed })
                  }
                  className="p-1 rounded hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-400 hover:text-red-500"
                  title="移除"
                >
                  <Trash2 size={12} />
                </button>
              </div>
              {!row.isNew && (
                <div className="flex items-center gap-2">
                  {row.masked && !row.removed && (
                    <span className="text-xs font-mono text-gray-500 w-28 truncate">
                      {row.masked}
                    </span>
                  )}
                  <input
                    type="password"
                    value={row.input}
                    disabled={row.removed}
                    onChange={(event) => updateRow(index, { input: event.target.value })}
                    placeholder="输入新值以覆盖"
                    className="flex-1 px-2 py-1.5 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded text-xs dark:text-gray-100 disabled:opacity-40"
                  />
                </div>
              )}
              {row.isNew && (
                <input
                  type="password"
                  value={row.input}
                  onChange={(event) => updateRow(index, { input: event.target.value })}
                  placeholder="值"
                  className="w-full px-2 py-1.5 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-600 rounded text-xs dark:text-gray-100"
                />
              )}
            </div>
          ))}
          <button
            onClick={addRow}
            className="flex items-center gap-1 text-xs text-purple-500 hover:text-purple-600"
          >
            <Plus size={12} /> 添加变量
          </button>
        </div>

        <div className="flex justify-end gap-2 px-5 py-3 border-t border-gray-100 dark:border-gray-700">
          <button
            onClick={closeMcpEnvEditor}
            className="px-4 py-2 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 text-gray-700 dark:text-gray-300 rounded-lg text-sm"
          >
            取消
          </button>
          <button
            onClick={() => void handleSave()}
            disabled={saving}
            className="flex items-center gap-1.5 px-4 py-2 bg-purple-600 hover:bg-purple-700 disabled:opacity-50 text-white rounded-lg text-sm font-medium"
          >
            {saving && <Loader2 size={12} className="animate-spin" />}
            保存
          </button>
        </div>
      </div>
    </div>
  );
}
