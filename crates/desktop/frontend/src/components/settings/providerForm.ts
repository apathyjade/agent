/** 自定义提供商表单的纯辅助函数。 */

/** 校验 provider id：非空、首字符 [a-z0-9]、其余 [a-z0-9_-]、长度 ≤64。 */
export function isValidProviderId(id: string): boolean {
  return /^[a-z0-9][a-z0-9_-]{0,63}$/.test(id);
}

/** Headers 编辑行。 */
export type HeaderRow = { key: string; value: string };

/** 协议下拉选项（与后端 ClientKind 序列化名一致）。 */
export const CLIENT_KIND_OPTIONS: Array<{ value: string; label: string }> = [
  { value: 'openai-compatible', label: 'OpenAI 兼容' },
  { value: 'opencode-go', label: 'OpenCode Go' },
  { value: 'openai', label: 'OpenAI' },
  { value: 'anthropic', label: 'Anthropic' },
  { value: 'gemini', label: 'Gemini' },
  { value: 'groq', label: 'Groq' },
  { value: 'deepseek', label: 'DeepSeek' },
  { value: 'moonshot', label: 'Moonshot' },
  { value: 'ollama', label: 'Ollama' },
];

/**
 * 把 Headers 行转换为对象：key/value 去首尾空白，丢弃空 key，后写覆盖先写。
 */
export function headerRowsToMap(rows: HeaderRow[]): Record<string, string> {
  const result: Record<string, string> = {};
  for (const row of rows) {
    const key = row.key.trim();
    if (!key) continue;
    result[key] = row.value.trim();
  }
  return result;
}

/** 编辑已有 provider 时，用 header_keys 生成初始行（值留空，需用户重填）。 */
export function headerKeysToRows(keys: string[]): HeaderRow[] {
  return keys.map((key) => ({ key, value: '' }));
}
