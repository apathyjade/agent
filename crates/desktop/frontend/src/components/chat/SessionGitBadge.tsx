import { useEffect, useState } from 'react';
import { Alert, Input, Popconfirm, message } from 'antd';
import { useStore } from '../../store';
import { getSessionDeleteRisk } from '../../api/session';
import type { SessionDeleteRisk } from '../../types';

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function shortBranch(branch: string): string {
  if (branch.startsWith('ai/')) {
    return `ai/${branch.slice(3, 11)}`;
  }
  return branch;
}

interface SessionGitBadgeProps {
  sessionId?: string;
}

export function SessionGitBadge({ sessionId }: SessionGitBadgeProps = {}) {
  const currentSession = useStore((s) => s.currentSession);
  const sessionGitStatus = useStore((s) => s.sessionGitStatus);
  const archiveConflict = useStore((s) => s.archiveConflict);
  const gitBusy = useStore((s) => s.gitBusy);
  const refreshSessionGitStatus = useStore((s) => s.refreshSessionGitStatus);
  const archiveActiveSession = useStore((s) => s.archiveActiveSession);
  const deleteSession = useStore((s) => s.deleteSession);
  const clearArchiveConflict = useStore((s) => s.clearArchiveConflict);

  const targetId = sessionId ?? currentSession?.id ?? null;

  const [archiveMessage, setArchiveMessage] = useState(
    `session: ${currentSession?.title ?? ''} (${currentSession?.id ?? ''})`,
  );
  const [abandonOpen, setAbandonOpen] = useState(false);
  const [risk, setRisk] = useState<SessionDeleteRisk | null>(null);
  const [riskLoading, setRiskLoading] = useState(false);

  useEffect(() => {
    if (currentSession) {
      setArchiveMessage(`session: ${currentSession.title} (${currentSession.id})`);
    }
  }, [currentSession?.id, currentSession?.title]);

  useEffect(() => {
    if (targetId) {
      void refreshSessionGitStatus(targetId);
    }
  }, [targetId, refreshSessionGitStatus]);

  if (!targetId) return null;

  const branch = sessionGitStatus?.branch ?? currentSession?.branch ?? null;
  const baseBranch = sessionGitStatus?.base_branch ?? currentSession?.base_branch ?? null;
  const archived = sessionGitStatus?.archived ?? currentSession?.archived ?? false;
  const dirtyFiles = sessionGitStatus?.dirty_files ?? [];
  const dirtyCount = dirtyFiles.length;

  const hasRisk = !!risk && (risk.dirty_files.length > 0 || risk.unmerged_commits > 0);

  const handleAbandonClick = async () => {
    setRiskLoading(true);
    try {
      const nextRisk = await getSessionDeleteRisk(targetId);
      setRisk(nextRisk);
    } catch (err) {
      setRisk(null);
      message.error(`检查会话状态失败：${errorText(err)}`);
    } finally {
      setRiskLoading(false);
    }
    setAbandonOpen(true);
  };

  return (
    <span className="inline-flex items-center gap-1.5 flex-wrap">
      {branch ? (
        <span
          className="inline-flex items-center px-2 py-0.5 bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap"
          title={baseBranch ? `${branch} ← ${baseBranch}` : branch}
        >
          分支 {shortBranch(branch)}
        </span>
      ) : (
        <span className="inline-flex items-center px-2 py-0.5 bg-gray-100 dark:bg-gray-800 text-gray-500 dark:text-gray-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap">
          未启用分支
        </span>
      )}

      {baseBranch && (
        <span
          className="inline-flex items-center px-2 py-0.5 bg-blue-50 dark:bg-blue-900/30 text-blue-600 dark:text-blue-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap"
          title={`锚点分支：${baseBranch}`}
        >
          ← {baseBranch}
        </span>
      )}

      {dirtyCount > 0 && (
        <span className="inline-flex items-center px-2 py-0.5 bg-amber-50 dark:bg-amber-900/30 text-amber-600 dark:text-amber-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap">
          {dirtyCount} 项未提交
        </span>
      )}

      {archived && (
        <span className="inline-flex items-center px-2 py-0.5 bg-gray-100 dark:bg-gray-800 text-gray-500 dark:text-gray-400 text-[11px] rounded-md leading-relaxed whitespace-nowrap">
          已归档
        </span>
      )}

      {!archived && branch && (
        <Popconfirm
          title="归档并合并"
          description={
            <div className="w-64 space-y-1.5 text-xs">
              <div>
                锚点分支：<span className="font-medium">{baseBranch ?? '未知'}</span>
              </div>
              {dirtyCount > 0 && (
                <div className="text-amber-600 dark:text-amber-400">
                  会话 worktree 有 {dirtyCount} 项未提交改动，归档时会自动提交。
                </div>
              )}
              <Input
                size="small"
                aria-label="提交信息"
                placeholder="提交信息"
                value={archiveMessage}
                onChange={(e) => setArchiveMessage(e.target.value)}
              />
            </div>
          }
          okText="确认归档"
          cancelText="取消"
          okButtonProps={{ disabled: !archiveMessage.trim() || gitBusy }}
          onConfirm={async () => {
            try {
              const outcome = await archiveActiveSession(archiveMessage, targetId);
              if (outcome && outcome.status !== 'conflict') {
                if (outcome.status === 'legacy') {
                  message.success('会话已归档');
                } else {
                  const target = outcome.target_branch || baseBranch || '锚点分支';
                  if (outcome.status === 'nothing_to_merge') {
                    message.success(`会话已归档，无需合并到 ${target}`);
                  } else if (outcome.status === 'fast_forwarded') {
                    message.success(`会话已归档并快进合并到 ${target}`);
                  } else {
                    message.success(`会话已归档并合并到 ${target}`);
                  }
                }
              }
            } catch (err) {
              message.error(`归档失败：${errorText(err)}`);
            }
          }}
        >
          <button
            type="button"
            disabled={gitBusy}
            className="px-2 py-0.5 text-[11px] rounded border border-purple-200 dark:border-purple-800 text-purple-600 dark:text-purple-400 hover:bg-purple-50 dark:hover:bg-purple-900/30 disabled:opacity-50"
          >
            归档并合并
          </button>
        </Popconfirm>
      )}

      {!archived && (
        <Popconfirm
          open={abandonOpen}
          onOpenChange={(open) => {
            if (!open) {
              setAbandonOpen(false);
              setRisk(null);
            }
          }}
          title="放弃会话"
          description={
            riskLoading ? (
              <span className="text-xs">正在检查会话状态...</span>
            ) : hasRisk ? (
              <div className="w-64 space-y-1 text-xs">
                {risk && risk.dirty_files.length > 0 && (
                  <div>
                    <div className="font-medium">将丢失的未提交文件：</div>
                    <ul className="max-h-24 overflow-y-auto list-disc pl-4">
                      {risk.dirty_files.map((file) => (
                        <li key={file}>{file}</li>
                      ))}
                    </ul>
                  </div>
                )}
                {risk && risk.unmerged_commits > 0 && (
                  <div>将丢失 {risk.unmerged_commits} 个未合并提交。</div>
                )}
              </div>
            ) : (
              <span className="text-xs">会话没有未提交改动或未合并提交。</span>
            )
          }
          okText={hasRisk ? '仍要放弃' : '确认放弃'}
          cancelText="取消"
          okButtonProps={{ danger: true, loading: riskLoading || gitBusy }}
          onConfirm={async () => {
            try {
              await deleteSession(targetId, hasRisk);
              setAbandonOpen(false);
              setRisk(null);
              message.success('会话已放弃');
            } catch (err) {
              message.error(`放弃会话失败：${errorText(err)}`);
            }
          }}
        >
          <button
            type="button"
            disabled={gitBusy}
            onClick={() => void handleAbandonClick()}
            className="px-2 py-0.5 text-[11px] rounded border border-red-200 dark:border-red-800 text-red-600 dark:text-red-400 hover:bg-red-50 dark:hover:bg-red-900/30 disabled:opacity-50"
          >
            放弃会话
          </button>
        </Popconfirm>
      )}

      {archiveConflict && (
        <Alert
          className="w-full"
          type="error"
          showIcon
          closable
          onClose={clearArchiveConflict}
          message="合并冲突"
          description={
            <div className="space-y-1 text-xs">
              <div>{archiveConflict.message}</div>
              <ul className="list-disc pl-4">
                {archiveConflict.paths.map((path) => (
                  <li key={path} className="font-mono">
                    {path}
                  </li>
                ))}
              </ul>
              <div>
                目标分支 {baseBranch ?? '未知'} 已回滚，会话分支与 worktree 已保留。
              </div>
            </div>
          }
        />
      )}
    </span>
  );
}
