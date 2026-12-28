import { rpc } from './rpc';

export interface PendingClarification {
  question: string;
  round: number;
  max_rounds: number;
}

export async function getPendingClarification(
  sessionId: string,
): Promise<PendingClarification | null> {
  return rpc('clarification.get_pending', { session_id: sessionId });
}
