import { useEffect, useState } from 'react';
import { Input, Popconfirm, Popover, message } from 'antd';
import { useStore } from '../../store';
import * as mgmt from '../../api/management';
import type { BranchInfo, GitCommit } from '../../types';

/** 从任意错误值提取可读文本。 */
function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

const actionButtonClass =
  'px-2 py-0.5 text-[11px] rounded border border-gray-200 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-800 disabled:opacity-50 disabled:cursor-not-allowed transition-colors';

/** 项目详情页顶部 Git 状态条与操作区（无 props，读 activeProjectId 与 gitSlice）。 */
export function ProjectGitBar() {
  const activeProjectId = useStore((s) => s.activeProjectId);
  const projectGitStatus = useStore((s) => s.projectGitStatus);
  const gitBusy = useStore((s) => s.gitBusy);
  const refreshProjectGitStatus = useStore((s) => s.refreshProjectGitStatus);
  const initProjectGit = useStore((s) => s.initProjectGit);
  const requestProjectChanges = useStore((s) => s.requestProjectChanges);
  const commitProjectGit = useStore((s) => s.commitProjectGit);
  const createBranch = useStore((s) => s.createBranch);
  const switchBranch = useStore((s) => s.switchBranch);
  const deleteBranch = useStore((s) => s.deleteBranch);
  const pullProjectGit = useStore((s) => s.pullProjectGit);
  const pushProjectGit = useStore((s) => s.pushProjectGit);

  const [commitMessage, setCommitMessage] = useState('');
  const [historyOpen, setHistoryOpen] = useState(false);
  const [history, setHistory] = useState<GitCommit[]>([]);
  const [branchesOpen, setBranchesOpen] = useState(false);
  const [branches, setBranches] = useState<BranchInfo[]>([]);
  const [newBranchName, setNewBranchName] = useState('');

  useEffect(() => {
    if (activeProjectId) {
      void refreshProjectGitStatus(activeProjectId);
    }
  }, [activeProjectId, refreshProjectGitStatus]);

  const loadHistory = async () => {
    if (!activeProjectId) return;
    try {
      const list = await mgmt.getProjectGitLog(activeProjectId, 20);
      setHistory(list ?? []);
    } catch (err) {
      message.error(`读取提交历史失败：${errorText(err)}`);
    }
  };

  const loadBranches = async () => {
    if (!activeProjectId) return;
    try {
      const list = await mgmt.getProjectGitBranches(activeProjectId);
      setBranches(list ?? []);
    } catch (err) {
      message.error(`读取分支失败：${errorText(err)}`);
    }
  };

  if (!activeProjectId || !projectGitStatus) return null;

  if (!projectGitStatus.initialized) {
    return (
      <div className="px-3 py-2 border-b border-gray-200 dark:border-gray-800 flex-shrink-0">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] text-gray-500 dark:text-gray-400">未启用 Git 版本管理</span>
          <Popconfirm
            title="初始化 Git 版本管理"
            description="将执行 git init -b main、git add -A 与首次提交，不会改动已有文件内容。"
            okText="初始化"
            cancelText="取消"
            onConfirm={async () => {
              try {
                await initProjectGit(activeProjectId);
                message.success('Git 已初始化');
              } catch (err) {
                message.error(`初始化 Git 失败：${errorText(err)}`);
              }
            }}
          >
            <button type="button" disabled={gitBusy} className={actionButtonClass}>
              初始化 Git
            </button>
          </Popconfirm>
        </div>
      </div>
    );
  }

  const status = projectGitStatus;

  const handlePull = async () => {
    try {
      const output = await pullProjectGit(activeProjectId);
      message.success(output ? `已拉取：${output}` : '已拉取');
    } catch (err) {
      message.error(`拉取失败：${errorText(err)}`);
    }
  };

  const handlePush = async () => {
    try {
      const output = await pushProjectGit(activeProjectId);
      message.success(output ? `已推送：${output}` : '已推送');
    } catch (err) {
      message.error(`推送失败：${errorText(err)}`);
    }
  };

  const branchContent = (
    <div className="w-64 space-y-2">
      <div className="max-h-40 overflow-y-auto space-y-1">
        {branches.length === 0 && (
          <div className="text-[11px] text-gray-400 dark:text-gray-500">暂无分支</div>
        )}
        {branches.map((b) => (
          <div key={b.name} className="flex items-center gap-1 text-[11px]">
            <span className="flex-1 truncate" title={b.name}>
              {b.name}
              {b.is_current && <span className="ml-1 text-purple-500">当前</span>}
            </span>
            {!b.is_current && (
              <>
                <button
                  type="button"
                  disabled={gitBusy}
                  className={actionButtonClass}
                  onClick={async () => {
                    try {
                      await switchBranch(b.name, activeProjectId);
                      await loadBranches();
                      message.success(`已切换到 ${b.name}`);
                    } catch (err) {
                      message.error(`切换分支失败：${errorText(err)}`);
                    }
                  }}
                >
                  切换
                </button>
                <Popconfirm
                  title={`删除分支 ${b.name}？`}
                  okText="删除"
                  cancelText="取消"
                  okButtonProps={{ danger: true }}
                  onConfirm={async () => {
                    try {
                      await deleteBranch(b.name, activeProjectId);
                      await loadBranches();
                      message.success(`已删除分支 ${b.name}`);
                    } catch (err) {
                      message.error(`删除分支失败：${errorText(err)}`);
                    }
                  }}
                >
                  <button type="button" disabled={gitBusy} className={actionButtonClass}>
                    删除
                  </button>
                </Popconfirm>
              </>
            )}
          </div>
        ))}
      </div>
      <div className="flex items-center gap-1 border-t border-gray-100 dark:border-gray-700 pt-2">
        <Input
          size="small"
          placeholder="新分支名"
          aria-label="新分支名"
          value={newBranchName}
          onChange={(e) => setNewBranchName(e.target.value)}
        />
        <button
          type="button"
          disabled={gitBusy || !newBranchName.trim()}
          className={actionButtonClass}
          onClick={async () => {
            const name = newBranchName.trim();
            if (!name) return;
            try {
              await createBranch(name, activeProjectId);
              setNewBranchName('');
              await loadBranches();
              message.success(`已创建分支 ${name}`);
            } catch (err) {
              message.error(`创建分支失败：${errorText(err)}`);
            }
          }}
        >
          新建
        </button>
      </div>
    </div>
  );

  const historyContent = (
    <div className="w-64 max-h-60 overflow-y-auto space-y-1">
      {history.length === 0 && (
        <div className="text-[11px] text-gray-400 dark:text-gray-500">暂无提交</div>
      )}
      {history.map((c) => (
        <div key={c.hash} className="text-[11px] leading-snug">
          <span className="font-mono text-purple-600 dark:text-purple-400">
            {c.hash.slice(0, 7)}
          </span>
          <span className="ml-1 text-gray-700 dark:text-gray-200 break-all">{c.message}</span>
          <div className="text-[10px] text-gray-400 dark:text-gray-500">
            {c.author} · {c.timestamp}
          </div>
        </div>
      ))}
    </div>
  );

  return (
    <div className="px-3 py-2 border-b border-gray-200 dark:border-gray-800 flex-shrink-0 space-y-1.5">
      <div className="flex items-center gap-2 flex-wrap text-[11px] text-gray-500 dark:text-gray-400">
        <span>
          分支：
          <span className="font-medium text-gray-700 dark:text-gray-200">
            {status.branch ?? '（分离头）'}
          </span>
        </span>
        <span>未提交 {status.dirty_count}</span>
        {status.has_remote && (
          <span>
            ↑{status.ahead} ↓{status.behind}
          </span>
        )}
      </div>
      <div className="flex items-center gap-1 flex-wrap">
        <button
          type="button"
          className={actionButtonClass}
          onClick={() => requestProjectChanges()}
        >
          变更 / Diff
        </button>

        <Popconfirm
          title="提交工作区改动"
          description={
            <Input
              size="small"
              placeholder="提交信息"
              aria-label="提交信息"
              value={commitMessage}
              onChange={(e) => setCommitMessage(e.target.value)}
            />
          }
          okText="提交"
          cancelText="取消"
          okButtonProps={{ disabled: !commitMessage.trim() || gitBusy }}
          onConfirm={async () => {
            const messageText = commitMessage.trim();
            if (!messageText) return;
            try {
              const sha = await commitProjectGit(messageText, activeProjectId);
              setCommitMessage('');
              message.success(sha ? `已提交 ${sha.slice(0, 7)}` : '没有可提交的改动');
            } catch (err) {
              message.error(`提交失败：${errorText(err)}`);
            }
          }}
        >
          <button type="button" disabled={gitBusy} className={actionButtonClass}>
            提交
          </button>
        </Popconfirm>

        <Popover
          trigger="click"
          open={historyOpen}
          onOpenChange={(open) => {
            setHistoryOpen(open);
            if (open) void loadHistory();
          }}
          content={historyContent}
          title="最近提交"
        >
          <button type="button" className={actionButtonClass}>
            历史
          </button>
        </Popover>

        <Popover
          trigger="click"
          open={branchesOpen}
          onOpenChange={(open) => {
            setBranchesOpen(open);
            if (open) void loadBranches();
          }}
          content={branchContent}
          title="分支"
        >
          <button type="button" className={actionButtonClass}>
            分支
          </button>
        </Popover>

        <button
          type="button"
          disabled={gitBusy}
          className={actionButtonClass}
          onClick={() => void handlePull()}
        >
          拉取
        </button>

        <Popconfirm
          title="确认推送到远端？"
          description="将把本地提交推送到远端仓库。"
          okText="确认推送"
          cancelText="取消"
          onConfirm={handlePush}
        >
          <button type="button" disabled={gitBusy} className={actionButtonClass}>
            推送
          </button>
        </Popconfirm>
      </div>
    </div>
  );
}
