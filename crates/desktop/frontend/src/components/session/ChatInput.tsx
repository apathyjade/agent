import { useState, useRef, useEffect, useCallback } from 'react';
import type { ReactNode } from 'react';
import { Send, Loader2, X, Sparkles } from 'lucide-react';
import { Dropdown, Select } from 'antd';
import { useStore } from '../../store';
import { buildModelOptions, parseModelValue, toModelValue } from '../../modelOptions';
import { TaskModeSwitch } from './TaskModeSwitch';
import type { PersonaInfo } from '../../types';

interface ChatInputProps {
  onSend: (content: string) => void | Promise<void>;
  disabled?: boolean;
  placeholder?: string;
  toolbarStart?: ReactNode;
  notice?: ReactNode;
}

export function ChatInput({
  onSend,
  disabled,
  placeholder,
  toolbarStart,
  notice,
}: ChatInputProps) {
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const [input, setInput] = useState('');
  const [mentionOpen, setMentionOpen] = useState(false);
  const [mentionQuery, setMentionQuery] = useState('');
  const personas = useStore((s) => s.personas);
  const fetchPersonas = useStore((s) => s.fetchPersonas);
  const activePersonaInfo = useStore((s) => s.activePersonaInfo);
  const setActivePersona = useStore((s) => s.setActivePersona);

  const currentSession = useStore((s) => s.currentSession);
  const providers = useStore((s) => s.providers);
  const fetchProviders = useStore((s) => s.fetchProviders);
  const defaultModel = useStore((s) => s.defaultModel);
  const updateSessionModel = useStore((s) => s.updateSessionModel);
  const [selectedModel, setSelectedModel] = useState(defaultModel || '');

  useEffect(() => {
    if (personas.length === 0) fetchPersonas();
    if (providers.length === 0) fetchProviders();
  }, []);

  useEffect(() => {
    if (!currentSession?.model_id) return;
    if (currentSession.provider) {
      setSelectedModel(toModelValue(currentSession.provider, currentSession.model_id));
      return;
    }
    const match = buildModelOptions(providers).find(
      (option) => option.modelId === currentSession.model_id,
    );
    setSelectedModel(match ? match.value : currentSession.model_id);
  }, [currentSession?.model_id, currentSession?.provider, providers]);

  const handleSend = useCallback(async () => {
    const trimmed = input.trim();
    if (!trimmed || disabled) return;
    setInput('');
    setMentionOpen(false);
    await onSend(trimmed);
    inputRef.current?.focus();
  }, [input, disabled, onSend]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        handleSend();
      }
    },
    [handleSend],
  );

  const filteredPersonas = personas.filter(
    (p) => !mentionQuery || p.name.toLowerCase().includes(mentionQuery.toLowerCase()),
  );

  const handleInputChange = useCallback(
    (e: React.ChangeEvent<HTMLTextAreaElement>) => {
      const value = e.target.value;
      setInput(value);

      const atIndex = value.lastIndexOf('@');
      if (atIndex >= 0) {
        const query = value.slice(atIndex + 1);
        if (!query.includes(' ') && !query.includes('\n')) {
          setMentionQuery(query);
          setMentionOpen(true);
          if (personas.length === 0) fetchPersonas();
          return;
        }
      }
      setMentionOpen(false);
    },
    [personas.length, fetchPersonas],
  );

  const handleSelectPersona = useCallback(
    (persona: PersonaInfo) => {
      const atIndex = input.lastIndexOf('@');
      if (atIndex >= 0) setInput(input.slice(0, atIndex));
      setActivePersona(persona);
      setMentionOpen(false);
      inputRef.current?.focus();
    },
    [input, setActivePersona],
  );

  const handleModelChange = useCallback(
    async (value: string) => {
      setSelectedModel(value);
      if (currentSession) {
        const { provider, modelId } = parseModelValue(value);
        await updateSessionModel(currentSession.id, modelId, provider || undefined);
      }
    },
    [currentSession, updateSessionModel],
  );

  const modelOptions = buildModelOptions(providers);

  return (
    <div className="rounded-2xl border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-900 shadow-sm focus-within:border-purple-300 dark:focus-within:border-purple-700 focus-within:ring-2 focus-within:ring-purple-100/70 dark:focus-within:ring-purple-900/30 transition-all overflow-hidden text-left">
      {activePersonaInfo && (
        <div className="flex items-center gap-2 px-4 pt-3">
          <span className="text-[11px] text-gray-400 dark:text-gray-500">persona</span>
          <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-lg bg-purple-50 dark:bg-purple-900/30 border border-purple-200 dark:border-purple-800 text-xs">
            <span>{activePersonaInfo.emoji}</span>
            <span className="font-medium text-purple-700 dark:text-purple-300">
              {activePersonaInfo.name}
            </span>
            <button
              onClick={() => setActivePersona(null)}
              aria-label="移除 persona"
              className="ml-0.5 p-0.5 rounded hover:bg-purple-200 dark:hover:bg-purple-800 transition-colors"
            >
              <X size={12} className="text-purple-400" />
            </button>
          </span>
        </div>
      )}

      <Dropdown
        open={mentionOpen && filteredPersonas.length > 0}
        menu={{
          items: filteredPersonas.map((p) => ({
            key: p.id,
            label: (
              <div className="flex items-center gap-3 py-0.5">
                <span className="text-lg">{p.emoji}</span>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-medium text-sm">{p.name}</span>
                    {p.is_default && (
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-purple-100 dark:bg-purple-900/40 text-purple-600 dark:text-purple-400 leading-normal">
                        默认
                      </span>
                    )}
                  </div>
                  <div className="text-xs text-gray-400 truncate">{p.title}</div>
                </div>
              </div>
            ),
            onClick: () => handleSelectPersona(p),
          })),
          style: { maxHeight: 240, overflowY: 'auto' },
        }}
        placement="topLeft"
        trigger={[]}
      >
        <div className="flex items-start gap-3 px-4 py-3">
          <span className="text-gray-300 dark:text-gray-600 font-mono text-sm leading-6 flex-shrink-0 select-none">
            &gt;
          </span>
          <textarea
            ref={inputRef}
            value={input}
            onChange={handleInputChange}
            onKeyDown={handleKeyDown}
            placeholder={placeholder ?? '输入消息... (@ 唤起虚拟人, Enter 发送)'}
            className="flex-1 bg-transparent resize-none focus:outline-none min-h-[24px] max-h-[160px] text-sm text-gray-700 dark:text-gray-100 placeholder-gray-400 dark:placeholder-gray-500 leading-6"
            rows={1}
            disabled={disabled}
          />
        </div>
      </Dropdown>

      {notice && (
        <div className="px-4 pb-2 -mt-1 space-y-1 text-[11px] leading-relaxed">{notice}</div>
      )}

      <div className="flex items-center justify-between gap-2 px-3 py-2 border-t border-gray-100 dark:border-gray-800 bg-gray-50/70 dark:bg-gray-900/60">
        <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
          {toolbarStart}
          <TaskModeSwitch />
          <div className="inline-flex items-center gap-1 h-7 px-2 rounded-lg border border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800/70">
            <Sparkles size={11} className="text-purple-500 flex-shrink-0" />
            <Select
              value={selectedModel || undefined}
              onChange={handleModelChange}
              size="small"
              variant="borderless"
              aria-label="模型"
              popupMatchSelectWidth={false}
              className="text-[11px] min-w-[96px]"
              styles={{ popup: { root: { minWidth: 220 } } }}
              options={modelOptions.map((option) => ({
                value: option.value,
                label: option.label,
                provider: option.provider,
              }))}
              optionRender={(option) => (
                <div className="flex items-center justify-between gap-4 py-0.5">
                  <span className="text-xs">{option.data.label}</span>
                  <span className="text-[10px] text-gray-400">{option.data.provider}</span>
                </div>
              )}
              notFoundContent="没有可用模型"
            />
          </div>
        </div>
        <button
          onClick={handleSend}
          aria-label="发送"
          disabled={!input.trim() || disabled}
          className="flex-shrink-0 h-8 w-8 flex items-center justify-center rounded-lg bg-gradient-to-r from-purple-600 to-indigo-600 text-white disabled:opacity-30 disabled:cursor-not-allowed hover:shadow-md transition-all"
        >
          {disabled ? <Loader2 size={15} className="animate-spin" /> : <Send size={15} />}
        </button>
      </div>
    </div>
  );
}
