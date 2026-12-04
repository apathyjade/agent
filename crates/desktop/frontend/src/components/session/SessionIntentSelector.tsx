import { useEffect, useRef, useState } from 'react';
import { Lock, Target } from 'lucide-react';
import { useStore } from '../../store';
import { listIntentDomains } from '../../api/intent';
import type { IntentDomainInfo } from '../../api/intent';

const SELECT_ID = 'session-intent-domain-select';

export function SessionIntentSelector() {
  const currentSession = useStore((s) => s.currentSession);
  const messages = useStore((s) => s.messages);
  const intentDomainId = useStore((s) => s.intentDomainId);
  const intentDomainName = useStore((s) => s.intentDomainName);
  const intentDomainMode = useStore((s) => s.intentDomainMode);
  const intentDomainFocusNonce = useStore((s) => s.intentDomainFocusNonce);
  const setSessionIntentDomain = useStore((s) => s.setSessionIntentDomain);
  const [domains, setDomains] = useState<IntentDomainInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const selectRef = useRef<HTMLSelectElement>(null);

  useEffect(() => {
    if (!currentSession) return;
    let cancelled = false;
    setLoading(true);
    listIntentDomains()
      .then((list) => {
        if (!cancelled) setDomains(list);
      })
      .catch((err) => {
        console.error('Failed to load intent domains:', err);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [currentSession]);

  // 首条消息前领域必选：ChatInput 拦截发送后请求聚焦，这里聚焦并展开下拉。
  const locked = messages.length > 0;
  useEffect(() => {
    if (locked || !currentSession) return;
    selectRef.current?.focus();
  }, [intentDomainFocusNonce, locked, currentSession]);

  if (!currentSession) return null;

  // 首条消息后领域锁定为只读：不再提供修改入口，也不再提供「通用 / none」选项。
  if (locked) {
    return (
      <div className="flex items-center gap-1.5">
        <Lock size={12} className="text-gray-400 flex-shrink-0" aria-label="领域已锁定" />
        <span className="text-[11px] px-2 py-0.5 bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400 rounded-md border border-purple-100 dark:border-purple-800 max-w-[140px] truncate">
          {intentDomainName ?? '未绑定'}
        </span>
      </div>
    );
  }

  const value = intentDomainMode === 'pinned' && intentDomainId ? intentDomainId : '';

  const handleChange = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const domainId = e.target.value;
    if (!domainId) return;
    void setSessionIntentDomain(currentSession.id, domainId);
  };

  return (
    <div className="flex items-center gap-1.5">
      <Target size={12} className="text-purple-500 flex-shrink-0" />
      <select
        ref={selectRef}
        id={SELECT_ID}
        value={value}
        onChange={handleChange}
        disabled={loading}
        aria-label="会话领域"
        className="text-[11px] px-2 py-0.5 bg-purple-50 dark:bg-purple-900/30 text-purple-600 dark:text-purple-400 rounded-md border border-purple-100 dark:border-purple-800 focus:outline-none focus:ring-1 focus:ring-purple-500 disabled:opacity-50 cursor-pointer max-w-[140px] truncate"
      >
        <option value="" disabled>
          请选择领域
        </option>
        {domains.map((domain) => (
          <option key={domain.id} value={domain.id}>
            {domain.name}
          </option>
        ))}
      </select>
    </div>
  );
}
