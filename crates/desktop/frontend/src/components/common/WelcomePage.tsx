import { useEffect, useRef, useState } from 'react';
import { Sparkles, Search, Code, PenTool, Image, Globe, GitBranch, ChevronDown, RefreshCw } from 'lucide-react';
import { Modal, Popover, message } from 'antd';
import { Row } from '@jelper/component';
import { useStore } from '../../store';
import { parseModelValue } from '../../modelOptions';
import { ChatInput } from '../session/ChatInput';
import type { AnchorRemoteBranch } from '../../types';

function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function isGitNotInitializedText(text: string): boolean {
  return /not initialized|no commits/i.test(text) || text.includes('project.git_init');
}

export function WelcomePage() {
  const createSession = useStore((state) => state.createSession);
  const sendMessageStream = useStore((state) => state.sendMessageStream);
  const defaultModel = useStore((state) => state.defaultModel);
  const pendingProjectId = useStore((state) => state.pendingProjectId);
  const setPendingProjectId = useStore((state) => state.setPendingProjectId);
  const pendingTaskMode = useStore((state) => state.pendingTaskMode);
  const setPendingTaskMode = useStore((state) => state.setPendingTaskMode);
  const activeProjectId = useStore((state) => state.activeProjectId);
  const initProjectGit = useStore((state) => state.initProjectGit);
  const projectGitStatus = useStore((state) => state.projectGitStatus);
  const anchorBranches = useStore((state) => state.anchorBranches);
  const anchorBranchesLoading = useStore((state) => state.anchorBranchesLoading);
  const anchorBranchesError = useStore((state) => state.anchorBranchesError);
  const refreshProjectGitStatus = useStore((state) => state.refreshProjectGitStatus);
  const loadAnchorBranches = useStore((state) => state.loadAnchorBranches);
  const fetchAnchorBranches = useStore((state) => state.fetchAnchorBranches);
  const createAnchorBranchFromRemote = useStore((state) => state.createAnchorBranchFromRemote);
  const fastForwardAnchorBranch = useStore((state) => state.fastForwardAnchorBranch);

  const projectId = pendingProjectId ?? activeProjectId ?? null;
  const [selectedAnchor, setSelectedAnchor] = useState('');
  const [anchorOpen, setAnchorOpen] = useState(false);
  const [syncingRemote, setSyncingRemote] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const pendingSelectRef = useRef<string | null>(null);

  const [gitInitPrompt, setGitInitPrompt] = useState<{
    projectId: string;
    prompt: string;
    title: string;
    modelId: string;
    provider: string;
    anchorBranch?: string;
  } | null>(null);
  const [gitInitBusy, setGitInitBusy] = useState(false);

  useEffect(() => {
    setSelectedAnchor('');
    setAnchorOpen(false);
    pendingSelectRef.current = null;
    if (!projectId) return;
    void refreshProjectGitStatus(projectId);
    void loadAnchorBranches(projectId);
  }, [projectId, refreshProjectGitStatus, loadAnchorBranches]);

  useEffect(() => {
    const names = anchorBranches.local.map((branch) => branch.name);
    setSelectedAnchor((previous) => {
      if (pendingSelectRef.current) {
        if (names.includes(pendingSelectRef.current)) return pendingSelectRef.current;
        return previous;
      }
      if (previous && names.includes(previous)) return previous;
      const current = anchorBranches.local.find((branch) => branch.is_current);
      return current ? current.name : '';
    });
  }, [anchorBranches]);

  const gitInitialized = !!projectGitStatus && projectGitStatus.initialized && !!projectGitStatus.head;
  const hasRemote = !!projectGitStatus?.has_remote;
  const localBranches = anchorBranches.local;
  const anchorCheckReady = projectGitStatus !== null && !anchorBranchesLoading;
  const hasNoLocal = anchorCheckReady && gitInitialized && localBranches.length === 0;
  const anchorMissing =
    anchorCheckReady && gitInitialized && localBranches.length > 0 && !selectedAnchor;
  const sendDisabled = hasNoLocal || anchorMissing;

  const createAndSend = async (
    targetProjectId: string,
    prompt: string,
    title: string,
    modelId: string,
    provider: string,
    anchorBranch?: string,
  ) => {
    await createSession(
      title,
      modelId,
      undefined,
      undefined,
      targetProjectId,
      provider || undefined,
      anchorBranch || undefined,
    );
    setPendingProjectId(null);
    const created = useStore.getState().currentSession;
    if (created) {
      if (pendingTaskMode !== 'auto')
        await useStore.getState().setTaskMode(created.id, pendingTaskMode);
      setPendingTaskMode('auto');
    }
    setTimeout(() => sendMessageStream(prompt), 100);
  };

  const handleQuickStart = async (prompt: string) => {
    if (!defaultModel) {
      message.warning('请先在设置中选择默认模型');
      return;
    }
    const { provider, modelId } = parseModelValue(defaultModel);
    if (!modelId) {
      message.warning('请先在设置中选择默认模型');
      return;
    }
    const targetProjectId = pendingProjectId ?? activeProjectId ?? undefined;
    if (!targetProjectId) {
      message.warning('请先在侧边栏选择或创建项目');
      return;
    }
    if (gitInitialized && !anchorBranchesLoading) {
      if (localBranches.length === 0) {
        message.warning('没有可用的本地锚点分支，请先创建分支或从远程分支创建');
        return;
      }
      if (!selectedAnchor) {
        message.warning('请选择锚点分支');
        return;
      }
    }
    const title = prompt.trim().slice(0, 30) || 'New Chat';
    const anchorBranch = selectedAnchor || undefined;
    try {
      await createAndSend(targetProjectId, prompt, title, modelId, provider, anchorBranch);
    } catch (err) {
      const text = errorText(err);
      if (isGitNotInitializedText(text)) {
        setGitInitPrompt({
          projectId: targetProjectId,
          prompt,
          title,
          modelId,
          provider,
          anchorBranch,
        });
        return;
      }
      message.error(`创建会话失败：${text}`);
    }
  };

  const handleConfirmGitInit = async () => {
    if (!gitInitPrompt) return;
    setGitInitBusy(true);
    try {
      await initProjectGit(gitInitPrompt.projectId);
      await createAndSend(
        gitInitPrompt.projectId,
        gitInitPrompt.prompt,
        gitInitPrompt.title,
        gitInitPrompt.modelId,
        gitInitPrompt.provider,
        gitInitPrompt.anchorBranch,
      );
      setGitInitPrompt(null);
    } catch (retryErr) {
      message.error(`初始化 Git 或创建会话失败：${errorText(retryErr)}`);
    } finally {
      setGitInitBusy(false);
    }
  };

  const handleFetchRemote = async () => {
    if (!projectId || !hasRemote) return;
    setSyncingRemote(true);
    try {
      await fetchAnchorBranches(projectId);
      message.success('已同步远程分支');
    } catch (err) {
      message.error(`同步远程失败：${errorText(err)}`);
    } finally {
      setSyncingRemote(false);
    }
  };

  const handleRemoteBranch = async (remote: string, branch: string, localExists: boolean) => {
    if (!projectId) return;
    if (localExists) {
      setSelectedAnchor(branch);
      return;
    }
    pendingSelectRef.current = branch;
    setActionBusy(true);
    try {
      await createAnchorBranchFromRemote(remote, branch, projectId);
      setSelectedAnchor(branch);
    } catch (err) {
      pendingSelectRef.current = null;
      message.error(`创建本地跟踪分支失败：${errorText(err)}`);
    } finally {
      pendingSelectRef.current = null;
      setActionBusy(false);
    }
  };

  const handleFastForward = async (branch: string) => {
    if (!projectId) return;
    setActionBusy(true);
    try {
      const head = await fastForwardAnchorBranch(branch, projectId);
      message.success(`已快进同步 ${branch}${head ? ` 到 ${head.slice(0, 7)}` : ''}`);
    } catch (err) {
      message.error(`快进同步失败：${errorText(err)}`);
    } finally {
      setActionBusy(false);
    }
  };

  const features = [
    { icon: <Search size={20} />, title: '深入研究', desc: '深度分析复杂主题' },
    { icon: <Code size={20} />, title: '网页开发', desc: '生成完整网页代码' },
    { icon: <PenTool size={20} />, title: '内容创作', desc: '文章、文案创作' },
    { icon: <Image size={20} />, title: '图像生成', desc: 'AI 绘画创作' },
    { icon: <Globe size={20} />, title: '联网搜索', desc: '实时获取最新信息' },
    { icon: <Sparkles size={20} />, title: '深度思考', desc: '复杂问题推理' },
  ];

  const busy = actionBusy || anchorBranchesLoading;
  const behindBranches = localBranches.filter((branch) => branch.behind > 0);
  const triggerLabel =
    projectGitStatus === null ? '读取中' : gitInitialized ? selectedAnchor || '选择' : '未初始化';

  const showNotice =
    !!anchorBranchesError ||
    (projectId !== null && projectGitStatus !== null && !gitInitialized) ||
    (gitInitialized && hasNoLocal) ||
    (gitInitialized && !hasNoLocal && anchorMissing);

  const anchorNotice = (
    <>
      {projectId && projectGitStatus !== null && !gitInitialized && (
        <div className="text-amber-600 dark:text-amber-400">项目尚未初始化 Git 或无提交</div>
      )}
      {gitInitialized && hasNoLocal && (
        <div className="text-amber-600 dark:text-amber-400">
          没有可用的本地锚点分支（已排除 ai/*），请先创建分支或从远程分支创建
        </div>
      )}
      {gitInitialized && !hasNoLocal && anchorMissing && (
        <div className="text-amber-600 dark:text-amber-400">请选择锚点分支后再创建会话</div>
      )}
      {anchorBranchesError && (
        <div className="text-red-500">读取锚点分支失败：{anchorBranchesError}</div>
      )}
    </>
  );

  const anchorTrigger = (
    <button
      type="button"
      className="inline-flex items-center gap-1.5 h-7 px-2 rounded-lg border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800/70 text-[11px] text-gray-600 dark:text-gray-300 hover:border-purple-300 dark:hover:border-purple-700 transition-colors"
    >
      <GitBranch size={12} className="text-purple-500 flex-shrink-0" />
      <span className="text-gray-500 dark:text-gray-400">锚点分支</span>
      <span className="font-mono font-medium text-gray-800 dark:text-gray-100 max-w-[110px] truncate">
        {triggerLabel}
      </span>
      <ChevronDown size={12} className="text-gray-400" />
    </button>
  );

  const anchorPanel = (
    <div className="w-80 space-y-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-gray-700 dark:text-gray-200">选择锚点分支</span>
        <button
          type="button"
          onClick={() => void handleFetchRemote()}
          disabled={!gitInitialized || !hasRemote || syncingRemote || busy}
          className="inline-flex items-center gap-1 h-7 px-2.5 rounded-lg border border-purple-200 dark:border-purple-800 text-[11px] text-purple-600 dark:text-purple-400 hover:bg-purple-50 dark:hover:bg-purple-900/30 disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
        >
          <RefreshCw size={11} className={syncingRemote ? 'animate-spin' : undefined} />
          同步远程
        </button>
      </div>

      {projectGitStatus === null ? (
        <div className="text-xs text-gray-500 dark:text-gray-400">正在读取项目 Git 状态</div>
      ) : gitInitialized ? (
        <>
          <div>
            <label htmlFor="welcome-anchor-branch" className="sr-only">
              锚点分支
            </label>
            <select
              id="welcome-anchor-branch"
              value={selectedAnchor}
              onChange={(e) => setSelectedAnchor(e.target.value)}
              disabled={busy || localBranches.length === 0}
              className="w-full text-xs px-2.5 py-2 rounded-lg border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-900 text-gray-700 dark:text-gray-100 focus:outline-none focus:border-purple-400 dark:focus:border-purple-600 disabled:opacity-50"
            >
              <option value="">选择分支</option>
              {localBranches.map((branch) => (
                <option key={branch.name} value={branch.name}>
                  {branch.name}
                  {branch.is_current ? '（当前）' : ''}
                  {branch.behind > 0 ? ` · 落后 ${branch.behind}` : ''}
                  {branch.ahead > 0 ? ` · 领先 ${branch.ahead}` : ''}
                </option>
              ))}
            </select>
          </div>

          {!hasRemote && (
            <div className="text-[11px] text-gray-500 dark:text-gray-400">
              未配置 remote，无法同步远程分支
            </div>
          )}

          {behindBranches.length > 0 && (
            <div className="space-y-1.5 rounded-lg border border-gray-100 dark:border-gray-700/60 bg-gray-50/70 dark:bg-gray-800/40 p-2">
              <div className="text-[11px] text-gray-400 dark:text-gray-500">可同步的本地分支</div>
              {behindBranches.map((branch) => (
                <div
                  key={branch.name}
                  className="flex items-start justify-between gap-2 text-[11px] text-gray-600 dark:text-gray-300"
                >
                  <div className="min-w-0">
                    <span className="font-mono">{branch.name}</span>
                    {branch.can_fast_forward ? (
                      <span className="ml-1.5 text-amber-600 dark:text-amber-400">
                        落后 {branch.behind}
                      </span>
                    ) : (
                      <div className="text-gray-400 dark:text-gray-500 leading-relaxed">
                        落后 {branch.behind}，正被 worktree 检出，无法在此处快进，请在项目拉取入口处理
                      </div>
                    )}
                  </div>
                  {branch.can_fast_forward && (
                    <button
                      type="button"
                      onClick={() => void handleFastForward(branch.name)}
                      disabled={busy}
                      className="flex-shrink-0 px-2 py-0.5 rounded-md border border-amber-200 dark:border-amber-800 text-amber-600 dark:text-amber-400 hover:bg-amber-50 dark:hover:bg-amber-900/30 disabled:opacity-50 transition-colors"
                    >
                      快进同步
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}

          {anchorBranches.remote.length > 0 && (
            <div className="space-y-1.5">
              <div className="text-[11px] text-gray-400 dark:text-gray-500">远程分支</div>
              <div className="max-h-40 overflow-y-auto space-y-1">
                {anchorBranches.remote.map((item: AnchorRemoteBranch) => (
                  <button
                    key={`${item.remote}/${item.name}`}
                    type="button"
                    onClick={() => void handleRemoteBranch(item.remote, item.name, item.local_exists)}
                    disabled={busy}
                    className="w-full flex items-center justify-between gap-2 px-2 py-1 text-left text-[11px] rounded-lg border border-gray-200 dark:border-gray-700 text-gray-600 dark:text-gray-300 hover:border-purple-300 dark:hover:border-purple-700 hover:bg-gray-50 dark:hover:bg-gray-800 disabled:opacity-50 transition-colors"
                  >
                    <span className="font-mono truncate">
                      {item.remote}/{item.name}
                    </span>
                    <span className="text-[10px] text-gray-400 flex-shrink-0">
                      {item.local_exists ? '已有本地分支' : '创建本地跟踪分支'}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </>
      ) : (
        <div className="text-xs text-gray-500 dark:text-gray-400">
          项目尚未初始化 Git 或无提交
        </div>
      )}
    </div>
  );

  return (
    <div className="flex flex-col items-center justify-center p-8 bg-gradient-to-b from-purple-50/50 to-white dark:from-gray-800/50 dark:to-gray-900 h-full overflow-y-auto">
      <div className="max-w-2xl w-full text-center">
        <div className="mb-6">
          <div className="w-16 h-16 mx-auto mb-4 rounded-2xl bg-gradient-to-br from-purple-600 to-indigo-600 flex items-center justify-center shadow-lg">
            <Sparkles size={32} className="text-white" />
          </div>
          <h1 className="text-3xl font-bold text-gray-900 dark:text-gray-100 mb-2">
            你好，我是 Agent
          </h1>
          <p className="text-gray-500 dark:text-gray-400">你的 AI 智能助手，随时为你提供帮助</p>
          {projectId && (
            <p className="text-xs text-purple-500 dark:text-purple-400 mt-2">
              会话将创建在当前项目下
            </p>
          )}
        </div>

        <div className="mb-8">
          <ChatInput
            onSend={handleQuickStart}
            disabled={sendDisabled}
            placeholder="有什么可以帮你的？"
            toolbarStart={
              projectId ? (
                <Popover
                  open={anchorOpen}
                  onOpenChange={setAnchorOpen}
                  trigger="click"
                  placement="topLeft"
                  arrow={false}
                  content={anchorPanel}
                >
                  {anchorTrigger}
                </Popover>
              ) : undefined
            }
            notice={showNotice ? anchorNotice : undefined}
          />
        </div>

        <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
          {features.map((feature) => (
            <button
              key={feature.title}
              onClick={() => handleQuickStart(feature.desc)}
              disabled={sendDisabled}
              className="p-4 bg-white dark:bg-gray-800 border border-gray-100 dark:border-gray-700 rounded-xl hover:border-purple-200 dark:hover:border-purple-700 hover:shadow-md transition-all text-left group disabled:opacity-50 disabled:cursor-not-allowed"
            >
              <Row $align="center" $gap={12}>
                <Row.Item $fixed>
                  <div className="text-gray-400 dark:text-gray-500 group-hover:text-purple-600 dark:group-hover:text-purple-400 transition-colors">
                    {feature.icon}
                  </div>
                </Row.Item>
                <Row.Item $scale={1}>
                  <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    {feature.title}
                  </h3>
                  <p className="text-xs text-gray-500 dark:text-gray-400">{feature.desc}</p>
                </Row.Item>
              </Row>
            </button>
          ))}
        </div>
      </div>

      <Modal
        open={!!gitInitPrompt}
        title="项目尚未完成 Git 初始化"
        okText="初始化并继续"
        cancelText="取消"
        confirmLoading={gitInitBusy}
        onOk={handleConfirmGitInit}
        onCancel={() => {
          if (!gitInitBusy) setGitInitPrompt(null);
        }}
      >
        <p>
          创建会话需要 Git 仓库、至少一次初始提交与独立会话分支。是否初始化项目
          Git（提交现有文件）并创建新分支继续？
        </p>
      </Modal>
    </div>
  );
}
