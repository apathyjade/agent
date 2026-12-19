import { useEffect, useState } from 'react';
import { FolderOpen } from 'lucide-react';
import { Switch, InputNumber } from 'antd';
import { useStore } from '../../../store';
import * as api from '../../../api/tauri';

/**
 * 默认工作空间：按系统生成占位默认值（~ 或 %USERPROFILE%）。
 * 未设置时不把占位值写回后端，由后端使用应用数据目录兜底。
 */
function getDefaultWorkspacePath(): string {
  const ua = navigator.platform.toLowerCase();
  if (ua.includes('win')) return '%USERPROFILE%\\Code';
  return '~/Code';
}

async function getSetting(key: string): Promise<string | null> {
  try {
    const settings = await api.getSettings();
    return settings[key] || null;
  } catch {
    return null;
  }
}

/** 对话管理 Tab：默认工作空间与自动生命周期配置。 */
export function ConversationTab() {
  const lifecycleConfig = useStore((s) => s.lifecycleConfig);
  const updateLifecycleConfig = useStore((s) => s.updateLifecycleConfig);

  const [defaultWorkspace, setDefaultWorkspace] = useState('');
  const [savedWorkspace, setSavedWorkspace] = useState('');

  useEffect(() => {
    let cancelled = false;
    void getSetting('default_workspace').then((val) => {
      if (cancelled) return;
      const resolved = val || getDefaultWorkspacePath();
      setDefaultWorkspace(resolved);
      setSavedWorkspace(resolved);
      localStorage.setItem('agent_default_workspace', resolved);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const handlePickWorkspace = async () => {
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const selected = await open({
        directory: true,
        multiple: false,
        title: '选择默认工作空间目录',
      });
      if (selected) {
        const path = selected as string;
        setDefaultWorkspace(path);
        localStorage.setItem('agent_default_workspace', path);
        await api.updateSettings('default_workspace', path);
        setSavedWorkspace(path);
      }
    } catch {
      // Not in Tauri
    }
  };

  return (
    <div className="space-y-4">
      <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
        <div className="mb-3">
          <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">默认工作空间</h3>
          <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">
            新建会话时自动关联的默认工作目录（基于系统自动生成，仅可修改）
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={handlePickWorkspace}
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

      <div className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
        <div className="flex items-center justify-between mb-1">
          <div>
            <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">自动标题生成</h3>
            <p className="text-xs text-gray-500 dark:text-gray-400 mt-0.5">AI 自动为对话生成标题</p>
          </div>
          <Switch
            checked={lifecycleConfig.auto_title_enabled}
            onChange={(checked) =>
              updateLifecycleConfig({ ...lifecycleConfig, auto_title_enabled: checked })
            }
          />
        </div>
      </div>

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
