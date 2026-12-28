import type { StateCreator } from 'zustand';
import { listen } from '@tauri-apps/api/event';
import { rpc } from '../api/rpc';
import type { ClarificationOutcome, ClarificationRequest, ToolApprovalRequest } from '../types';

export interface ApprovalSlice {
  approvalQueue: ToolApprovalRequest[];
  approvalSubmitting: boolean;
  clarificationQueue: ClarificationRequest[];
  clarificationSubmitting: boolean;
  clarificationSubmitError: string | null;

  enqueueApproval: (request: ToolApprovalRequest) => void;
  removeApproval: (id: string) => void;
  respondApproval: (approved: boolean) => Promise<void>;
  initApprovalListeners: () => () => void;

  mergeClarificationRequests: (incoming: ClarificationRequest[]) => void;
  respondClarification: (outcome: ClarificationOutcome) => Promise<void>;
  clearClarificationSubmitError: () => void;
  initClarificationListeners: () => () => void;
}

let approvalListenersBound = false;
let clarificationListenersBound = false;

export const createApprovalSlice: StateCreator<ApprovalSlice, [], [], ApprovalSlice> = (
  set,
  get,
) => ({
  approvalQueue: [],
  approvalSubmitting: false,
  clarificationQueue: [],
  clarificationSubmitting: false,
  clarificationSubmitError: null,

  enqueueApproval: (request) => {
    set((state) => {
      if (state.approvalQueue.some((item) => item.id === request.id)) {
        return state;
      }
      return { approvalQueue: [...state.approvalQueue, request] };
    });
  },

  removeApproval: (id) => {
    set((state) => ({
      approvalQueue: state.approvalQueue.filter((item) => item.id !== id),
    }));
  },

  respondApproval: async (approved) => {
    const state = get();
    const current = state.approvalQueue[0];
    if (!current || state.approvalSubmitting) {
      return;
    }
    set({ approvalSubmitting: true });
    try {
      await rpc('tool.respond_tool_approval', { id: current.id, approved });
    } catch (err) {
      console.error('Failed to respond to tool approval:', err);
    } finally {
      set({ approvalSubmitting: false });
      get().removeApproval(current.id);
    }
  },

  initApprovalListeners: () => {
    if (approvalListenersBound) {
      return () => {};
    }
    approvalListenersBound = true;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen<ToolApprovalRequest>('tool_approval_request', (event) => {
      get().enqueueApproval(event.payload);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      approvalListenersBound = false;
      unlisten?.();
      unlisten = null;
    };
  },

  mergeClarificationRequests: (incoming) => {
    set((state) => {
      const seen = new Set(state.clarificationQueue.map((item) => item.id));
      const fresh = incoming.filter((item) => !seen.has(item.id));
      return fresh.length > 0
        ? { clarificationQueue: [...state.clarificationQueue, ...fresh] }
        : state;
    });
  },

  respondClarification: async (outcome) => {
    const state = get();
    const current = state.clarificationQueue[0];
    if (!current || state.clarificationSubmitting) {
      return;
    }
    set({ clarificationSubmitting: true, clarificationSubmitError: null });
    try {
      await rpc('clarification.respond', { id: current.id, outcome });
      set((prev) => ({
        clarificationSubmitting: false,
        clarificationQueue: prev.clarificationQueue.filter((item) => item.id !== current.id),
      }));
    } catch (err) {
      console.error('Failed to respond to clarification:', err);
      set({
        clarificationSubmitting: false,
        clarificationSubmitError: '提交失败，请重试。',
      });
    }
  },

  clearClarificationSubmitError: () => set({ clarificationSubmitError: null }),

  initClarificationListeners: () => {
    if (clarificationListenersBound) {
      return () => {};
    }
    clarificationListenersBound = true;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen<ClarificationRequest>('clarification_request', (event) => {
      get().mergeClarificationRequests([event.payload]);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      clarificationListenersBound = false;
      unlisten?.();
      unlisten = null;
    };
  },
});
