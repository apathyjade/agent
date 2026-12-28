import { invoke } from '@tauri-apps/api/core';

export const rpc = <T>(method: string, params: Record<string, unknown> = {}) =>
  invoke<T>('rpc', { method, params });
