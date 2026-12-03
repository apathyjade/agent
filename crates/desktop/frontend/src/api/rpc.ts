import { invoke } from '@tauri-apps/api/core';

/** 通用协议入口：转发到常驻 daemon。 */
export const rpc = <T>(method: string, params: Record<string, unknown> = {}) =>
  invoke<T>('rpc', { method, params });
