import { useEffect, useState } from 'react';
import { FolderOpen, Globe } from 'lucide-react';
import { useStore } from '../../../store';
import * as api from '../../../api/tauri';
import { DirectoryPicker } from '../../common/DirectoryPicker';

async function getSetting(key: string): Promise<string | null> {
  try {
    const settings = await api.getSettings();
    return settings[key] || null;
  } catch {
    return null;
  }
}

/** 运行环境 Tab：运行时安装目录与网络代理。 */
export function RuntimeTab() {
  const installDir = useStore((s) => s.installDir);
  const setInstallDir = useStore((s) => s.setInstallDir);

  const [editingDir, setEditingDir] = useState(false);
  const [dirValue, setDirValue] = useState('');
  const [proxyUrl, setProxyUrl] = useState('');
  const [savedProxyUrl, setSavedProxyUrl] = useState('');

  useEffect(() => {
    let cancelled = false;
    void getSetting('download_proxy').then((val) => {
      if (cancelled) return;
      setProxyUrl(val || '');
      setSavedProxyUrl(val || '');
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const saveProxyUrl = async () => {
    try {
      await api.updateSettings('download_proxy', proxyUrl);
      setSavedProxyUrl(proxyUrl);
    } catch {
      // ignore
    }
  };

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
