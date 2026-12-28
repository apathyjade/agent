import { rpc } from './rpc';
import type { AgentDetail, AgentFields, AgentSaveInput, AgentSummary } from '../types';

export const listAgents = () => rpc<AgentSummary[]>('agents.list_agents');

export const getAgent = (id: string) => rpc<AgentDetail>('agents.get_agent', { id });

export const saveAgent = (input: AgentSaveInput) => {
  const params: Record<string, unknown> = {
    source: input.source,
    id: input.id,
    mode: input.mode,
  };
  if (input.original_id !== undefined) params.original_id = input.original_id;
  if (input.fields !== undefined) params.fields = input.fields;
  if (input.raw !== undefined) params.raw = input.raw;
  return rpc<AgentDetail>('agents.save_agent', params);
};

export const deleteAgent = (source: 'global' | 'project', id: string) =>
  rpc<{ removed: boolean }>('agents.delete_agent', { source, id });

export const renderAgent = (fields: AgentFields) =>
  rpc<{ raw: string }>('agents.render_agent', { fields });

export const parseAgent = (raw: string) =>
  rpc<{ fields: AgentFields }>('agents.parse_agent', { raw });

export const cancelSubagent = (sessionId: string) =>
  rpc<{ cancelled: boolean }>('subagent.cancel', { session_id: sessionId });
