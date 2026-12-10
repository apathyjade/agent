import { rpc } from './rpc';
import type { AgentSummary } from '../types';

/** 列出当前生效的 agent 定义（内置 + 全局 + 项目）。 */
export const listAgents = () => rpc<AgentSummary[]>('agents.list_agents');

/** 取消某个子会话上仍在跑的子代理任务；`cancelled: false` 表示已结束。 */
export const cancelSubagent = (sessionId: string) =>
  rpc<{ cancelled: boolean }>('subagent.cancel', { session_id: sessionId });
