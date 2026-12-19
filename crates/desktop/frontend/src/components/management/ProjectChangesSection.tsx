import { useCallback, useEffect, useMemo, useState } from 'react';
import { ChevronDown, ChevronRight, RefreshCw } from 'lucide-react';
import { useStore } from '../../store';
import * as mgmt from '../../api/management';
import type { ProjectFileChange, ProjectFilePair } from '../../types';
import { DiffViewer } from './DiffViewer';

/** 文件状态徽标样式：新增绿 / 修改琥珀 / 删除红 / 重命名蓝 / 未跟踪与类型变更灰。 */
const statusStyles: Record<string, { label: string; className: string }> = {
  added: {
    label: '新增',
    className: 'text-green-600 bg-green-50 dark:bg-green-900/20 dark:text-green-400',
  },
  modified: {
    label: '修改',
    className: 'text-amber-600 bg-amber-50 dark:bg-amber-900/20 dark:text-amber-400',
  },
  deleted: {
    label: '删除',
    className: 'text-red-600 bg-red-50 dark:bg-red-900/20 dark:text-red-400',
  },
  renamed: {
    label: '重命名',
    className: 'text-blue-600 bg-blue-50 dark:bg-blue-900/20 dark:text-blue-400',
  },
  untracked: {
    label: '未跟踪',
    className: 'text-gray-500 bg-gray-50 dark:bg-gray-800 dark:text-gray-400',
  },
  typechange: {
    label: '类型变更',
    className: 'text-gray-500 bg-gray-50 dark:bg-gray-800 dark:text-gray-400',
  },
};

interface FileNode {
  type: 'file';
  name: string;
  path: string;
  change: ProjectFileChange;
}

interface DirNode {
  type: 'dir';
  name: string;
  path: string;
  children: TreeNode[];
  additions: number;
  deletions: number;
}

type TreeNode = FileNode | DirNode;

/** 目录树的中间结构，便于自底向上聚合增删行数。 */
interface InternalDir {
  name: string;
  path: string;
  dirs: Map<string, InternalDir>;
  files: FileNode[];
}

/** 把扁平的 path 列表按 `/` 分段构造成嵌套目录树。 */
function buildFileTree(changes: ProjectFileChange[]): TreeNode[] {
  const root: InternalDir = { name: '', path: '', dirs: new Map(), files: [] };

  for (const change of changes) {
    const segments = change.path.split('/').filter(Boolean);
    if (segments.length === 0) continue;
    let current = root;
    for (let i = 0; i < segments.length - 1; i += 1) {
      const name = segments[i];
      const path = segments.slice(0, i + 1).join('/');
      let child = current.dirs.get(name);
      if (!child) {
        child = { name, path, dirs: new Map(), files: [] };
        current.dirs.set(name, child);
      }
      current = child;
    }
    current.files.push({
      type: 'file',
      name: segments[segments.length - 1],
      path: change.path,
      change,
    });
  }

  const convert = (
    dir: InternalDir,
  ): { nodes: TreeNode[]; additions: number; deletions: number } => {
    const nodes: TreeNode[] = [];
    let additions = 0;
    let deletions = 0;

    for (const child of dir.dirs.values()) {
      const converted = convert(child);
      nodes.push({
        type: 'dir',
        name: child.name,
        path: child.path,
        children: converted.nodes,
        additions: converted.additions,
        deletions: converted.deletions,
      });
      additions += converted.additions;
      deletions += converted.deletions;
    }

    for (const file of dir.files) {
      nodes.push(file);
      additions += file.change.additions;
      deletions += file.change.deletions;
    }

    return { nodes, additions, deletions };
  };

  return convert(root).nodes;
}

