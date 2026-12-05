import { useState } from 'react';
import { Button } from 'antd';
import { Copy } from 'lucide-react';

export function RawPayloadViewer({
  payload,
  truncated = false,
}: {
  payload: string;
  truncated?: boolean;
}) {
  const [copied, setCopied] = useState(false);
  let formatted = payload;
  try {
    formatted = JSON.stringify(JSON.parse(payload), null, 2);
  } catch {
    // 非 JSON 内容按原文呈现。
  }

  const copyPayload = async () => {
    try {
      await navigator.clipboard.writeText(payload);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div className="min-w-0">
      {truncated && (
        <div className="mb-2 rounded border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-800 dark:bg-amber-900/20 dark:text-amber-300">
          内容超过 5MB 安全上限，已截断
        </div>
      )}
      <div className="mb-2 flex items-center justify-between text-[11px] text-gray-500 dark:text-gray-400">
        <span>{new TextEncoder().encode(payload).length.toLocaleString()} 字节</span>
        <Button size="small" icon={<Copy size={12} />} onClick={() => void copyPayload()}>
          {copied ? '已复制' : '复制'}
        </Button>
      </div>
      <pre className="max-h-[60vh] overflow-auto rounded border border-gray-200 bg-gray-50 p-3 text-[11px] text-gray-700 dark:border-gray-700 dark:bg-gray-950 dark:text-gray-300">
        {formatted}
      </pre>
    </div>
  );
}
