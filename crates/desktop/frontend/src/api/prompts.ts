import { rpc } from './rpc';

/** 覆盖层：全局配置目录或项目工作区。 */
export type PromptOverrideScope = 'global' | 'project';

/** 一条提示词在界面上的完整视图。 */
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

/** 列出全部生效提示词（内置 + 全局覆盖 + 项目覆盖）。 */
export const listPromptCatalog = () => rpc<PromptCatalogItem[]>('prompt.list_catalog');

/** 写入一层覆盖，返回覆盖文件路径。 */
export const savePromptOverride = (id: string, body: string, scope: PromptOverrideScope) =>
  rpc<{ path: string }>('prompt.save_override', { id, body, scope });

/** 删除单条覆盖，回落到低优先级层。 */
export const resetPromptOverride = (id: string, scope: PromptOverrideScope) =>
  rpc<{ removed: boolean }>('prompt.reset_override', { id, scope });

/** 清空一层的全部覆盖。 */
export const resetAllPromptOverrides = (scope: PromptOverrideScope) =>
  rpc<{ removed: number }>('prompt.reset_all_overrides', { scope });
