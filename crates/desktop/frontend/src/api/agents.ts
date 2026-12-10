import { rpc } from './rpc';
import type { AgentSummary } from '../types';

/** 列出当前生效的 agent 定义（内置 + 全局 + 项目）。 */
export const listAgents = () => rpc<AgentSummary[]>('agents.list_agents');
