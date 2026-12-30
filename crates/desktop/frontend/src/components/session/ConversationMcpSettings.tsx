import { useEffect, useState } from 'react';
import { Loader2, PlugZap, X } from 'lucide-react';
import { useStore } from '../../store';
import { McpBindingPanel } from '../management/McpBindingPanel';

export function ConversationMcpSettings() {
  const currentSession = useStore((s) => s.currentSession);
  const connections = useStore((s) => s.mcpConnections);
  const fetchMcpConnections = useStore((s) => s.fetchMcpConnections);
  const updateSessionMcpBindings = useStore((s) => s.updateSessionMcpBindings);
  const [open, setOpen] = useState(false);
  const [linked, setLinked] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setLinked(currentSession?.linked_mcp_servers ?? []);
    if (connections.length === 0) {
      void fetchMcpConnections();
    }
  }, [
    open,
    connections.length,
    fetchMcpConnections,
    currentSession?.id,
    currentSession?.linked_mcp_servers,
  ]);

  if (!currentSession) return null;

  const activeCount = linked.length === 0 ? connections.length : linked.length;

  const handleSave = async () => {
    setSaving(true);
    const ok = await updateSessionMcpBindings(currentSession.id, linked);
    setSaving(false);
    if (ok) setOpen(false);
  };

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        title="会话 MCP 绑定"
        className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded hover:bg-gray-100 dark:hover:bg-gray-800 text-gray-500 dark:text-gray-400"
      >
        <PlugZap size={12} />
        MCP {activeCount}/{connections.length}
      </button>

      {open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm">
          <div className="w-[420px] max-h-[75vh] flex flex-col rounded-2xl border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800 shadow-2xl">
            <div className="flex items-center justify-between px-5 py-3 border-b border-gray-100 dark:border-gray-700">
              <div>
                <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                  会话 MCP 绑定
                </h3>
                <p className="text-[11px] text-gray-400 mt-0.5">
                  仅对当前对话生效，不影响 MCP 服务器运行
                </p>
              </div>
              <button
                type="button"
                onClick={() => setOpen(false)}
                className="p-1.5 rounded-lg hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-gray-600 transition-colors"
                title="关闭"
              >
                <X size={16} />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-5">
              <McpBindingPanel
                connections={connections}
                linked={linked}
                onChange={setLinked}
                saving={saving}
              />
            </div>
            <div className="flex items-center justify-end gap-2 border-t border-gray-100 dark:border-gray-700 px-5 py-3">
              <button
                type="button"
                onClick={() => setOpen(false)}
                className="px-3 py-2 rounded-lg text-xs text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-700"
              >
                取消
              </button>
              <button
                type="button"
                onClick={() => void handleSave()}
                disabled={saving}
                className="flex items-center gap-1.5 px-4 py-2 rounded-lg bg-purple-600 hover:bg-purple-700 disabled:opacity-50 text-white text-xs font-medium transition-colors"
              >
                {saving && <Loader2 size={12} className="animate-spin" />}
                保存
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
