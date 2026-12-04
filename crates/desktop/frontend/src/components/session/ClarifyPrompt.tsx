import { HelpCircle, X } from 'lucide-react';

export interface ClarifyPromptProps {
  question: string;
  round: number;
  max_rounds: number;
  onDismiss?: () => void;
}

/** 意图路由要求澄清时的轻量提示卡；只做展示，回复由聊天输入行负责。 */
export function ClarifyPrompt({ question, round, max_rounds, onDismiss }: ClarifyPromptProps) {
  return (
    <div
      data-testid="clarify-prompt"
      className="rounded-lg border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800/50 px-3 py-2.5 text-sm text-gray-700 dark:text-gray-200"
    >
      <div className="flex items-start gap-2">
        <HelpCircle size={14} className="mt-0.5 flex-shrink-0 text-purple-500" />
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex items-center gap-2">
            <span
              data-testid="clarify-round"
              className="text-[11px] text-gray-400 dark:text-gray-500 whitespace-nowrap"
            >
              第 {round}/{max_rounds} 轮澄清
            </span>
            {onDismiss && (
              <button
                type="button"
                onClick={onDismiss}
                aria-label="关闭澄清提示"
                className="ml-auto p-0.5 rounded text-gray-400 hover:text-gray-600 dark:hover:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-700"
              >
                <X size={12} />
              </button>
            )}
          </div>
          <p className="whitespace-pre-wrap break-words">{question}</p>
          <p className="text-[11px] text-gray-400 dark:text-gray-500">
            回复后继续；说「直接做」可跳过澄清。
          </p>
        </div>
      </div>
    </div>
  );
}
