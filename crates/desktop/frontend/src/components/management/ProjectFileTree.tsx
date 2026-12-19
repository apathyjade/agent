import { useCallback, useEffect, useState } from 'react';
import { ChevronDown, ChevronRight, File, Folder, FolderOpen } from 'lucide-react';
import { useStore } from '../../store';
import * as mgmt from '../../api/management';
import type { ProjectTreeNode, ProjectFileContent, ProjectFileMatch } from '../../types';

/** 递归渲染单个树节点，目录可展开/折叠，文件点击预览。 */
function TreeNodeRow({
  node,
  depth,
  expanded,
  selectedPath,
  onToggle,
  onSelect,
}: {
  node: ProjectTreeNode;
  depth: number;
  expanded: Set<string>;
  selectedPath: string | null;
  onToggle: (path: string) => void;
  onSelect: (path: string) => void;
}) {
  const isOpen = expanded.has(node.path);
  const padding = { paddingLeft: `${depth * 12 + 4}px` };

  if (node.is_dir) {
    return (
      <div>
        <button
          type="button"
          onClick={() => onToggle(node.path)}
          style={padding}
          className="flex w-full items-center gap-1 rounded px-1 py-0.5 text-left text-sm text-gray-700 hover:bg-gray-100 dark:text-gray-200 dark:hover:bg-gray-800"
        >
          {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
          {isOpen ? <FolderOpen size={14} /> : <Folder size={14} />}
          <span className="truncate">{node.name}</span>
        </button>
        {isOpen &&
          node.children.map((child) => (
            <TreeNodeRow
              key={child.path}
              node={child}
              depth={depth + 1}
              expanded={expanded}
              selectedPath={selectedPath}
              onToggle={onToggle}
              onSelect={onSelect}
            />
          ))}
      </div>
    );
  }

  const selected = selectedPath === node.path;
  return (
    <button
      type="button"
      onClick={() => onSelect(node.path)}
      style={padding}
      className={`flex w-full items-center gap-1 rounded px-1 py-0.5 text-left text-sm ${
        selected
          ? 'bg-blue-50 text-blue-700 dark:bg-blue-900/30 dark:text-blue-300'
          : 'text-gray-700 hover:bg-gray-100 dark:text-gray-200 dark:hover:bg-gray-800'
      }`}
    >
      <File size={14} />
      <span className="truncate">{node.name}</span>
    </button>
  );
}

/** 右侧「文件」页：项目目录树 + 文件名搜索 + 文件预览。 */
export function ProjectFileTree() {
  const activeProjectId = useStore((s) => s.activeProjectId);

  const [tree, setTree] = useState<ProjectTreeNode[]>([]);
  const [treeLoading, setTreeLoading] = useState(false);
  const [treeError, setTreeError] = useState<string | null>(null);

  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [selectedPath, setSelectedPath] = useState<string | null>(null);

  const [content, setContent] = useState<ProjectFileContent | null>(null);
  const [contentLoading, setContentLoading] = useState(false);
  const [contentError, setContentError] = useState<string | null>(null);

  const [query, setQuery] = useState('');
  const [results, setResults] = useState<ProjectFileMatch[] | null>(null);
  const [searching, setSearching] = useState(false);

  // 项目切换或挂载时拉取文件树，默认展开一层目录
  useEffect(() => {
    if (!activeProjectId) {
      setTree([]);
      setTreeError(null);
      setSelectedPath(null);
      setContent(null);
      return;
    }

    let cancelled = false;
    setTreeLoading(true);
    setTreeError(null);
    setSelectedPath(null);
    setContent(null);
    setContentError(null);
    setQuery('');
    setResults(null);

    mgmt
      .getProjectTree(activeProjectId)
      .then((nodes) => {
        if (cancelled) return;
        setTree(nodes);
        setExpanded(new Set(nodes.filter((n) => n.is_dir).map((n) => n.path)));
      })
      .catch((err) => {
        if (!cancelled) setTreeError(String(err));
      })
      .finally(() => {
        if (!cancelled) setTreeLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [activeProjectId]);

  // 搜索防抖 250ms，清空后回到树视图
  useEffect(() => {
    if (!activeProjectId) return;
    const keyword = query.trim();
    if (!keyword) {
      setResults(null);
      setSearching(false);
      return;
    }

    let cancelled = false;
    setSearching(true);
    const timer = setTimeout(() => {
      mgmt
        .searchProjectFiles(activeProjectId, keyword)
        .then((matches) => {
          if (!cancelled) setResults(matches);
        })
        .catch(() => {
          if (!cancelled) setResults([]);
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 250);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, activeProjectId]);

  const openFile = useCallback(
    async (path: string) => {
      if (!activeProjectId) return;
      setSelectedPath(path);
      setContentLoading(true);
      setContentError(null);
      try {
        const file = await mgmt.readProjectFile(activeProjectId, path);
        setContent(file);
      } catch (err) {
        setContent(null);
        setContentError(String(err));
      } finally {
        setContentLoading(false);
      }
    },
    [activeProjectId],
  );

  const toggleDir = useCallback((path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  const searchMode = query.trim().length > 0;

  if (!activeProjectId) {
    return <div className="p-3 text-sm text-gray-500">未选择项目</div>;
  }

  return (
    <div className="flex h-full flex-col gap-2 p-2">
      <input
        type="text"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="搜索文件名"
        className="w-full rounded border border-gray-300 bg-white px-2 py-1 text-sm outline-none focus:border-blue-400 dark:border-gray-700 dark:bg-gray-900 dark:text-gray-100"
      />

      <div className="min-h-0 flex-1 overflow-auto">
        {searchMode ? (
          <div>
            {searching && results === null && (
              <div className="px-1 py-2 text-sm text-gray-500">搜索中…</div>
            )}
            {results !== null && results.length === 0 && (
              <div className="px-1 py-2 text-sm text-gray-500">没有匹配的文件</div>
            )}
            {results !== null &&
              results.map((match) => (
                <button
                  key={match.path}
                  type="button"
                  onClick={() => {
                    if (match.is_dir) setQuery(match.path);
                    else void openFile(match.path);
                  }}
                  className="flex w-full flex-col items-start rounded px-1 py-1 text-left hover:bg-gray-100 dark:hover:bg-gray-800"
                >
                  <span className="flex items-center gap-1 text-sm text-gray-700 dark:text-gray-200">
                    {match.is_dir ? <Folder size={14} /> : <File size={14} />}
                    {match.name}
                  </span>
                  <span className="truncate text-xs text-gray-400">{match.path}</span>
                </button>
              ))}
          </div>
        ) : treeLoading ? (
          <div className="px-1 py-2 text-sm text-gray-500">加载中…</div>
        ) : treeError ? (
          <div className="px-1 py-2 text-sm text-red-500">加载失败：{treeError}</div>
        ) : tree.length === 0 ? (
          <div className="px-1 py-2 text-sm text-gray-500">当前项目没有可显示的文件</div>
        ) : (
          tree.map((node) => (
            <TreeNodeRow
              key={node.path}
              node={node}
              depth={0}
              expanded={expanded}
              selectedPath={selectedPath}
              onToggle={toggleDir}
              onSelect={(path) => void openFile(path)}
            />
          ))
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-auto border-t border-gray-200 pt-2 dark:border-gray-800">
        {contentLoading ? (
          <div className="px-1 py-2 text-sm text-gray-500">读取中…</div>
        ) : contentError ? (
          <div className="px-1 py-2 text-sm text-red-500">读取失败：{contentError}</div>
        ) : !content ? (
          <div className="px-1 py-2 text-sm text-gray-500">选择一个文件以预览内容</div>
        ) : (
          <div>
            <div className="mb-1 truncate px-1 text-xs text-gray-400">{content.path}</div>
            {content.binary ? (
              <div className="px-1 py-2 text-sm text-gray-500">二进制文件，无法预览</div>
            ) : (
              <>
                {content.truncated && (
                  <div className="mb-1 px-1 text-xs text-amber-600">已截断，仅显示前 256KB</div>
                )}
                <pre
                  data-testid="file-preview"
                  className="overflow-auto whitespace-pre-wrap break-all font-mono text-xs text-gray-800 dark:text-gray-200"
                >
                  {content.content.length === 0 ? (
                    <span className="text-gray-400">（空文件）</span>
                  ) : (
                    content.content.split('\n').map((line, index) => (
                      <div key={index} className="flex">
                        <span className="mr-2 inline-block w-10 shrink-0 select-none text-right text-gray-400">
                          {index + 1}
                        </span>
                        <span className="whitespace-pre-wrap">{line}</span>
                      </div>
                    ))
                  )}
                </pre>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
