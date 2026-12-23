import { useEffect, useState } from 'react';
import { Alert, Spin, message } from 'antd';
import { Brain, Save } from 'lucide-react';
import { useStore } from '../../store';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import { listMcpConnections } from '../../api/management';
import type {
  McpConnectionInfo,
  MemoryConfig,
  MemoryContentShape,
  MemoryProviderKind,
} from '../../types';

type ParseResult =
  | { ok: true; value: Record<string, unknown> }
  | { ok: false; error: string };

/** 解析 extra_args JSON 文本框，要求为空或 JSON 对象。 */
function parseExtraArgs(text: string, label: string): ParseResult {
  const trimmed = text.trim();
  if (!trimmed) return { ok: true, value: {} };
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    return { ok: false, error: `${label} 不是合法 JSON` };
  }
  if (parsed === null || typeof parsed !== 'object' || Array.isArray(parsed)) {
    return { ok: false, error: `${label} 必须是 JSON 对象` };
  }
  return { ok: true, value: parsed as Record<string, unknown> };
}

const inputClass =
  'w-full px-3 py-2 rounded-lg border border-gray-200 dark:border-gray-600 bg-white dark:bg-gray-700 text-sm text-gray-900 dark:text-gray-100 focus:outline-none focus:ring-2 focus:ring-purple-500';

const labelClass = 'block text-xs font-medium text-gray-500 dark:text-gray-400 mb-1';

