import { useState, useEffect, useCallback } from 'react';
import { Plus, Trash2, MessageSquare, Kanban, X, RotateCcw } from 'lucide-react';
import { Popconfirm, Dropdown } from 'antd';
import { Col } from '@jelper/component';
import { useStore } from '../../store';
import * as mgmt from '../../api/management';
import { getSessionDeleteRisk } from '../../api/session';
import type { Project, SessionDeleteRisk, SessionSummary } from '../../types';

export function Sidebar() {
  const sessions = useStore((s) => s.sessions);
  const currentSession = useStore((s) => s.currentSession);
  const selectSession = useStore((s) => s.selectSession);
  const deleteSession = useStore((s) => s.deleteSession);
  const updateSessionTitle = useStore((s) => s.updateSessionTitle);
  const archiveSession = useStore((s) => s.archiveSession);
  const unarchiveSession = useStore((s) => s.unarchiveSession);
  const activeProjectId = useStore((s) => s.activeProjectId);
  const setActiveProjectId = useStore((s) => s.setActiveProjectId);
  const projects = useStore((s) => s.projects);
  const fetchProjects = useStore((s) => s.fetchProjects);

  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingTitle, setEditingTitle] = useState('');

  const [showArchived, setShowArchived] = useState(false);

  const [deleteTargetId, setDeleteTargetId] = useState<string | null>(null);
  const [deleteRisk, setDeleteRisk] = useState<SessionDeleteRisk | null>(null);
  const [deleteOpen, setDeleteOpen] = useState(false);

  const handleOpenDelete = async (id: string) => {
    let risk: SessionDeleteRisk | null = null;
    try {
      risk = await getSessionDeleteRisk(id);
    } catch {
      risk = null;
    }
    setDeleteTargetId(id);
    setDeleteRisk(risk);
    setDeleteOpen(true);
  };

  const handleConfirmDelete = async (id: string) => {
    const hasRisk =
      !!deleteRisk && (deleteRisk.dirty_files.length > 0 || deleteRisk.unmerged_commits > 0);
    await deleteSession(id, hasRisk);
    setDeleteOpen(false);
    setDeleteTargetId(null);
    setDeleteRisk(null);
  };

  useEffect(() => {
    (async () => {
      try {
        const list = await fetchProjects();
        if (list.length > 0) {
          const sorted = [...list].sort(
            (a, b) => new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime(),
          );
          const latest = sorted[0];
          setActiveProjectId(latest.id);
          const store = useStore.getState();
          const recent = store.sessions
            .filter((s: SessionSummary) => s.project_id === latest.id && !s.archived)
            .sort(
              (a: SessionSummary, b: SessionSummary) =>
                new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime(),
            )[0];
          if (recent) {
            store.selectSession(recent.id);
          } else {
            store.setPendingProjectId(latest.id);
          }
        }
      } catch {}
    })();
  }, [fetchProjects]);

  const filteredSessions = sessions.filter(
    (s) => s.kind !== 'subagent' && (showArchived ? s.archived : !s.archived),
  );

  const sessionsByProject = new Map<string | null, SessionSummary[]>();
  for (const sess of filteredSessions) {
    const pid = sess.project_id ?? null;
    if (!sessionsByProject.has(pid)) {
      sessionsByProject.set(pid, []);
    }
    sessionsByProject.get(pid)!.push(sess);
  }
  for (const [, sessList] of sessionsByProject) {
    sessList.sort((a, b) => new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime());
  }

  const projectMap = new Map(projects.map((p) => [p.id, p]));

  const projectIds = [...projects]
    .sort((a, b) => {
      if (a.id === activeProjectId) return -1;
      if (b.id === activeProjectId) return 1;
      return new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime();
    })
    .map((p) => p.id);

  const hasSessionsWithoutProject =
    sessionsByProject.has(null) && sessionsByProject.get(null)!.length > 0;

  const handleStartEdit = (sess: { id: string; title: string }) => {
    setEditingId(sess.id);
    setEditingTitle(sess.title);
  };

  const handleSaveEdit = async () => {
    if (editingId && editingTitle.trim()) {
      await updateSessionTitle(editingId, editingTitle);
    }
    setEditingId(null);
    setEditingTitle('');
  };

  const handleNewChat = async () => {
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const selected = await open({ directory: true, multiple: false, title: '打开项目目录' });
      if (!selected) return;
      const folderPath = selected as string;

      const existing = projects.find((p) => p.path === folderPath);
      if (existing) {
        setActiveProjectId(existing.id);
        const recent = getMostRecentSession(existing.id);
        if (recent) {
          useStore.getState().selectSession(recent.id);
        } else {
          useStore.getState().setPendingProjectId(existing.id);
          useStore.getState().setCurrentView('chat');
          useStore.getState().newChat();
        }
        return;
      }

      const folderName =
        folderPath
          .replace(/[\\/]$/, '')
          .split(/[\\/]/)
          .pop() || 'New Project';
      const project = await mgmt.createProject(folderName, folderPath);
      await fetchProjects();
      setActiveProjectId(project.id);
      useStore.getState().setPendingProjectId(project.id);
      useStore.getState().setCurrentView('chat');
      useStore.getState().newChat();
    } catch {}
  };

  const handleCreateSession = async (projectId?: string) => {
    if (projectId) setActiveProjectId(projectId);
    useStore.getState().setPendingProjectId(projectId ?? null);
    useStore.getState().setCurrentView('chat');
    useStore.getState().newChat();
  };

  const getMostRecentSession = useCallback(
    (projectId: string): SessionSummary | undefined => {
      return sessions
        .filter((s) => s.project_id === projectId && !s.archived && s.kind !== 'subagent')
        .sort((a, b) => new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime())[0];
    },
    [sessions],
  );

  const handleDeleteProject = async (projectId: string) => {
    try {
      await mgmt.deleteProject(projectId);
      await fetchProjects();
    } catch (err) {
      console.error('Failed to delete project:', err);
    }
  };

  const renderSessionItem = (sess: SessionSummary) => (
    <div
      key={sess.id}
      className={`sess${currentSession?.id === sess.id ? ' active' : ''}`}
      onClick={() => selectSession(sess.id)}
      onDoubleClick={() => handleStartEdit(sess)}
    >
      {editingId === sess.id ? (
        <input
          type="text"
          value={editingTitle}
          onChange={(e) => setEditingTitle(e.target.value)}
          onBlur={handleSaveEdit}
          onKeyDown={(e) => e.key === 'Enter' && handleSaveEdit()}
          autoFocus
        />
      ) : (
        <span className="title">{sess.title}</span>
      )}
      <div className="actions" onClick={(e) => e.stopPropagation()}>
        {showArchived ? (
          <>
            <button title="恢复" onClick={() => void unarchiveSession(sess.id)}>
              <RotateCcw size={14} />
            </button>
            <Popconfirm
              open={deleteOpen && deleteTargetId === sess.id}
              onOpenChange={(open) => {
                if (!open) {
                  setDeleteOpen(false);
                  setDeleteTargetId(null);
                  setDeleteRisk(null);
                }
              }}
              title="确认删除此会话？"
              description={
                deleteRisk &&
                (deleteRisk.dirty_files.length > 0 || deleteRisk.unmerged_commits > 0) ? (
                  <div className="space-y-1 text-xs">
                    {deleteRisk.dirty_files.length > 0 && (
                      <ul className="max-h-24 overflow-y-auto list-disc pl-4">
                        {deleteRisk.dirty_files.map((file) => (
                          <li key={file}>{file}</li>
                        ))}
                      </ul>
                    )}
                    {deleteRisk.unmerged_commits > 0 && (
                      <div>将丢失 {deleteRisk.unmerged_commits} 个未合并提交。</div>
                    )}
                  </div>
                ) : undefined
              }
              onConfirm={() => handleConfirmDelete(sess.id)}
              okText={
                deleteRisk &&
                (deleteRisk.dirty_files.length > 0 || deleteRisk.unmerged_commits > 0)
                  ? '仍要放弃'
                  : '确认删除'
              }
              cancelText="取消"
              placement="right"
              okButtonProps={{ danger: true, size: 'small' }}
              cancelButtonProps={{ size: 'small' }}
            >
              <button title="删除" onClick={() => void handleOpenDelete(sess.id)}>
                <X size={14} />
              </button>
            </Popconfirm>
          </>
        ) : (
          <Popconfirm
            title="归档并合并此会话？"
            description="会提交会话改动并合并回锚点分支。"
            onConfirm={() => archiveSession(sess.id)}
            okText="确认"
            cancelText="取消"
            placement="right"
            okButtonProps={{ danger: true, size: 'small' }}
            cancelButtonProps={{ size: 'small' }}
          >
            <button title="删除">
              <X size={14} />
            </button>
          </Popconfirm>
        )}
      </div>
    </div>
  );

  const renderProject = (project: Project) => {
    const projectSessions = sessionsByProject.get(project.id) ?? [];

    return (
      <div key={project.id} className="mb-2">
        <Dropdown
          menu={{
            items: [
              {
                key: 'new-session',
                icon: <MessageSquare size={14} />,
                label: '新建会话',
                onClick: (e) => {
                  e.domEvent.stopPropagation();
                  handleCreateSession(project.id);
                },
              },
              { type: 'divider' },
              {
                key: 'delete',
                icon: <Trash2 size={14} />,
                label: '删除项目',
                danger: true,
                onClick: (e) => {
                  e.domEvent.stopPropagation();
                  handleDeleteProject(project.id);
                },
              },
            ],
            style: { minWidth: 140 },
          }}
          trigger={['contextMenu']}
          placement="rightTop"
        >
          <div
            className={`project${activeProjectId === project.id ? ' active' : ''}`}
            onClick={() => setActiveProjectId(project.id)}
          >
            <span className="title">{project.name}</span>
            <span className="path">{project.path}</span>
          </div>
        </Dropdown>

        <div className="sessions">{projectSessions.map(renderSessionItem)}</div>
      </div>
    );
  };

  const hasAnyContent = projectIds.length > 0 || hasSessionsWithoutProject;
  const emptyLabel = showArchived ? '没有已归档的项目' : '暂无项目';

  return (
    <>
      <style>{`
        @keyframes projectSlideIn {
          from { opacity: 0.5; transform: translateY(-10px); }
          to   { opacity: 1; transform: translateY(0); }
        }
        .animate-project-active {
          animation: projectSlideIn 0.25s ease-out;
        }
      `}</style>
      <Col className="h-full bg-white dark:bg-gray-800/70 border-r border-purple-100/50 dark:border-purple-900/30 transition-colors backdrop-blur-sm">
        <Col.Item $scale={1}>
          <div className="overflow-y-auto h-full px-2 flex flex-col">
            <div className="flex items-center gap-1 px-3 py-2">
              <button
                onClick={() => setShowArchived(false)}
                className={`text-xs px-2.5 py-1 rounded-lg font-medium transition-all ${
                  !showArchived
                    ? 'bg-purple-100 dark:bg-purple-900/40 text-purple-700 dark:text-purple-300'
                    : 'text-gray-400 dark:text-gray-500 hover:text-gray-600 dark:hover:text-gray-400'
                }`}
              >
                项目
              </button>
              <button
                onClick={() => setShowArchived(true)}
                className={`text-xs px-2.5 py-1 rounded-lg font-medium transition-all ${
                  showArchived
                    ? 'bg-purple-100 dark:bg-purple-900/40 text-purple-700 dark:text-purple-300'
                    : 'text-gray-400 dark:text-gray-500 hover:text-gray-600 dark:hover:text-gray-400'
                }`}
              >
                已归档
              </button>
            </div>

            {!hasAnyContent && (
              <div className="flex flex-col items-center justify-center py-12 px-4 text-center">
                <Kanban size={32} className="text-gray-300 dark:text-gray-600 mb-3" />
                <p className="text-sm text-gray-400 dark:text-gray-500 mb-1">{emptyLabel}</p>
                <p className="text-xs text-gray-300 dark:text-gray-600">点击下方按钮打开项目</p>
              </div>
            )}

            {activeProjectId && projectMap.has(activeProjectId) && (
              <div key={activeProjectId} className="mb-2 animate-project-active">
                {renderProject(projectMap.get(activeProjectId)!)}
              </div>
            )}

            {projectIds.filter((pid) => pid !== activeProjectId).length > 0 && (
              <div className="flex-1 min-h-[8px]" />
            )}

            {projectIds
              .filter((pid) => pid !== activeProjectId)
              .map((pid) => {
                const p = projectMap.get(pid)!;
                return renderProject(p);
              })}

            {hasSessionsWithoutProject && (
              <div className="mb-1">
                <div className="flex items-center gap-2 px-3 py-2 rounded-lg">
                  <Kanban size={14} className="text-gray-400 flex-shrink-0" />
                  <span className="text-xs font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wider">
                    未分类
                  </span>
                </div>
                {sessionsByProject.get(null)!.map(renderSessionItem)}
              </div>
            )}
          </div>
        </Col.Item>

        <Col.Item $fixed>
          <div className="p-3 border-t border-purple-100/50 dark:border-purple-900/30 space-y-2">
            <button
              onClick={handleNewChat}
              className="w-full flex items-center justify-center gap-2 px-4 py-2.5 rounded-xl transition-all shadow-sm bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 text-white"
            >
              <Plus size={16} />
              打开项目
            </button>
          </div>
        </Col.Item>
      </Col>
    </>
  );
}