/** 右侧区块：项目改动文件目录树与按需展开的行内 diff。 */
export function ProjectChangesSection() {
  const activeProjectId = useStore((s) => s.activeProjectId);
  const [changes, setChanges] = useState<ProjectFileChange[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expandedPath, setExpandedPath] = useState<string | null>(null);
  const [collapsedDirs, setCollapsedDirs] = useState<Set<string>>(new Set());
  const [pairCache, setPairCache] = useState<Record<string, ProjectFilePair>>({});
  const [diffLoading, setDiffLoading] = useState<string | null>(null);
  const [diffError, setDiffError] = useState<{ path: string; message: string } | null>(null);

  const loadChanges = useCallback(async (projectId: string) => {
    setLoading(true);
    setError(null);
    try {
      const list = await mgmt.getProjectChanges(projectId);
      setChanges(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!activeProjectId) {
      setChanges([]);
      setError(null);
      setExpandedPath(null);
      return;
    }
    setChanges([]);
    setExpandedPath(null);
    setCollapsedDirs(new Set());
    setPairCache({});
    void loadChanges(activeProjectId);
  }, [activeProjectId, loadChanges]);

  const loadPair = useCallback(async (projectId: string, path: string) => {
    setDiffLoading(path);
    setDiffError(null);
    try {
      const pair = await mgmt.getProjectFilePair(projectId, path);
      setPairCache((prev) => ({ ...prev, [path]: pair }));
    } catch (err) {
      setDiffError({ path, message: err instanceof Error ? err.message : String(err) });
    } finally {
      setDiffLoading(null);
    }
  }, []);

  const tree = useMemo(
    () => buildFileTree([...changes].sort((a, b) => a.path.localeCompare(b.path))),
    [changes],
  );

  const handleToggleFile = (path: string) => {
    if (expandedPath === path) {
      setExpandedPath(null);
      return;
    }
    setExpandedPath(path);
    setDiffError(null);
    if (activeProjectId && !(path in pairCache)) {
      void loadPair(activeProjectId, path);
    }
  };

  const toggleDir = (path: string) => {
    setCollapsedDirs((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const renderNode = (node: TreeNode, level: number) => {
    const indent = { paddingLeft: `${level * 10}px` };

    if (node.type === 'dir') {
      const collapsed = collapsedDirs.has(node.path);
      return (
        <div key={`dir-${node.path}`}>
          <button
            type="button"
            onClick={() => toggleDir(node.path)}
            className="w-full flex items-center gap-1 py-0.5 text-left hover:bg-gray-50 dark:hover:bg-gray-800/50 rounded"
            style={indent}
          >
            {collapsed ? <ChevronRight size={10} /> : <ChevronDown size={10} />}
            <span
              className="min-w-0 flex-1 text-xs text-gray-700 dark:text-gray-200 truncate"
              title={node.path}
            >
              {node.name}
            </span>
            <span className="flex-shrink-0 text-[10px] text-gray-400 dark:text-gray-500">
              +{node.additions} -{node.deletions}
            </span>
          </button>
          {!collapsed && node.children.map((child) => renderNode(child, level + 1))}
        </div>
      );
    }

    const change = node.change;
    const style = statusStyles[change.status] ?? statusStyles.modified;
    const isExpanded = expandedPath === change.path;
    const pair = pairCache[change.path];

    return (
      <div key={`file-${change.path}`}>
        <button
          type="button"
          onClick={() => handleToggleFile(change.path)}
          className="w-full flex items-center gap-1.5 py-0.5 text-left hover:bg-gray-50 dark:hover:bg-gray-800/50 rounded"
          style={indent}
        >
          <span className={`flex-shrink-0 text-[9px] px-1 py-0.5 rounded ${style.className}`}>
            {style.label}
          </span>
          <span className="flex-shrink-0 text-[10px] text-gray-400 dark:text-gray-500">
            +{change.additions} -{change.deletions}
          </span>
          <span
            className="min-w-0 flex-1 text-xs text-gray-700 dark:text-gray-200 truncate"
            title={change.path}
          >
            {node.name}
          </span>
        </button>

        {isExpanded && (
          <div className="mt-1 mb-1 rounded border border-gray-100 dark:border-gray-800 bg-gray-50/60 dark:bg-gray-900/60 overflow-x-auto">
            {diffLoading === change.path && (
              <p className="px-2 py-1 text-[11px] text-gray-400 dark:text-gray-500">加载中…</p>
            )}
            {!diffLoading && diffError?.path === change.path && (
              <div className="px-2 py-1 text-[11px] text-red-500">
                <span>加载失败：{diffError.message}</span>
                <button
                  type="button"
                  onClick={() => activeProjectId && void loadPair(activeProjectId, change.path)}
                  className="ml-1 underline"
                >
                  重试
                </button>
              </div>
            )}
            {!diffLoading && !diffError && pair !== undefined && (
              <DiffViewer path={change.path} pair={pair} />
            )}
          </div>
        )}
      </div>
    );
  };

  return (
    <section>
      <div className="flex items-center justify-between mb-1">
        <h3 className="text-[11px] font-semibold text-gray-400 dark:text-gray-500">
          改动{changes.length > 0 ? ` · ${changes.length}` : ''}
        </h3>
        <button
          type="button"
          onClick={() => activeProjectId && void loadChanges(activeProjectId)}
          title="刷新改动"
          className="p-0.5 rounded text-gray-400 dark:text-gray-500 hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors"
        >
          <RefreshCw size={12} />
        </button>
      </div>

      {loading && <p className="text-[11px] text-gray-400 dark:text-gray-500">加载中…</p>}
      {!loading && error && <p className="text-[11px] text-red-500">加载失败：{error}</p>}
      {!loading && !error && changes.length === 0 && (
        <p className="text-[11px] text-gray-400 dark:text-gray-500">无改动</p>
      )}

      {!loading && !error && tree.map((node) => renderNode(node, 0))}
    </section>
  );
}
