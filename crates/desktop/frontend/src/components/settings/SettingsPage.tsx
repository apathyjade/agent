import { useState, useEffect } from 'react';
import {
  Eye,
  EyeOff,
  Check,
  FileText,
  Cpu,
  MessageSquare,
  Star,
  Trash2,
  Plus,
  Sparkles,
  Settings as SettingsIcon,
  Server,
  FolderOpen,
  Globe,
  RefreshCw,
} from 'lucide-react';
import { Row } from '@jelper/component';
import { Select, Switch, InputNumber } from 'antd';
import { useStore } from '../../store';
import * as api from '../../api/tauri';
import { buildModelOptions } from '../../modelOptions';
import type { ProviderStatus, ProviderModelInput } from '../../types';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import { DirectoryPicker } from '../common/DirectoryPicker';
import { PromptCatalogSection } from './PromptCatalogSection';
import {
  CLIENT_KIND_OPTIONS,
  headerKeysToRows,
  headerRowsToMap,
  isValidProviderId,
  type HeaderRow,
} from './providerForm';

// OS-specific default workspace path
// Based on research: ~/Code is the most common convention (HN 2024 survey),
// avoids Documents/ iCloud/OneDrive sync issues (GitHub Desktop problem),
// and is cross-platform consistent vs JetBrains' IdeaProjects brand path.
function getDefaultWorkspacePath(): string {
  const ua = navigator.platform.toLowerCase();
  if (ua.includes('win')) return '%USERPROFILE%\\Code';
  if (ua.includes('mac')) return '~/Code';
  return '~/Code';
}

type TabId = 'providers' | 'prompts' | 'runtime' | 'conversation';

