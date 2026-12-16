import { useEffect, useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useStore } from '../../store';
import { ProjectChangesSection } from './ProjectChangesSection';
import { ProjectGitBar } from './ProjectGitBar';
import { ProjectFileTree } from './ProjectFileTree';
import { ProjectTodoSection } from './ProjectTodoSection';
import { ProjectSessionInfo } from './ProjectSessionInfo';
import { ProjectOutputSection } from './ProjectOutputSection';
import * as mgmt from '../../api/management';
import { getSessionTurnLogs, type TurnLogSummary } from '../../api/session';
import type { Project, Session } from '../../types';

/** 右侧面板的标签页。 */
type PanelTab = 'changes' | 'files' | 'todo' | 'session' | 'output';

const panelTabs: { id: PanelTab; label: string }[] = [
  { id: 'changes', label: '改动' },
  { id: 'files', label: '文件' },
  { id: 'todo', label: 'Todo' },
  { id: 'session', label: '会话' },
  { id: 'output', label: '输出' },
];

const statusLabels: Record<TurnLogSummary['status'], string> = {
  completed: '完成',
  failed: '失败',
  cancelled: '已取消',
};

/** 右侧区块：以标签页切换 改动 / 文件 / Todo / 会话 / 输出（支持收起/展开）。 */
export function ProjectDetailPanel() {
  const activeProjectId = useStore((s) => s.activeProjectId);
  const currentSessionId = useStore((s) => s.currentSession?.id);
  const fetchSessionLogs = useStore((s) => s.fetchSessionLogs);
  const [project, setProject] = useState<Project | null>(null);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [audit, setAudit] = useState<TurnLogSummary[]>([]);
  const [collapsed, setCollapsed] = useState(false);
  const [tab, setTab] = useState<PanelTab>('changes');

  useEffect(() => {
    if (!activeProjectId) {
      setProject(null);
      setSessions([]);
      setAudit([]);
      return;
    }
    let cancelled = false;

    (async () => {
      const projects = await mgmt.listProjects();
      if (cancelled) return;
      setProject(projects.find((p) => p.id === activeProjectId) ?? null);
    })().catch(() => {});

    (async () => {
      const list = await mgmt.getProjectSessions(activeProjectId);
      if (cancelled) return;
      setSessions(list);
      const auditList: TurnLogSummary[] = [];
      for (const sess of list.slice(0, 20)) {
        try {
          const logs = await getSessionTurnLogs(sess.id);
          auditList.push(...logs);
        } catch {
          // 单条失败不影响整体
        }
      }
      if (!cancelled) setAudit(auditList.sort((a, b) => b.started_at.localeCompare(a.started_at)));
    })().catch(() => {});

    return () => {
      cancelled = true;
    };
  }, [activeProjectId]);

  // 面板内展示当前会话的回合数据，切换会话时重新拉取。
  useEffect(() => {
    if (!currentSessionId) return;
    void fetchSessionLogs();
  }, [currentSessionId, fetchSessionLogs]);

  // Git 状态条「变更 / Diff」按钮通过全局事件请求切换到改动标签。
  useEffect(() => {
    const openChanges = () => setTab('changes');
    window.addEventListener('project-git-open-changes', openChanges);
    return () => window.removeEventListener('project-git-open-changes', openChanges);
  }, []);

  return (
    <div
      className={`h-full flex-shrink-0 border-l border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 transition-all ${
        collapsed ? 'w-8' : 'w-[360px]'
      }`}
    >
      {collapsed ? (
        <div className="flex h-full items-center justify-center">
          <button
            onClick={() => setCollapsed(false)}
            title="展开面板"
            className="p-1.5 rounded text-gray-500 dark:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors"
          >
            <ChevronLeft size={16} />
          </button>
        </div>
      ) : (
        <div className="flex h-full flex-col">
          <div className="flex items-start gap-2 px-3 pt-3 pb-2 flex-shrink-0">
            <div className="min-w-0 flex-1">
              <h2 className="text-sm font-medium text-gray-800 dark:text-gray-200 truncate">
                {project?.name ?? '项目'}
              </h2>
              {project?.path && (
                <p
                  className="text-[10px] text-gray-500 dark:text-gray-400 truncate mt-0.5"
                  title={project.path}
                >
                  {project.path}
                </p>
              )}
            </div>
            <button
              onClick={() => setCollapsed(true)}
              title="收起面板"
              className="-mt-0.5 flex-shrink-0 p-1 rounded text-gray-400 dark:text-gray-500 hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors"
            >
              <ChevronRight size={14} />
            </button>
          </div>

          <ProjectGitBar />

          <nav
            role="tablist"
            className="flex items-center gap-1 px-2 border-b border-gray-200 dark:border-gray-800 flex-shrink-0"
          >
            {panelTabs.map((item) => (
              <button
                key={item.id}
                role="tab"
                aria-selected={tab === item.id}
                onClick={() => setTab(item.id)}
                className={`px-2 py-1.5 text-[11px] border-b-2 -mb-px transition-colors ${
                  tab === item.id
                    ? 'border-purple-500 text-purple-600 dark:text-purple-400 font-medium'
                    : 'border-transparent text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200'
                }`}
              >
                {item.label}
              </button>
            ))}
          </nav>

          <div className="flex-1 overflow-y-auto px-3 py-3">
            {tab === 'changes' && <ProjectChangesSection />}

            {tab === 'files' && <ProjectFileTree />}

            {tab === 'todo' && <ProjectTodoSection />}

            {tab === 'session' && (
              <div className="space-y-3">
                <ProjectSessionInfo />

                <section>
                  <h3 className="text-[11px] font-semibold text-gray-400 dark:text-gray-500 mb-1">
                    项目会话
                  </h3>
                  {sessions.length === 0 && (
                    <p className="text-[11px] text-gray-400 dark:text-gray-500">暂无会话</p>
                  )}
                  {sessions.slice(0, 20).map((s) => (
                    <div key={s.id} className="py-0.5">
                      <div className="text-xs text-gray-700 dark:text-gray-200 truncate">
                        {s.title}
                      </div>
                      <div className="text-[10px] text-gray-400 dark:text-gray-500">
                        {new Date(s.updated_at).toLocaleString('zh-CN', {
                          month: '2-digit',
                          day: '2-digit',
                          hour: '2-digit',
                          minute: '2-digit',
                        })}
                      </div>
                    </div>
                  ))}
                </section>

                <section>
                  <h3 className="text-[11px] font-semibold text-gray-400 dark:text-gray-500 mb-1">
                    审查
                  </h3>
                  {audit.length === 0 && (
                    <p className="text-[11px] text-gray-400 dark:text-gray-500">暂无审查记录</p>
                  )}
                  {audit.slice(0, 20).map((entry) => (
                    <div key={`${entry.turn_id}-${entry.started_at}`} className="py-0.5">
                      <div className="flex items-center gap-1.5 text-[10px]">
                        <span className="px-1.5 py-0.5 rounded text-[10px] bg-gray-50 text-gray-500 dark:bg-gray-800 dark:text-gray-400">
                          {statusLabels[entry.status] ?? entry.status}
                        </span>
                        <span className="text-gray-400 dark:text-gray-500">{entry.question}</span>
                        <span className="ml-auto text-gray-400 dark:text-gray-500">
                          {entry.entry_count} 条
                        </span>
                      </div>
                    </div>
                  ))}
                </section>
              </div>
            )}

            {tab === 'output' && <ProjectOutputSection />}
          </div>
        </div>
      )}
    </div>
  );
}
