import { useState } from 'react';
import { Plus } from 'lucide-react';
import { useStore } from '../../store';

/** 新建会话系统提示词的表单。 */
export function PromptForm() {
  const createSystemPrompt = useStore((s) => s.createSystemPrompt);
  const [name, setName] = useState('');
  const [content, setContent] = useState('');

  const handleSubmit = async () => {
    if (!name.trim() || !content.trim()) return;
    await createSystemPrompt(name, content, false);
    setName('');
    setContent('');
  };

  return (
    <div className="space-y-3 p-4 bg-gray-50 dark:bg-gray-700/50 rounded-xl border border-gray-100 dark:border-gray-700">
      <input
        type="text"
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder="提示词名称"
        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-4 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-400"
      />
      <textarea
        value={content}
        onChange={(e) => setContent(e.target.value)}
        placeholder="系统提示词内容..."
        rows={3}
        className="w-full bg-white dark:bg-gray-700 border border-gray-200 dark:border-gray-600 rounded-lg px-4 py-2.5 text-sm focus:outline-none focus:ring-2 focus:ring-purple-500 dark:text-gray-100 dark:placeholder-gray-400 resize-none"
      />
      <button
        onClick={handleSubmit}
        disabled={!name.trim() || !content.trim()}
        className="w-full flex items-center justify-center gap-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-700 hover:to-indigo-700 disabled:opacity-50 text-white px-4 py-2.5 rounded-lg transition-all text-sm"
      >
        <Plus size={16} />
        添加提示词
      </button>
    </div>
  );
}
