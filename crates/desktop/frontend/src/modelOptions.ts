import type { ProviderStatus } from './types';

export interface ModelOption {
  value: string;
  label: string;
  provider: string;
  modelId: string;
}

const SEP = '::';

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

export function parseModelValue(value: string): { provider: string; modelId: string } {
  const index = value.indexOf(SEP);
  if (index < 0) return { provider: '', modelId: value };
  return { provider: value.slice(0, index), modelId: value.slice(index + SEP.length) };
}

export function toModelValue(provider: string | undefined, modelId: string): string {
  return provider ? `${provider}${SEP}${modelId}` : modelId;
}
