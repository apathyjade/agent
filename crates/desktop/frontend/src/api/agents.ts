import { rpc } from './rpc';
import type {
  AgentDetail,
  AgentFields,
  AgentSaveInput,
  AgentSummary,
} from '../types';

/** 列出当前生效的 agent 定义（内置 + 全局 + 项目）。 */
export const listAgents = () => rpc<AgentSummary[]>('agents.list_agents');

/** 读取单个 agent 定义的完整信息与磁盘原文。 */
export const getAgent = (id: string) => rpc<AgentDetail>('agents.get_agent', { id });

/** 保存 agent 定义（表单字段或源码原文）。 */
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

/** 删除指定来源的 agent 定义；`removed: false` 表示文件不存在。 */
export const deleteAgent = (source: 'global' | 'project', id: string) =>
  rpc<{ removed: boolean }>('agents.delete_agent', { source, id });

/** 把表单字段渲染为 Markdown 原文（无副作用）。 */
export const renderAgent = (fields: AgentFields) =>
  rpc<{ raw: string }>('agents.render_agent', { fields });

/** 把 Markdown 原文解析为表单字段（无副作用）。 */
export const parseAgent = (raw: string) =>
  rpc<{ fields: AgentFields }>('agents.parse_agent', { raw });

/** 取消某个子会话上仍在跑的子代理任务；`cancelled: false` 表示已结束。 */
export const cancelSubagent = (sessionId: string) =>
  rpc<{ cancelled: boolean }>('subagent.cancel', { session_id: sessionId });
