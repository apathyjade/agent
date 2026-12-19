import { Star, Trash2 } from 'lucide-react';
import { useStore } from '../../../store';
import { PromptCatalogSection } from '../PromptCatalogSection';
import { PromptForm } from '../PromptForm';

/** 提示词 Tab：会话系统提示词 + 内置提示词目录。 */
export function PromptsTab() {
  const systemPrompts = useStore((s) => s.systemPrompts);
  const deleteSystemPrompt = useStore((s) => s.deleteSystemPrompt);
  const setDefaultSystemPrompt = useStore((s) => s.setDefaultSystemPrompt);

  return (
    <div className="space-y-6">
      <section className="space-y-3">
        <div>
          <h3 className="text-sm font-medium text-gray-900 dark:text-gray-100">会话系统提示词</h3>
          <p className="text-xs text-gray-500 dark:text-gray-400 mt-1">
            会话可选的系统提示词模板，存放在数据库，不随程序更新。
          </p>
        </div>
        <PromptForm />
        <div className="space-y-2">
          {systemPrompts.map((prompt) => (
            <div
              key={prompt.id}
              className="p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700 flex items-start gap-3"
            >
              <div className="flex-1">
                <div className="flex items-center gap-2">
                  <h4 className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    {prompt.name}
                  </h4>
                  {prompt.is_default && (
                    <span className="text-xs bg-purple-100 dark:bg-purple-900/40 text-purple-600 dark:text-purple-400 px-2 py-0.5 rounded-full">
                      默认
                    </span>
                  )}
                </div>
                <p className="text-xs text-gray-500 dark:text-gray-400 mt-1 line-clamp-2">
                  {prompt.content}
                </p>
              </div>
              <div className="flex items-center gap-1">
                {!prompt.is_default && (
                  <button
                    onClick={() => setDefaultSystemPrompt(prompt.id)}
                    className="p-1.5 rounded-lg hover:bg-gray-200 text-gray-400 hover:text-yellow-500 transition-colors"
                    title="设为默认"
                  >
                    <Star size={14} />
                  </button>
                )}
                <button
                  onClick={() => deleteSystemPrompt(prompt.id)}
                  className="p-1.5 rounded-lg hover:bg-gray-200 text-gray-400 hover:text-red-500 transition-colors"
                  title="删除"
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>
      <PromptCatalogSection />
    </div>
  );
}
