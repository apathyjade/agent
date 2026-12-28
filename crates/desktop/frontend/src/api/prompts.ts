import { rpc } from './rpc';

export type PromptOverrideScope = 'global' | 'project';

export interface PromptCatalogItem {
  id: string;
  title: string;
  category: string;
  description: string;
  source: 'builtin' | 'global' | 'project';
  path?: string;
  body: string;
  invalid: boolean;
}

export const listPromptCatalog = () => rpc<PromptCatalogItem[]>('prompt.list_catalog');

export const savePromptOverride = (id: string, body: string, scope: PromptOverrideScope) =>
  rpc<{ path: string }>('prompt.save_override', { id, body, scope });

export const resetPromptOverride = (id: string, scope: PromptOverrideScope) =>
  rpc<{ removed: boolean }>('prompt.reset_override', { id, scope });

export const resetAllPromptOverrides = (scope: PromptOverrideScope) =>
  rpc<{ removed: number }>('prompt.reset_all_overrides', { scope });