export function MemoryManagerPage() {
  const {
    memoryConfig,
    memoryFiles,
    memoryLoading,
    memorySaving,
    memoryError,
    fetchMemoryConfig,
    saveMemoryConfig,
    fetchMemoryFiles,
    saveMemoryFile,
    clearMemoryError,
  } = useStore();

  const [connections, setConnections] = useState<McpConnectionInfo[]>([]);
  const [provider, setProvider] = useState<MemoryProviderKind>('file');
  const [server, setServer] = useState('');
  const [recallTool, setRecallTool] = useState('');
  const [queryArg, setQueryArg] = useState('query');
  const [limitArg, setLimitArg] = useState('');
  const [rememberTool, setRememberTool] = useState('');
  const [contentArg, setContentArg] = useState('content');
  const [contentShape, setContentShape] = useState<MemoryContentShape>('text');
  const [recallExtra, setRecallExtra] = useState('{}');
  const [rememberExtra, setRememberExtra] = useState('{}');
  const [formError, setFormError] = useState<string | null>(null);
  const [globalContent, setGlobalContent] = useState('');
  const [projectContent, setProjectContent] = useState('');

  useEffect(() => {
    fetchMemoryConfig();
    fetchMemoryFiles();
    listMcpConnections()
      .then(setConnections)
      .catch(() => setConnections([]));
  }, [fetchMemoryConfig, fetchMemoryFiles]);

  useEffect(() => {
    if (!memoryConfig) return;
    setProvider(memoryConfig.provider);
    if (memoryConfig.mcp) {
      const { recall, remember } = memoryConfig.mcp;
      setServer(memoryConfig.mcp.server);
      setRecallTool(recall.tool);
      setQueryArg(recall.query_arg);
      setLimitArg(recall.limit_arg ?? '');
      setRecallExtra(JSON.stringify(recall.extra_args, null, 2));
      setRememberTool(remember.tool);
      setContentArg(remember.content_arg);
      setContentShape(remember.content_shape);
      setRememberExtra(JSON.stringify(remember.extra_args, null, 2));
    }
  }, [memoryConfig]);

  useEffect(() => {
    if (!memoryFiles) return;
    setGlobalContent(memoryFiles.global_content);
    setProjectContent(memoryFiles.project_content ?? '');
  }, [memoryFiles]);

  const serverNames = Array.from(
    new Set([
      ...connections.map((c) => c.name),
      ...(server && !connections.some((c) => c.name === server) ? [server] : []),
    ]),
  );

  const handleSaveConfig = async () => {
    setFormError(null);
    clearMemoryError();
    let mcp = null;
    if (provider === 'mcp') {
      const recallParsed = parseExtraArgs(recallExtra, '召回 extra_args');
      if (!recallParsed.ok) {
        setFormError(recallParsed.error);
        return;
      }
      const rememberParsed = parseExtraArgs(rememberExtra, '写入 extra_args');
      if (!rememberParsed.ok) {
        setFormError(rememberParsed.error);
        return;
      }
      mcp = {
        server,
        recall: {
          tool: recallTool,
          query_arg: queryArg,
          limit_arg: limitArg.trim() ? limitArg.trim() : null,
          extra_args: recallParsed.value,
        },
        remember: {
          tool: rememberTool,
          content_arg: contentArg,
          content_shape: contentShape,
          extra_args: rememberParsed.value,
        },
      };
    }
    const config: MemoryConfig = { provider, mcp };
    try {
      await saveMemoryConfig(config);
      message.success('记忆配置已保存');
    } catch (err) {
      setFormError(String(err));
    }
  };

  const handleSaveFile = async (scope: 'project' | 'global', content: string) => {
    setFormError(null);
    clearMemoryError();
    try {
      await saveMemoryFile(scope, content);
      message.success(scope === 'global' ? '全局记忆已保存' : '项目记忆已保存');
    } catch (err) {
      setFormError(String(err));
    }
  };

  if (memoryLoading && !memoryConfig && !memoryFiles) {
    return (
      <ManagerPageLayout title="记忆系统" icon={<Brain size={18} />}>
        <div className="flex items-center justify-center py-20">
          <Spin />
        </div>
      </ManagerPageLayout>
    );
  }

  return (
    <ManagerPageLayout
      title="记忆系统"
      subtitle="配置记忆 provider 并直接编辑工作区 / 全局记忆文件"
      icon={<Brain size={18} />}
    >
      {(memoryError || formError) && (
        <Alert
          type="error"
          showIcon
          closable
          className="mb-4"
          title={formError ?? memoryError}
          onClose={() => {
            setFormError(null);
            clearMemoryError();
          }}
        />
      )}

      {/* Provider 设置 */}
      <section className="bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-xl p-5 mb-4">
        <h2 className="text-sm font-semibold text-gray-800 dark:text-gray-100 mb-4">
          Provider 设置
        </h2>
        <div className="mb-3">
          <label htmlFor="memory-provider" className={labelClass}>
            Provider
          </label>
          <select
            id="memory-provider"
            aria-label="记忆 Provider"
            value={provider}
            onChange={(e) => setProvider(e.target.value as MemoryProviderKind)}
            className={inputClass}
          >
            <option value="file">file（薄文件记忆）</option>
            <option value="mcp">mcp（外部记忆服务器）</option>
          </select>
        </div>

        {provider === 'mcp' && (
          <div className="space-y-3">
            <div>
              <label htmlFor="mcp-server" className={labelClass}>
                MCP 服务器
              </label>
              <select
                id="mcp-server"
                aria-label="MCP 服务器"
                value={server}
                onChange={(e) => setServer(e.target.value)}
                className={inputClass}
              >
                <option value="">请选择已连接的 MCP 服务器</option>
                {serverNames.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
              <div>
                <label htmlFor="recall-tool" className={labelClass}>
                  召回工具名
                </label>
                <input
                  id="recall-tool"
                  aria-label="召回工具名"
                  value={recallTool}
                  onChange={(e) => setRecallTool(e.target.value)}
                  className={inputClass}
                  placeholder="recall"
                />
              </div>
              <div>
                <label htmlFor="query-arg" className={labelClass}>
                  query_arg
                </label>
                <input
                  id="query-arg"
                  aria-label="召回 query_arg"
                  value={queryArg}
                  onChange={(e) => setQueryArg(e.target.value)}
                  className={inputClass}
                  placeholder="query"
                />
              </div>
              <div>
                <label htmlFor="limit-arg" className={labelClass}>
                  limit_arg（可空）
                </label>
                <input
                  id="limit-arg"
                  aria-label="召回 limit_arg"
                  value={limitArg}
                  onChange={(e) => setLimitArg(e.target.value)}
                  className={inputClass}
                  placeholder="limit"
                />
              </div>
            </div>

            <div>
              <label htmlFor="recall-extra" className={labelClass}>
                召回 extra_args（JSON 对象）
              </label>
              <textarea
                id="recall-extra"
                aria-label="召回 extra_args"
                value={recallExtra}
                onChange={(e) => setRecallExtra(e.target.value)}
                rows={3}
                className={`${inputClass} font-mono`}
                placeholder="{}"
              />
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
              <div>
                <label htmlFor="remember-tool" className={labelClass}>
                  写入工具名
                </label>
                <input
                  id="remember-tool"
                  aria-label="写入工具名"
                  value={rememberTool}
                  onChange={(e) => setRememberTool(e.target.value)}
                  className={inputClass}
                  placeholder="remember"
                />
              </div>
              <div>
                <label htmlFor="content-arg" className={labelClass}>
                  content_arg
                </label>
                <input
                  id="content-arg"
                  aria-label="写入 content_arg"
                  value={contentArg}
                  onChange={(e) => setContentArg(e.target.value)}
                  className={inputClass}
                  placeholder="content"
                />
              </div>
              <div>
                <label htmlFor="content-shape" className={labelClass}>
                  content_shape
                </label>
                <select
                  id="content-shape"
                  aria-label="写入 content_shape"
                  value={contentShape}
                  onChange={(e) => setContentShape(e.target.value as MemoryContentShape)}
                  className={inputClass}
                >
                  <option value="text">text</option>
                  <option value="messages">messages</option>
                </select>
              </div>
            </div>

            <div>
              <label htmlFor="remember-extra" className={labelClass}>
                写入 extra_args（JSON 对象）
              </label>
              <textarea
                id="remember-extra"
                aria-label="写入 extra_args"
                value={rememberExtra}
                onChange={(e) => setRememberExtra(e.target.value)}
                rows={3}
                className={`${inputClass} font-mono`}
                placeholder="{}"
              />
            </div>
          </div>
        )}

        <div className="mt-4 flex justify-end">
          <button
            type="button"
            onClick={handleSaveConfig}
            disabled={memorySaving}
            className="flex items-center gap-1.5 px-3 py-1.5 text-sm text-white bg-purple-500 hover:bg-purple-600 rounded-lg disabled:opacity-50"
          >
            <Save size={14} /> 保存设置
          </button>
        </div>
      </section>

      {/* 记忆文件 */}
      <section className="bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-700 rounded-xl p-5 mb-4">
        <h2 className="text-sm font-semibold text-gray-800 dark:text-gray-100 mb-4">记忆文件</h2>

        <div className="mb-6">
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs text-gray-500 dark:text-gray-400">全局文件</span>
            <span className="text-xs font-mono text-gray-400 dark:text-gray-500 break-all">
              {memoryFiles?.global_path ?? ''}
            </span>
          </div>
          <textarea
            aria-label="全局记忆内容"
            value={globalContent}
            onChange={(e) => setGlobalContent(e.target.value)}
            rows={8}
            className={`${inputClass} font-mono`}
            placeholder="全局 MEMORY.md 内容"
          />
          <div className="mt-2 flex justify-end">
            <button
              type="button"
              onClick={() => handleSaveFile('global', globalContent)}
              disabled={memorySaving}
              className="flex items-center gap-1.5 px-3 py-1.5 text-sm text-white bg-purple-500 hover:bg-purple-600 rounded-lg disabled:opacity-50"
            >
              <Save size={14} /> 保存全局记忆
            </button>
          </div>
        </div>

        <div>
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs text-gray-500 dark:text-gray-400">项目文件</span>
            <span className="text-xs font-mono text-gray-400 dark:text-gray-500 break-all">
              {memoryFiles?.project_path ?? ''}
            </span>
          </div>
          {memoryFiles?.project_path ? (
            <>
              <textarea
                aria-label="项目记忆内容"
                value={projectContent}
                onChange={(e) => setProjectContent(e.target.value)}
                rows={8}
                className={`${inputClass} font-mono`}
                placeholder="项目 MEMORY.md 内容"
              />
              <div className="mt-2 flex justify-end">
                <button
                  type="button"
                  onClick={() => handleSaveFile('project', projectContent)}
                  disabled={memorySaving}
                  className="flex items-center gap-1.5 px-3 py-1.5 text-sm text-white bg-purple-500 hover:bg-purple-600 rounded-lg disabled:opacity-50"
                >
                  <Save size={14} /> 保存项目记忆
                </button>
              </div>
            </>
          ) : (
            <p className="text-sm text-gray-400 dark:text-gray-500">当前没有可用工作区。</p>
          )}
        </div>
      </section>
    </ManagerPageLayout>
  );
}
