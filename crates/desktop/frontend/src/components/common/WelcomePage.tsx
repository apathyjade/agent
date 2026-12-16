import { useState } from 'react';
import { Sparkles, Search, Code, PenTool, Image, Globe } from 'lucide-react';
import { Modal, message } from 'antd';
import { Row } from '@jelper/component';
import { useStore } from '../../store';
import { parseModelValue } from '../../modelOptions';
import { ChatInput } from '../session/ChatInput';

/** 从任意错误值提取可读文本。 */
function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** 判断失败是否源于项目 Git 尚未初始化或没有任何提交。 */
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

  /** Git 未初始化时待确认的会话参数（弹确认框）。 */
  const [gitInitPrompt, setGitInitPrompt] = useState<{
    projectId: string;
    prompt: string;
    title: string;
    modelId: string;
    provider: string;
  } | null>(null);
  const [gitInitBusy, setGitInitBusy] = useState(false);

  /** 创建会话成功后写入待生效任务模式并发送首条消息。 */
  const createAndSend = async (
    projectId: string,
    prompt: string,
    title: string,
    modelId: string,
    provider: string,
  ) => {
    await createSession(title, modelId, undefined, undefined, projectId, provider || undefined);
    setPendingProjectId(null);
    const created = useStore.getState().currentSession;
    if (created) {
      if (pendingTaskMode !== 'auto') await useStore.getState().setTaskMode(created.id, pendingTaskMode);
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
    const projectId = pendingProjectId ?? activeProjectId ?? undefined;
    if (!projectId) {
      message.warning('请先在侧边栏选择或创建项目');
      return;
    }
    // 默认：会话标题截取第一个问题的内容
    const title = prompt.trim().slice(0, 30) || 'New Chat';
    try {
      await createAndSend(projectId, prompt, title, modelId, provider);
    } catch (err) {
      const text = errorText(err);
      if (isGitNotInitializedText(text)) {
        setGitInitPrompt({ projectId, prompt, title, modelId, provider });
        return;
      }
      message.error(`创建会话失败：${text}`);
    }
  };

  /** 确认初始化 Git 后重试创建会话并发送首条消息。 */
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
      );
      setGitInitPrompt(null);
    } catch (retryErr) {
      message.error(`初始化 Git 或创建会话失败：${errorText(retryErr)}`);
    } finally {
      setGitInitBusy(false);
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

  return (
    <div className="flex flex-col items-center justify-center p-8 bg-gradient-to-b from-purple-50/50 to-white dark:from-gray-800/50 dark:to-gray-900 h-full">
      <div className="max-w-2xl w-full text-center">
        <div className="mb-8">
          <div className="w-16 h-16 mx-auto mb-4 rounded-2xl bg-gradient-to-br from-purple-600 to-indigo-600 flex items-center justify-center shadow-lg">
            <Sparkles size={32} className="text-white" />
          </div>
          <h1 className="text-3xl font-bold text-gray-900 dark:text-gray-100 mb-2">
            你好，我是 Agent
          </h1>
          <p className="text-gray-500 dark:text-gray-400">你的 AI 智能助手，随时为你提供帮助</p>
          {(pendingProjectId ?? activeProjectId) && (
            <p className="text-xs text-purple-500 dark:text-purple-400 mt-2">
              会话将创建在当前项目下
            </p>
          )}
        </div>

        <div className="mb-8">
          <ChatInput onSend={handleQuickStart} placeholder="有什么可以帮你的？" />
        </div>

        <div className="grid grid-cols-2 md:grid-cols-3 gap-3">
          {features.map((feature) => (
            <button
              key={feature.title}
              onClick={() => handleQuickStart(feature.desc)}
              className="p-4 bg-white dark:bg-gray-800 border border-gray-100 dark:border-gray-700 rounded-xl hover:border-purple-200 dark:hover:border-purple-700 hover:shadow-md transition-all text-left group"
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
          创建会话需要 Git 仓库、至少一次初始提交与独立会话分支。是否初始化项目 Git（提交现有文件）并创建新分支继续？
        </p>
      </Modal>
    </div>
  );
}