export function SettingsPage() {
  const [activeTab, setActiveTab] = useState<TabId>('providers');
  const {
    providers,
    setupProvider,
    updateProviderConfig,
    removeProvider,
    systemPrompts,
    fetchSystemPrompts,
    deleteSystemPrompt,
    setDefaultSystemPrompt,
    fetchModels,
    defaultModel,
    setDefaultModel,
    fetchProviderModels,
    installDir,
    fetchInstallDir,
    setInstallDir,
    lifecycleConfig,
    updateLifecycleConfig,
    fetchLifecycleConfig,
  } = useStore();

  const [selectedProvider, setSelectedProvider] = useState<string | null>(null);
  const [showApiKey, setShowApiKey] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const [isEditing, setIsEditing] = useState(false);
  const [showAddForm, setShowAddForm] = useState(false);
  const [isAddingCustom, setIsAddingCustom] = useState(false);
  const [showTemplatePicker, setShowTemplatePicker] = useState(false);

  const [formId, setFormId] = useState('');
  const [formIdError, setFormIdError] = useState<string | null>(null);
  const [formName, setFormName] = useState('');
  const [formClient, setFormClient] = useState('openai-compatible');
  const [formApiKey, setFormApiKey] = useState('');
  const [formBaseUrl, setFormBaseUrl] = useState('');
  const [formHeaders, setFormHeaders] = useState<HeaderRow[]>([]);
  const [formModels, setFormModels] = useState<ProviderModelInput[]>([]);
  const [refreshingModels, setRefreshingModels] = useState(false);

  const [editingDir, setEditingDir] = useState(false);
  const [dirValue, setDirValue] = useState('');

  const [proxyUrl, setProxyUrl] = useState('');
  const [savedProxyUrl, setSavedProxyUrl] = useState('');

  const [defaultWorkspace, setDefaultWorkspace] = useState('');
  const [savedWorkspace, setSavedWorkspace] = useState('');

  const getSetting = async (key: string): Promise<string | null> => {
    try {
      const settings = await api.getSettings();
      return settings[key] || null;
    } catch {
      return null;
    }
  };

  const saveProxyUrl = async () => {
    try {
      await api.updateSettings('download_proxy', proxyUrl);
      setSavedProxyUrl(proxyUrl);
    } catch {
      // ignore
    }
  };

  const loadProxySetting = async () => {
    const val = await getSetting('download_proxy');
    setProxyUrl(val || '');
    setSavedProxyUrl(val || '');
  };

  const loadWorkspaceSetting = async () => {
    const val = await getSetting('default_workspace');
    const resolved = val || getDefaultWorkspacePath();
    setDefaultWorkspace(resolved);
    setSavedWorkspace(resolved);
    localStorage.setItem('agent_default_workspace', resolved);
    // 不把占位默认值（如 %USERPROFILE%\Code，并非真实目录）写回设置；
    // 未设置时后端使用应用数据目录下的兜底工作区。
  };

  useEffect(() => {
    fetchSystemPrompts();
    fetchModels();
    fetchInstallDir();
    loadProxySetting();
    loadWorkspaceSetting();
    fetchLifecycleConfig();
  }, []);

  // 已配置的提供商与未配置的预设模板严格分开：左栏只列已配置项，
  // 预设模板只在「添加提供商」选择器里出现。
  const configuredProviders = providers.filter((p) => p.configured || p.is_custom);
  const templateProviders = providers.filter((p) => !p.configured && !p.is_custom);
  const selected = providers.find((p) => p.id === selectedProvider);
  const selectedConfigured = !!selected && (selected.configured || selected.is_custom);
  const modelOptions = buildModelOptions(providers);

  const handleSelectProvider = (provider: ProviderStatus) => {
    setSelectedProvider(provider.id);
    setIsEditing(false);
    setShowAddForm(false);
    setIsAddingCustom(false);
    setShowTemplatePicker(false);
    setSaveError(null);
  };

  const handleOpenTemplatePicker = () => {
    setSelectedProvider(null);
    setIsEditing(false);
    setShowAddForm(false);
    setIsAddingCustom(false);
    setShowTemplatePicker(true);
    setSaveError(null);
  };

  /** 用 provider 已有信息填充表单（编辑/配置共用）。 */
  const fillForm = (provider: ProviderStatus) => {
    setFormId(provider.id);
    setFormIdError(null);
    setFormName(provider.name);
    setFormClient(provider.client || 'openai-compatible');
    setFormApiKey('');
    setFormBaseUrl(provider.base_url || '');
    setFormHeaders(headerKeysToRows(provider.header_keys || []));
    setFormModels(
      provider.available_models.map((m) => ({
        id: m.id,
        name: m.name,
        context_window: m.context_window,
      })),
    );
  };

  const handleStartEdit = (provider: ProviderStatus) => {
    setIsEditing(true);
    setShowAddForm(false);
    setIsAddingCustom(false);
    setShowTemplatePicker(false);
    setSaveError(null);
    fillForm(provider);
  };

  const handleStartSetup = (provider: ProviderStatus) => {
    setSelectedProvider(provider.id);
    setShowAddForm(true);
    setIsEditing(false);
    setIsAddingCustom(false);
    setShowTemplatePicker(false);
    setSaveError(null);
    fillForm(provider);
  };

  const handleStartAddCustom = () => {
    setSelectedProvider(null);
    setIsEditing(false);
    setShowAddForm(true);
    setIsAddingCustom(true);
    setShowTemplatePicker(false);
    setSaveError(null);
    setFormId('');
    setFormIdError(null);
    setFormName('');
    setFormClient('openai-compatible');
    setFormApiKey('');
    setFormBaseUrl('');
    setFormHeaders([]);
    setFormModels([]);
  };

  /** Headers 提交：编辑时用户未填任何值则省略（后端保留原值）；否则整体替换。 */
  const buildHeadersPayload = (): Record<string, string> | undefined => {
    const map = headerRowsToMap(formHeaders);
    if (Object.keys(map).length === 0) return undefined;
    // 预填自已有 provider 时，仅当用户填了值才整体替换，否则保持后端原值。
    if (!isAddingCustom && !formHeaders.some((r) => r.value.trim() !== '')) return undefined;
    return map;
  };

  const collectModels = (): ProviderModelInput[] =>
    formModels
      .map((m) => ({
        id: m.id.trim(),
        name: (m.name || '').trim(),
        context_window: m.context_window,
      }))
      .filter((m) => m.id !== '');

  const handleSaveForm = async () => {
    setSaveError(null);
    const id = formId.trim();
    if (!isEditing && isAddingCustom && !isValidProviderId(id)) {
      setFormIdError('ID 只能包含小写字母、数字、- 和 _，且以字母或数字开头，最长 64 字符');
      return;
    }
    setFormIdError(null);
    const models = collectModels();
    const headers = buildHeadersPayload();
    try {
      if (isEditing) {
        await updateProviderConfig({
          provider: id,
          apiKey: formApiKey || undefined,
          baseUrl: formBaseUrl.trim() || undefined,
          name: formName.trim() || undefined,
          client: formClient,
          headers,
          models,
        });
      } else {
        await setupProvider({
          provider: id,
          apiKey: formApiKey,
          baseUrl: formBaseUrl.trim() || undefined,
          name: formName.trim() || undefined,
          client: formClient,
          headers,
          models,
        });
      }
      await fetchModels();
      setIsEditing(false);
      setShowAddForm(false);
      setIsAddingCustom(false);
      setShowTemplatePicker(false);
      setSelectedProvider(id);
      setFormApiKey('');
    } catch (err) {
      setSaveError(String(err));
    }
  };

  const handleRefreshFormModels = async () => {
    const id = formId.trim();
    if (!id) return;
    setRefreshingModels(true);
    setSaveError(null);
    try {
      await fetchProviderModels(id);
      await fetchModels();
      const fresh = useStore.getState().providers.find((p) => p.id === id);
      if (fresh) {
        setFormModels(
          fresh.available_models.map((m) => ({
            id: m.id,
            name: m.name,
            context_window: m.context_window,
          })),
        );
      }
    } catch (err) {
      setSaveError(String(err));
    } finally {
      setRefreshingModels(false);
    }
  };

  const handleRefreshModels = async (providerId: string) => {
    setRefreshingModels(true);
    setSaveError(null);
    try {
      await fetchProviderModels(providerId);
      await fetchModels();
    } catch (err) {
      setSaveError(String(err));
    } finally {
      setRefreshingModels(false);
    }
  };

  const getProviderColor = (providerId: string) => {
    const colors: Record<string, string> = {
      openai: 'bg-green-100 text-green-700 dark:bg-green-900/30 dark:text-green-400',
      anthropic: 'bg-orange-100 text-orange-700 dark:bg-orange-900/30 dark:text-orange-400',
      google: 'bg-blue-100 text-blue-700 dark:bg-blue-900/30 dark:text-blue-400',
      groq: 'bg-yellow-100 text-yellow-700 dark:bg-yellow-900/30 dark:text-yellow-400',
      deepseek: 'bg-purple-100 text-purple-700 dark:bg-purple-900/30 dark:text-purple-400',
      zhipu: 'bg-cyan-100 text-cyan-700 dark:bg-cyan-900/30 dark:text-cyan-400',
      moonshot: 'bg-rose-100 text-rose-700 dark:bg-rose-900/30 dark:text-rose-400',
      siliconflow: 'bg-indigo-100 text-indigo-700 dark:bg-indigo-900/30 dark:text-indigo-400',
      ollama: 'bg-gray-100 text-gray-700 dark:bg-gray-700/60 dark:text-gray-300',
      lmstudio: 'bg-pink-100 text-pink-700 dark:bg-pink-900/30 dark:text-pink-400',
      llamacpp: 'bg-teal-100 text-teal-700 dark:bg-teal-900/30 dark:text-teal-400',
      'opencode-go': 'bg-sky-100 text-sky-700 dark:bg-sky-900/30 dark:text-sky-400',
    };
    return colors[providerId] || 'bg-gray-100 text-gray-700 dark:bg-gray-700/60 dark:text-gray-300';
  };

  // Provider metadata for Rig-backed configuration hints
  const providerHints: Record<string, { hint: string; docs?: string }> = {
    openai: { hint: '使用 OPENAI_API_KEY 环境变量或手动输入密钥' },
    anthropic: { hint: '使用 ANTHROPIC_API_KEY 环境变量或手动输入密钥' },
    google: { hint: '使用 GEMINI_API_KEY 环境变量或手动输入密钥' },
    groq: { hint: '使用 GROQ_API_KEY 环境变量或手动输入密钥' },
    deepseek: { hint: '使用 DEEPSEEK_API_KEY 环境变量或手动输入密钥' },
    zhipu: { hint: '智谱开放平台 API Key，如使用自定义网关请修改 Base URL' },
    moonshot: { hint: '月之暗面开放平台 API Key' },
    siliconflow: { hint: '硅基流动 API Key，支持多种开源模型' },
    'opencode-go': {
      hint: 'OpenCode Go 订阅（opencode.ai），Base URL 默认 https://opencode.ai/inference/go',
      docs: 'https://opencode.ai',
    },
    ollama: { hint: '本地 Ollama 服务，无需 API Key', docs: 'http://localhost:11434' },
    lmstudio: { hint: '本地 LM Studio 服务，无需 API Key', docs: 'http://localhost:1234' },
    llamacpp: {
      hint: '本地 Llama 桌面 App / llama-server，无需 API Key（默认 9931，旧版 8080）',
      docs: 'http://localhost:9931',
    },
  };

  type TabGroup = {
    label: string;
    items: { id: TabId; icon: React.ReactNode; label: string }[];
  };

  const tabGroups: TabGroup[] = [
    {
      label: '基础配置',
      items: [
        { id: 'providers', icon: <Cpu size={16} />, label: '模型提供商' },
        { id: 'conversation', icon: <MessageSquare size={16} />, label: '对话管理' },
      ],
    },
    {
      label: 'Agent 配置',
      items: [
        { id: 'prompts', icon: <FileText size={16} />, label: '提示词' },
        { id: 'runtime', icon: <Server size={16} />, label: '运行环境' },
      ],
    },
  ];

  const renderTabContent = () => {
    switch (activeTab) {
      case 'providers':
        return renderProvidersTab();
      case 'prompts':
        return renderPromptsTab();
      case 'runtime':
        return renderRuntimeTab();
      case 'conversation':
        return renderConversationTab();
    }
  };

  // ── Providers Tab ──

  function renderProvidersTab() {
    return (
      <>
        <div className="mb-4 p-4 bg-purple-50 dark:bg-purple-900/10 border border-purple-100 dark:border-purple-800/30 rounded-xl">
          <div className="flex items-center gap-2 mb-3">
            <Sparkles size={16} className="text-purple-600 dark:text-purple-400" />
            <h3 className="text-sm font-medium text-purple-900 dark:text-purple-300">默认模型</h3>
          </div>
          <div className="flex items-center gap-3">
            <Select
              value={defaultModel || undefined}
              onChange={(v) => {
                if (v) setDefaultModel(v);
              }}
              className="flex-1"
              placeholder="选择默认模型..."
              options={modelOptions.map((option) => ({
                value: option.value,
                label: `${option.label} (${option.provider})`,
              }))}
            />
            {defaultModel && (
              <span className="text-xs bg-purple-100 dark:bg-purple-900/40 text-purple-600 dark:text-purple-400 px-2 py-1 rounded-full whitespace-nowrap">
                当前:{' '}
                {modelOptions.find((option) => option.value === defaultModel)?.label || defaultModel}
              </span>
            )}
          </div>
          {modelOptions.length === 0 && (
            <p className="text-xs text-red-500 mt-2">请先配置模型提供商并刷新模型列表</p>
          )}
        </div>

        <Row $gap={16}>
          <Row.Item $width={256} $fixed>
            <div className="space-y-2">
              <div className="flex items-center justify-between px-1">
                <span className="text-[11px] font-medium uppercase tracking-wide text-gray-400 dark:text-gray-500">
                  已配置（{configuredProviders.length}）
                </span>
              </div>
              <div className="space-y-1">
                {configuredProviders.map((provider) => (
                  <button
                    key={provider.id}
                    onClick={() => handleSelectProvider(provider)}
                    className={`w-full flex items-center gap-2 px-3 py-2.5 rounded-lg text-left transition-all ${
                      selectedProvider === provider.id && !showTemplatePicker
                        ? 'bg-purple-50 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300'
                        : 'hover:bg-gray-50 dark:hover:bg-gray-700/50 text-gray-700 dark:text-gray-300'
                    }`}
                  >
                    <span
                      className={`text-xs px-2 py-0.5 rounded-full ${getProviderColor(provider.id)}`}
                    >
                      {provider.name}
                    </span>
                    {provider.is_custom && (
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-gray-100 dark:bg-gray-700 text-gray-500 dark:text-gray-400 whitespace-nowrap">
                        自定义
                      </span>
                    )}
                    <div className="flex-1" />
                    <Check size={14} className="text-green-500" />
                  </button>
                ))}
                {configuredProviders.length === 0 && (
                  <p className="px-2 py-3 text-xs text-gray-400 dark:text-gray-500">
                    尚未配置任何提供商
                  </p>
                )}
              </div>
              <button
                onClick={handleOpenTemplatePicker}
                className="w-full flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg border border-dashed border-purple-300 dark:border-purple-700 text-xs text-purple-600 dark:text-purple-400 hover:bg-purple-50 dark:hover:bg-purple-900/20 transition-colors"
              >
                <Plus size={14} />
                添加提供商
              </button>
            </div>
          </Row.Item>

          <Row.Item $scale={1}>
            {showTemplatePicker && !showAddForm && !isEditing && (
              <div className="space-y-4">
                <div>
                  <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    添加提供商
                  </h3>
                  <p className="text-xs text-gray-500 dark:text-gray-400 mt-1">
                    从预置模板快速创建，或添加任意自定义提供商（OpenAI 兼容网关等）。
                  </p>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  {templateProviders.map((template) => (
                    <button
                      key={template.id}
                      onClick={() => handleStartSetup(template)}
                      className="flex items-center gap-2 px-3 py-2.5 rounded-lg border border-gray-200 dark:border-gray-700 hover:border-purple-300 dark:hover:border-purple-700 hover:bg-purple-50/50 dark:hover:bg-purple-900/10 text-left transition-colors"
                    >
                      <span
                        className={`text-xs px-2 py-0.5 rounded-full ${getProviderColor(template.id)}`}
                      >
                        {template.name}
                      </span>
                      <div className="flex-1" />
                      <span className="text-[11px] font-mono text-gray-400 dark:text-gray-500">
                        {template.client}
                      </span>
                    </button>
                  ))}
                  <button
                    onClick={handleStartAddCustom}
                    className="flex items-center justify-center gap-1.5 px-3 py-2.5 rounded-lg border border-dashed border-purple-300 dark:border-purple-700 text-xs text-purple-600 dark:text-purple-400 hover:bg-purple-50 dark:hover:bg-purple-900/20 transition-colors"
                  >
                    <Plus size={14} />
                    自定义提供商
                  </button>
                </div>
              </div>
            )}

            {selected && selectedConfigured && !showAddForm && !isEditing && !showTemplatePicker && (
              <div className="space-y-4">
                <div className="flex items-center gap-2 flex-wrap">
                  <span
                    className={`text-sm px-3 py-1 rounded-full ${getProviderColor(selected.id)}`}
                  >
                    {selected.name}
                  </span>
                  {selected.configured ? (
                    <span className="text-xs bg-green-100 dark:bg-green-900/40 text-green-600 dark:text-green-400 px-2 py-0.5 rounded-full">
                      已配置
                    </span>
                  ) : (
                    <span className="text-xs bg-gray-100 dark:bg-gray-700 text-gray-500 dark:text-gray-400 px-2 py-0.5 rounded-full">
                      未配置
                    </span>
                  )}
                  {selected.is_custom && (
                    <span className="text-xs bg-gray-100 dark:bg-gray-700 text-gray-500 dark:text-gray-400 px-2 py-0.5 rounded-full">
                      自定义
                    </span>
                  )}
                  {selected.client && (
                    <span className="text-xs text-gray-400 dark:text-gray-500 font-mono">
                      {selected.client}
                    </span>
                  )}
                </div>

                {/* Provider-specific hint */}
                {providerHints[selected.id] && (
                  <p className="text-xs text-gray-500 dark:text-gray-400 flex items-start gap-1.5">
                    <span className="text-gray-300 dark:text-gray-600 mt-0.5">ℹ</span>
                    {providerHints[selected.id].hint}
                  </p>
                )}

                {selected.configured && (
                  <>
                    <div>
                      <div className="flex items-center justify-between mb-1">
                        <label className="text-xs text-gray-500 dark:text-gray-400">
                          已拉取的模型（{selected.available_models.length}）
                        </label>
                        <button
                          onClick={() => handleRefreshModels(selected.id)}
                          disabled={refreshingModels}
                          className="inline-flex items-center gap-1 text-xs text-purple-600 dark:text-purple-400 hover:text-purple-700 disabled:opacity-50"
                        >
                          <RefreshCw size={12} className={refreshingModels ? 'animate-spin' : ''} />
                          刷新模型
                        </button>
                      </div>
                      <div className="space-y-1 max-h-64 overflow-y-auto">
                        {selected.available_models.map((model) => (
                          <div
                            key={model.id}
                            className="flex items-center gap-2 px-3 py-1.5 rounded bg-gray-50 dark:bg-gray-700/50"
                          >
                            <span className="text-sm text-gray-700 dark:text-gray-300">
                              {model.name}
                            </span>
                            <span className="text-xs text-gray-400 dark:text-gray-500 ml-auto">
                              {model.id}
                            </span>
                            {model.context_window && (
                              <span className="text-xs text-gray-400">
                                {(model.context_window / 1000).toFixed(0)}K
                              </span>
                            )}
                          </div>
                        ))}
                        {selected.available_models.length === 0 && (
                          <p className="text-xs text-gray-400 px-3 py-1.5">
                            暂无模型，点击「刷新模型」从 provider 拉取
                          </p>
                        )}
                      </div>
                    </div>
                    <div className="flex gap-2 pt-2">
                      <button
                        onClick={() => handleStartEdit(selected)}
                        className="flex-1 bg-purple-600 hover:bg-purple-700 text-white px-4 py-2 rounded-lg text-sm transition-colors"
                      >
                        编辑配置
                      </button>
                      <button
                        onClick={async () => {
                          await removeProvider(selected.id);
                          setSelectedProvider(null);
                        }}
                        className="px-4 py-2 bg-red-50 hover:bg-red-100 text-red-600 rounded-lg text-sm transition-colors"
                      >
                        移除
                      </button>
                    </div>
                  </>
                )}

                {!selected.configured && (
                  <button
                    onClick={() => handleStartSetup(selected)}
                    className="w-full bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 text-white px-4 py-2.5 rounded-lg text-sm transition-all"
                  >
                    配置此提供商
                  </button>
                )}
              </div>
            )}

            {(showAddForm || isEditing) && (
              <div className="space-y-3">
                <div className="flex items-center gap-2 mb-1">
                  <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    {isAddingCustom
                      ? '添加自定义提供商'
                      : isEditing
                        ? `编辑 ${formName || formId}`
                        : `配置 ${formName || formId}`}
                  </h3>
                </div>

                {/* Provider hint */}
                {providerHints[formId] && (
                  <p className="text-xs text-gray-500 dark:text-gray-400">
                    {providerHints[formId].hint}
                  </p>
                )}

                <div>
                  <label className="text-xs text-gray-500 dark:text-gray-400 mb-1 block">
                    ID
                  </label>
                  {isAddingCustom ? (
                    <>
                      <input
                        type="text"
                        value={formId}
                        onChange={(e) => {
                          setFormId(e.target.value);
                          setFormIdError(null);
                        }}
                        placeholder="my-gateway"
                        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-sm font-mono text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                      />
                      {formIdError && <p className="text-xs text-red-500 mt-1">{formIdError}</p>}
                    </>
                  ) : (
                    <input
                      type="text"
                      value={formId}
                      readOnly
                      disabled
                      className="w-full bg-gray-50 dark:bg-gray-800 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-sm font-mono text-gray-500 dark:text-gray-400 cursor-not-allowed"
                    />
                  )}
                </div>

                <div>
                  <label className="text-xs text-gray-500 dark:text-gray-400 mb-1 block">
                    名称
                  </label>
                  <input
                    type="text"
                    value={formName}
                    onChange={(e) => setFormName(e.target.value)}
                    placeholder="显示名称"
                    className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-sm text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                  />
                </div>

                <div>
                  <label className="text-xs text-gray-500 dark:text-gray-400 mb-1 block">
                    协议
                  </label>
                  <Select
                    value={formClient}
                    onChange={setFormClient}
                    className="w-full"
                    options={CLIENT_KIND_OPTIONS}
                  />
                </div>

                {(isAddingCustom || isEditing || selected?.requires_api_key) && (
                  <div>
                    <label className="text-xs text-gray-500 dark:text-gray-400 mb-1 block">
                      {isEditing ? 'API Key (留空保持不变)' : 'API Key'}
                    </label>
                    <div className="relative">
                      <input
                        type={showApiKey ? 'text' : 'password'}
                        value={formApiKey}
                        onChange={(e) => setFormApiKey(e.target.value)}
                        placeholder={isEditing ? '留空保持不变' : 'sk-...'}
                        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 pr-10 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-400"
                      />
                      <button
                        onClick={() => setShowApiKey(!showApiKey)}
                        className="absolute right-3 top-1/2 -translate-y-1/2 text-gray-400 hover:text-gray-600"
                      >
                        {showApiKey ? <EyeOff size={14} /> : <Eye size={14} />}
                      </button>
                    </div>
                  </div>
                )}

                <div>
                  <label className="text-xs text-gray-500 dark:text-gray-400 mb-1 block">
                    Base URL
                  </label>
                  <input
                    type="text"
                    value={formBaseUrl}
                    onChange={(e) => setFormBaseUrl(e.target.value)}
                    placeholder={
                      selected?.base_url || 'https://api.openai.com/v1/chat/completions'
                    }
                    className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-3 py-2 text-sm font-mono text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                  />
                  {selected?.base_url && (
                    <p className="text-[11px] text-gray-400 dark:text-gray-500 mt-1">
                      默认: <span className="font-mono">{selected.base_url}</span>
                    </p>
                  )}
                </div>

                <div>
                  <div className="flex items-center justify-between mb-1">
                    <label className="text-xs text-gray-500 dark:text-gray-400">
                      {isEditing
                        ? 'Headers（已有 key 值为空，重填即整体替换；不填则保持不变）'
                        : 'Headers'}
                    </label>
                    <button
                      onClick={() => setFormHeaders((prev) => [...prev, { key: '', value: '' }])}
                      className="inline-flex items-center gap-1 text-xs text-purple-600 dark:text-purple-400 hover:text-purple-700"
                    >
                      <Plus size={12} />
                      添加 Header
                    </button>
                  </div>
                  <div className="space-y-1.5">
                    {formHeaders.map((row, idx) => (
                      <div key={idx} className="flex items-center gap-2">
                        <input
                          type="text"
                          value={row.key}
                          onChange={(e) =>
                            setFormHeaders((prev) =>
                              prev.map((r, i) => (i === idx ? { ...r, key: e.target.value } : r)),
                            )
                          }
                          placeholder="Header 名称"
                          className="flex-1 bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-2.5 py-1.5 text-xs font-mono text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                        />
                        <input
                          type="text"
                          value={row.value}
                          onChange={(e) =>
                            setFormHeaders((prev) =>
                              prev.map((r, i) =>
                                i === idx ? { ...r, value: e.target.value } : r,
                              ),
                            )
                          }
                          placeholder="Header 值"
                          className="flex-1 bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-2.5 py-1.5 text-xs font-mono text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                        />
                        <button
                          onClick={() =>
                            setFormHeaders((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="p-1.5 rounded hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-red-500"
                          title="删除"
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    ))}
                    {formHeaders.length === 0 && (
                      <p className="text-xs text-gray-400">未配置自定义请求头</p>
                    )}
                  </div>
                </div>

                <div>
                  <div className="flex items-center justify-between mb-1">
                    <label className="text-xs text-gray-500 dark:text-gray-400">
                      模型列表（{formModels.length}）
                    </label>
                    <div className="flex items-center gap-3">
                      {!isAddingCustom && formId && (
                        <button
                          onClick={handleRefreshFormModels}
                          disabled={refreshingModels}
                          className="inline-flex items-center gap-1 text-xs text-purple-600 dark:text-purple-400 hover:text-purple-700 disabled:opacity-50"
                        >
                          <RefreshCw size={12} className={refreshingModels ? 'animate-spin' : ''} />
                          刷新模型
                        </button>
                      )}
                      <button
                        onClick={() => setFormModels((prev) => [...prev, { id: '', name: '' }])}
                        className="inline-flex items-center gap-1 text-xs text-purple-600 dark:text-purple-400 hover:text-purple-700"
                      >
                        <Plus size={12} />
                        添加模型
                      </button>
                    </div>
                  </div>
                  <div className="space-y-1.5 max-h-60 overflow-y-auto">
                    {formModels.map((model, idx) => (
                      <div key={idx} className="flex items-center gap-2">
                        <input
                          type="text"
                          value={model.id}
                          onChange={(e) =>
                            setFormModels((prev) =>
                              prev.map((m, i) =>
                                i === idx ? { ...m, id: e.target.value } : m,
                              ),
                            )
                          }
                          placeholder="模型 ID"
                          className="flex-[2] bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-2.5 py-1.5 text-xs font-mono text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                        />
                        <input
                          type="text"
                          value={model.name || ''}
                          onChange={(e) =>
                            setFormModels((prev) =>
                              prev.map((m, i) => (i === idx ? { ...m, name: e.target.value } : m)),
                            )
                          }
                          placeholder="名称（可选）"
                          className="flex-1 bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-2.5 py-1.5 text-xs text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                        />
                        <input
                          type="number"
                          value={model.context_window ?? ''}
                          onChange={(e) =>
                            setFormModels((prev) =>
                              prev.map((m, i) =>
                                i === idx
                                  ? {
                                      ...m,
                                      context_window:
                                        e.target.value === ''
                                          ? undefined
                                          : Number(e.target.value),
                                    }
                                  : m,
                              ),
                            )
                          }
                          placeholder="上下文"
                          className="w-20 bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-2.5 py-1.5 text-xs text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
                        />
                        <button
                          onClick={() =>
                            setFormModels((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="p-1.5 rounded hover:bg-gray-100 dark:hover:bg-gray-700 text-gray-400 hover:text-red-500"
                          title="删除"
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    ))}
                    {formModels.length === 0 && (
                      <p className="text-xs text-gray-400 px-1">
                        暂无模型，可手动添加或保存后从 /models 拉取
                      </p>
                    )}
                  </div>
                </div>

                <p className="text-xs text-gray-400 dark:text-gray-500">
                  保存后会从 provider 的 <span className="font-mono">/models</span>{' '}
                  拉取模型清单（已有模型与手填条目保留）。
                </p>
                {saveError && (
                  <div className="p-3 bg-red-50 border border-red-200 rounded-lg text-sm text-red-700">
                    {saveError}
                  </div>
                )}
                <div className="flex gap-2 pt-2">
                  <button
                    onClick={handleSaveForm}
                    disabled={
                      showAddForm &&
                      !isAddingCustom &&
                      !!selected?.requires_api_key &&
                      !formApiKey.trim()
                    }
                    className="flex-1 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2 rounded-lg text-sm transition-all"
                  >
                    {isEditing ? '保存' : '保存配置'}
                  </button>
                  <button
                    onClick={() => {
                      setIsEditing(false);
                      setShowAddForm(false);
                      setIsAddingCustom(false);
                      if (!selectedConfigured) setSelectedProvider(null);
                      setFormIdError(null);
                      setSaveError(null);
                    }}
                    className="px-4 py-2 bg-gray-100 hover:bg-gray-200 text-gray-700 rounded-lg text-sm transition-colors"
                  >
                    取消
                  </button>
                </div>
              </div>
            )}

            {!selectedConfigured && !showAddForm && !isEditing && !showTemplatePicker && (
              <div className="flex items-center justify-center h-48 text-gray-400 dark:text-gray-500 text-sm">
                选择左侧已配置的提供商，或点击「添加提供商」从模板添加
              </div>
            )}
          </Row.Item>
        </Row>
      </>
    );
  }

  // ── Prompts Tab ──

  function renderPromptsTab() {
    return (
      <div className="space-y-6">
        <section className="space-y-3">
          <div>
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">
              会话系统提示词
            </h3>
            <p className="text-xs text-gray-500 dark:text-gray-400 mt-1">
              会话可选的系统提示词模板，存放在数据库，不随程序更新。
            </p>
          </div>
          <PromptForm />
        <div className="space-y-2">
          {systemPrompts.map((prompt) => (
            <div
              key={prompt.id}
              className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700 flex items-start gap-3"
            >
              <div className="flex-1">
                <div className="flex items-center gap-2">
                  <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    {prompt.name}
                  </h4>
                  {prompt.is_default && (
                    <span className="text-xs bg-purple-100 dark:bg-purple-900/40 text-purple-600 dark:text-purple-400 px-2 py-0.5 rounded-full">
                      默认
                    </span>
                  )}
                </div>
                <p className="text-xs text-gray-500 dark:text-gray-400 mt-1 line-clamp-2">
                  {prompt.content}
                </p>
              </div>
              <div className="flex items-center gap-1">
                {!prompt.is_default && (
                  <button
                    onClick={() => setDefaultSystemPrompt(prompt.id)}
                    className="p-1.5 rounded-lg hover:bg-gray-200 text-gray-400 hover:text-yellow-500 transition-colors"
                    title="设为默认"
                  >
                    <Star size={14} />
                  </button>
                )}
                <button
                  onClick={() => deleteSystemPrompt(prompt.id)}
                  className="p-1.5 rounded-lg hover:bg-gray-200 text-gray-400 hover:text-red-500 transition-colors"
                  title="删除"
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </div>
          ))}
        </div>
        </section>
        <PromptCatalogSection />
      </div>
    );
  }

  // ── Runtime Tab ──

  function renderRuntimeTab() {
    return (
      <div className="space-y-4">
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="flex items-center gap-2 mb-3">
            <FolderOpen size={16} className="text-gray-400" />
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">运行时安装目录</h3>
          </div>
          {editingDir ? (
            <div className="space-y-2">
              <DirectoryPicker
                value={dirValue}
                onChange={setDirValue}
                placeholder="选择运行时安装目录..."
              />
              <div className="flex gap-2">
                <button
                  onClick={async () => {
                    await setInstallDir(dirValue);
                    setEditingDir(false);
                  }}
                  className="px-3 py-1.5 bg-purple-600 hover:bg-purple-700 text-white rounded-lg text-xs transition-colors"
                >
                  保存
                </button>
                <button
                  onClick={() => setEditingDir(false)}
                  className="px-3 py-1.5 bg-gray-200 dark:bg-gray-600 hover:bg-gray-300 dark:hover:bg-gray-500 text-gray-700 dark:text-gray-300 rounded-lg text-xs transition-colors"
                >
                  取消
                </button>
              </div>
            </div>
          ) : (
            <div className="flex items-center gap-2">
              <span className="flex-1 text-xs font-mono text-gray-500 dark:text-gray-400 truncate">
                {installDir || '加载中...'}
              </span>
              <button
                onClick={() => {
                  setDirValue(installDir);
                  setEditingDir(true);
                }}
                className="text-xs text-purple-500 hover:text-purple-600 hover:underline"
              >
                修改
              </button>
            </div>
          )}
          <p className="text-[10px] text-gray-400 mt-2">
            所有内置安装的运行时将存储在此目录下，修改后需重新安装已有版本
          </p>
        </div>

        {/* Proxy configuration */}
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="flex items-center gap-2 mb-3">
            <Globe size={16} className="text-gray-400" />
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">网络代理</h3>
          </div>
          <div className="flex items-center gap-3">
            <input
              type="text"
              value={proxyUrl}
              onChange={(e) => setProxyUrl(e.target.value)}
              placeholder="HTTP 代理地址 (可选)"
              className="flex-1 px-3 py-2 bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg text-sm text-gray-900 dark:text-gray-100 placeholder-gray-400 focus:outline-none focus:ring-2 focus:ring-purple-500"
            />
            <button
              onClick={saveProxyUrl}
              disabled={proxyUrl === savedProxyUrl}
              className="px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white rounded-lg text-sm transition-all"
            >
              保存
            </button>
          </div>
          <p className="text-[11px] text-gray-400 mt-1.5">
            设置后，运行时下载将通过该代理进行。支持 http:// 和 https:// 协议。
          </p>
        </div>
      </div>
    );
  }

  // ── Conversation Tab ──

  function renderConversationTab() {
    return (
      <div className="space-y-4">
        {/* Default workspace */}
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="mb-3">
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">默认工作空间</h3>
            <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
              新建会话时自动关联的默认工作目录（基于系统自动生成，仅可修改）
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={async () => {
                try {
                  const { open } = await import('@tauri-apps/plugin-dialog');
                  const selected = await open({
                    directory: true,
                    multiple: false,
                    title: '选择默认工作空间目录',
                  });
                  if (selected) {
                    setDefaultWorkspace(selected as string);
                    localStorage.setItem('agent_default_workspace', selected as string);
                    await api.updateSettings('default_workspace', selected as string);
                    setSavedWorkspace(selected as string);
                  }
                } catch {
                  // Not in Tauri
                }
              }}
              className="flex-1 flex items-center gap-2 px-3 py-2 text-xs border border-amber-200 dark:border-amber-800 bg-amber-50/50 dark:bg-amber-900/10 text-amber-800 dark:text-amber-200 hover:border-amber-300 dark:hover:border-amber-700 rounded-lg transition-all cursor-pointer"
              title="点击修改默认工作空间目录"
            >
              <FolderOpen size={16} className="flex-shrink-0 text-amber-500" />
              <span className="truncate">{defaultWorkspace}</span>
            </button>
            <span className="text-[10px] text-gray-400 dark:text-gray-500 flex-shrink-0">
              仅可修改
            </span>
          </div>
          {savedWorkspace && (
            <p className="text-[11px] text-green-600 dark:text-green-400 mt-1.5">已保存</p>
          )}
        </div>

        {/* Auto-title */}
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="flex items-center justify-between mb-1">
            <div>
              <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">自动标题生成</h3>
              <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
                AI 自动为对话生成标题
              </p>
            </div>
            <Switch
              checked={lifecycleConfig.auto_title_enabled}
              onChange={(checked) =>
                updateLifecycleConfig({ ...lifecycleConfig, auto_title_enabled: checked })
              }
            />
          </div>
        </div>

        {/* Auto-summarization */}
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="flex items-center justify-between mb-3">
            <div>
              <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">自动摘要</h3>
              <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
                将早期消息压缩为摘要以节省上下文
              </p>
            </div>
            <Switch
              checked={lifecycleConfig.auto_summarize_enabled}
              onChange={(checked) =>
                updateLifecycleConfig({ ...lifecycleConfig, auto_summarize_enabled: checked })
              }
            />
          </div>
          {lifecycleConfig.auto_summarize_enabled && (
            <div className="flex items-center justify-between pt-3 border-t border-gray-200 dark:border-gray-600">
              <span className="text-sm text-gray-600 dark:text-gray-400">摘要触发间隔</span>
              <div className="flex items-center gap-2">
                <InputNumber
                  size="small"
                  min={5}
                  max={100}
                  value={lifecycleConfig.summarize_chunk_size}
                  onChange={(val) =>
                    val && updateLifecycleConfig({ ...lifecycleConfig, summarize_chunk_size: val })
                  }
                  className="w-20"
                />
                <span className="text-xs text-gray-400">条消息</span>
              </div>
            </div>
          )}
        </div>

        {/* Auto-archive */}
        <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
          <div className="flex items-center justify-between mb-3">
            <div>
              <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">自动归档</h3>
              <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
                将长期未更新的会话自动归档
              </p>
            </div>
            <Switch
              checked={lifecycleConfig.auto_archive_enabled}
              onChange={(checked) =>
                updateLifecycleConfig({ ...lifecycleConfig, auto_archive_enabled: checked })
              }
            />
          </div>
          {lifecycleConfig.auto_archive_enabled && (
            <div className="flex items-center justify-between pt-3 border-t border-gray-200 dark:border-gray-600">
              <span className="text-sm text-gray-600 dark:text-gray-400">归档阈值</span>
              <div className="flex items-center gap-2">
                <InputNumber
                  size="small"
                  min={1}
                  max={365}
                  value={lifecycleConfig.archive_after_days}
                  onChange={(val) =>
                    val && updateLifecycleConfig({ ...lifecycleConfig, archive_after_days: val })
                  }
                  className="w-20"
                />
                <span className="text-xs text-gray-400">天未活跃</span>
              </div>
            </div>
          )}
        </div>

        <p className="text-[11px] text-gray-400 px-1">所有配置更改会自动保存</p>
      </div>
    );
  }

  // ── Render ──

  return (
    <ManagerPageLayout
      icon={<SettingsIcon size={20} className="text-white" />}
      title="系统设置"
      subtitle="模型提供商、提示词和运行环境配置"
    >
      <Row style={{ height: '100%' }}>
        {/* Sidebar tabs — vertical with categories */}
        <Row.Item $width={176} $fixed>
          <div
            style={{ borderRight: '1px solid #e5e7eb', paddingRight: 24 }}
            className="dark:border-gray-700 h-full overflow-y-auto"
          >
            {tabGroups.map((group) => (
              <div key={group.label} className="mb-4 last:mb-0">
                <div className="text-[10px] font-semibold text-gray-400 dark:text-gray-500 uppercase tracking-wider px-3 mb-1.5">
                  {group.label}
                </div>
                <div className="space-y-0.5">
                  {group.items.map((tab) => (
                    <button
                      key={tab.id}
                      onClick={() => setActiveTab(tab.id)}
                      className={`w-full flex items-center gap-2.5 px-3 py-2 rounded-lg text-sm font-medium transition-all text-left ${
                        activeTab === tab.id
                          ? 'bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300 shadow-sm'
                          : 'text-gray-500 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-700/50 hover:text-gray-700 dark:hover:text-gray-300'
                      }`}
                    >
                      {tab.icon}
                      {tab.label}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
        </Row.Item>

        {/* Tab content */}
        <Row.Item $scale={1} style={{ paddingLeft: 24 }}>
          {renderTabContent()}
        </Row.Item>
      </Row>
    </ManagerPageLayout>
  );
}

// ── Prompt Form ──

function PromptForm() {
  const { createSystemPrompt } = useStore();
  const [name, setName] = useState('');
  const [content, setContent] = useState('');

  const handleSubmit = async () => {
    if (!name.trim() || !content.trim()) return;
    await createSystemPrompt(name, content, false);
    setName('');
    setContent('');
  };

  return (
    <div className="space-y-3 p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
      <input
        type="text"
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder="提示词名称"
        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-4 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-400"
      />
      <textarea
        value={content}
        onChange={(e) => setContent(e.target.value)}
        placeholder="系统提示词内容..."
        rows={3}
        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-4 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-400 resize-none"
      />
      <button
        onClick={handleSubmit}
        disabled={!name.trim() || !content.trim()}
        className="w-full flex items-center justify-center gap-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2.5 rounded-lg transition-all text-sm"
      >
        <Plus size={16} />
        添加提示词
      </button>
    </div>
  );
}
