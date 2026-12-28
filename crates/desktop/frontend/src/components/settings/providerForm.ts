export function isValidProviderId(id: string): boolean {
  return /^[a-z0-9][a-z0-9_-]{0,63}$/.test(id);
}

export type HeaderRow = { key: string; value: string };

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

export function headerRowsToMap(rows: HeaderRow[]): Record<string, string> {
  const result: Record<string, string> = {};
  for (const row of rows) {
    const key = row.key.trim();
    if (!key) continue;
    result[key] = row.value.trim();
  }
  return result;
}

export function headerKeysToRows(keys: string[]): HeaderRow[] {
  return keys.map((key) => ({ key, value: '' }));
}
