import { useEffect, useState } from 'react';
import {
  Cpu,
  MessageSquare,
  FileText,
  Server,
  Settings as SettingsIcon,
} from 'lucide-react';
import { Row } from '@jelper/component';
import { useStore } from '../../store';
import { ManagerPageLayout } from '../common/ManagerPageLayout';
import { ProvidersTab } from './tabs/ProvidersTab';
import { PromptsTab } from './tabs/PromptsTab';
import { RuntimeTab } from './tabs/RuntimeTab';
import { ConversationTab } from './tabs/ConversationTab';

type TabId = 'providers' | 'prompts' | 'runtime' | 'conversation';

interface SettingsContentProps {
  /** 页面模式带侧栏与整页布局；弹窗模式只输出顶部 Tab 与内容区。 */
  mode: 'page' | 'modal';
  /** 为 true（或变化为 true）时刷新设置数据。 */
  active?: boolean;
}

/** 设置页与设置弹窗共享的内容实现：Tab 导航、数据加载与各设置面板。 */
export function SettingsContent({ mode, active = true }: SettingsContentProps) {
  const [activeTab, setActiveTab] = useState<TabId>('providers');

  const fetchProviders = useStore((s) => s.fetchProviders);
  const fetchModels = useStore((s) => s.fetchModels);
  const fetchSystemPrompts = useStore((s) => s.fetchSystemPrompts);
  const fetchInstallDir = useStore((s) => s.fetchInstallDir);
  const fetchLifecycleConfig = useStore((s) => s.fetchLifecycleConfig);

  // 依赖完整（含 active 与各加载函数），避免弹窗重开时读取旧闭包。
  useEffect(() => {
    if (!active) return;
    void fetchProviders();
    void fetchModels();
    void fetchSystemPrompts();
    void fetchInstallDir();
    void fetchLifecycleConfig();
  }, [active, fetchProviders, fetchModels, fetchSystemPrompts, fetchInstallDir, fetchLifecycleConfig]);

  const tabGroups: {
    label: string;
    items: { id: TabId; icon: React.ReactNode; label: string }[];
  }[] = [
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
        return <ProvidersTab />;
      case 'prompts':
        return <PromptsTab />;
      case 'runtime':
        return <RuntimeTab />;
      case 'conversation':
        return <ConversationTab />;
    }
  };

  if (mode === 'modal') {
    const tabs = tabGroups.flatMap((group) => group.items);
    return (
      <>
        <div className="flex border-b border-gray-100 dark:border-gray-700 px-5">
          {tabs.map((tab) => (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              className={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-all border-b-2 ${
                activeTab === tab.id
                  ? 'text-purple-600 dark:text-purple-400 border-purple-600 dark:border-purple-400'
                  : 'text-gray-500 dark:text-gray-400 border-transparent hover:text-gray-700 dark:hover:text-gray-300'
              }`}
            >
              {tab.icon}
              {tab.label}
            </button>
          ))}
        </div>
        <div className="flex-1 overflow-y-auto p-5 dark:text-gray-300">{renderTabContent()}</div>
      </>
    );
  }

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

        <Row.Item $scale={1} style={{ paddingLeft: 24 }}>
          {renderTabContent()}
        </Row.Item>
      </Row>
    </ManagerPageLayout>
  );
}
