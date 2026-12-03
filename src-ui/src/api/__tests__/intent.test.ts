import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

import { invoke } from '@tauri-apps/api/core';
import {
  getSessionIntentState,
  importIntentDomain,
  listIntents,
  setActiveIntentDomain,
  setSessionIntentDomain,
  updateIntent,
} from '../intent';

const invokeMock = vi.mocked(invoke);

describe('intent api', () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockResolvedValue(undefined);
  });

  it('setActiveIntentDomain calls intent.set_active_intent_domain', async () => {
    await setActiveIntentDomain('domain-1');

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.set_active_intent_domain',
      params: { id: 'domain-1' },
    });
  });

  it('listIntents sends domain_id as a snake_case param', async () => {
    await listIntents('domain-1');

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.list_intents',
      params: { domain_id: 'domain-1' },
    });
  });

  it('importIntentDomain passes json and name', async () => {
    await importIntentDomain('[]', '导入领域');

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.import_intent_domain',
      params: { json: '[]', name: '导入领域' },
    });
  });

  it('updateIntent passes a sparse payload through unchanged', async () => {
    const payload = { name: '新名字' };

    await updateIntent('intent-1', payload);

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.update_intent',
      params: { id: 'intent-1', intent: payload },
    });
    expect(invokeMock.mock.calls[0][1]).toEqual({
      method: 'intent.update_intent',
      params: { id: 'intent-1', intent: payload },
    });
  });

  it('updateIntent keeps explicit nulls so the backend clears a value', async () => {
    await updateIntent('intent-1', { max_iterations: null, examples: [] });

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.update_intent',
      params: { id: 'intent-1', intent: { max_iterations: null, examples: [] } },
    });
  });

  it('getSessionIntentState calls intent.get_session_intent_state', async () => {
    invokeMock.mockResolvedValue({
      domain_id: 'domain-1',
      domain_name: '程序开发',
      mode: 'pinned',
    });

    const result = await getSessionIntentState('session-1');

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.get_session_intent_state',
      params: { session_id: 'session-1' },
    });
    expect(result).toEqual({
      domain_id: 'domain-1',
      domain_name: '程序开发',
      mode: 'pinned',
    });
  });

  it('setSessionIntentDomain sends null for the generic (unbound) mode', async () => {
    invokeMock.mockResolvedValue({
      domain_id: null,
      domain_name: null,
      mode: 'none',
    });

    const result = await setSessionIntentDomain('session-1', null);

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.set_session_intent_domain',
      params: { session_id: 'session-1', domain_id: null },
    });
    expect(result.mode).toBe('none');
  });

  it('setSessionIntentDomain sends a domain id for pinned mode', async () => {
    invokeMock.mockResolvedValue({
      domain_id: 'domain-1',
      domain_name: '程序开发',
      mode: 'pinned',
    });

    const result = await setSessionIntentDomain('session-1', 'domain-1');

    expect(invokeMock).toHaveBeenCalledWith('rpc', {
      method: 'intent.set_session_intent_domain',
      params: { session_id: 'session-1', domain_id: 'domain-1' },
    });
    expect(result.mode).toBe('pinned');
  });
});
