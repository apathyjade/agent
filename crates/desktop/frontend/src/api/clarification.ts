import { rpc } from './rpc';

/** 待回答的澄清问题。 */
export interface PendingClarification {
  question: string;
  round: number;
  max_rounds: number;
}

/** 读取会话当前待回答的澄清问题；无则返回 null。 */
export async function getPendingClarification(
  sessionId: string,
): Promise<PendingClarification | null> {
  return rpc('clarification.get_pending', { session_id: sessionId });
}
