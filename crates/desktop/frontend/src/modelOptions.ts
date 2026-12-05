import type { ProviderStatus } from './types';

/** 会话模型选择器的选项值：`provider::model_id`，避免跨 provider 同名歧义。 */
export interface ModelOption {
  value: string;
  label: string;
  provider: string;
  modelId: string;
}

const SEP = '::';

/** 把 provider 缓存展开成扁平选项（只保留已配置的 provider）。 */
export function buildModelOptions(providers: ProviderStatus[]): ModelOption[] {
  const options: ModelOption[] = [];
  for (const provider of providers) {
    if (!provider.configured) continue;
    for (const model of provider.available_models ?? []) {
      options.push({
        value: `${provider.id}${SEP}${model.id}`,
        label: model.name || model.id,
        provider: provider.id,
        modelId: model.id,
      });
    }
  }
  return options;
}

/** 解析选项值；不含分隔符时视为旧格式，provider 留空由后端推断。 */
export function parseModelValue(value: string): { provider: string; modelId: string } {
  const index = value.indexOf(SEP);
  if (index < 0) return { provider: '', modelId: value };
  return { provider: value.slice(0, index), modelId: value.slice(index + SEP.length) };
}

/** 把会话里的 `(provider, model_id)` 还原成选项值；provider 为空时退回裸 id。 */
export function toModelValue(provider: string | undefined, modelId: string): string {
  return provider ? `${provider}${SEP}${modelId}` : modelId;
}
