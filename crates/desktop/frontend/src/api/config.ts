import { invoke } from '@tauri-apps/api/core';
import { rpc } from './rpc';
import type {
  LifecycleConfig,
  ProviderStatus,
  ProviderSetupParams,
  ProviderModelInput,
  ModelConfig,
  ToolInfo,
  SystemPrompt,
} from '../types';

export async function setWindowPosition(x: number, y: number): Promise<void> {
  return invoke('set_window_position', { x, y });
}

// ── Provider Commands ──

export async function listProviders(): Promise<ProviderStatus[]> {
  return rpc('provider.list_providers');
}

export async function getProviderModels(
  provider: string,
): Promise<Array<{ id: string; name: string; context_window?: number }>> {
  return rpc('provider.get_provider_models', { provider });
}

/** 让 provider 重新拉取 `/models`，返回最新缓存。失败时后端保留旧缓存。 */
export async function fetchProviderModels(
  provider: string,
): Promise<Array<{ id: string; name: string; context_window?: number }>> {
  return rpc('provider.fetch_models', { provider });
}

export async function setupProvider(params: ProviderSetupParams): Promise<void> {
  return rpc('provider.setup_provider', {
    provider: params.provider,
    api_key: params.apiKey,
    base_url: params.baseUrl,
    name: params.name,
    client: params.client,
    headers: params.headers,
    models: params.models,
  });
}

export async function updateProviderConfig(params: {
  provider: string;
  apiKey?: string;
  baseUrl?: string;
  name?: string;
  client?: string;
  headers?: Record<string, string>;
  models?: ProviderModelInput[];
}): Promise<void> {
  return rpc('provider.update_provider_config', {
    provider: params.provider,
    api_key: params.apiKey,
    base_url: params.baseUrl,
    name: params.name,
    client: params.client,
    headers: params.headers,
    models: params.models,
  });
}

export async function removeProvider(provider: string): Promise<void> {
  return rpc('provider.remove_provider', { provider });
}

// ── Model Commands ──

export async function getModels(): Promise<ModelConfig[]> {
  return rpc('model.get_models');
}

export async function getDefaultModel(): Promise<{ provider: string; model_id: string } | null> {
  return rpc('model.get_default_model');
}

export async function setDefaultModel(provider: string, model: string): Promise<void> {
  return rpc('model.set_default_model', { provider, id: model });
}

export async function getAvailableModels(): Promise<
  Record<string, Array<{ id: string; name: string; context_window?: number }>>
> {
  return rpc('provider.get_available_models');
}

// ── Settings Commands ──

export async function updateSettings(key: string, value: string): Promise<void> {
  return rpc('settings.update_settings', { settings: { [key]: value } });
}

export async function getSettings(): Promise<Record<string, string>> {
  return rpc('settings.get_settings');
}

// ── Tool Commands ──

export async function listTools(): Promise<ToolInfo[]> {
  return rpc('tool.list_tools');
}

export async function toggleTool(name: string, enabled: boolean): Promise<void> {
  return rpc('tool.toggle_tool', { name, enabled });
}

export async function resetTools(): Promise<ToolInfo[]> {
  return rpc('tool.reset_tools');
}

// ── System Prompt Commands ──

export async function createSystemPrompt(
  name: string,
  content: string,
  isDefault: boolean,
): Promise<SystemPrompt> {
  return rpc('prompt.create_system_prompt', { name, content, is_default: isDefault });
}

export async function listSystemPrompts(): Promise<SystemPrompt[]> {
  return rpc('prompt.list_system_prompts');
}

export async function deleteSystemPrompt(id: string): Promise<void> {
  return rpc('prompt.delete_system_prompt', { id });
}

export async function setDefaultSystemPrompt(id: string): Promise<void> {
  return rpc('prompt.set_default_system_prompt', { id });
}

export async function getDefaultSystemPrompt(): Promise<SystemPrompt | null> {
  return rpc('prompt.get_default_system_prompt');
}

// ── Lifecycle Commands ──

export async function getLifecycleConfig(): Promise<LifecycleConfig> {
  return rpc('lifecycle.get_lifecycle_config');
}

export async function updateLifecycleConfig(config: LifecycleConfig): Promise<void> {
  return rpc('lifecycle.update_lifecycle_config', { config });
}
