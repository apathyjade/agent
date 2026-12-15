import type { StateCreator } from 'zustand';

export interface Toast {
  id: string;
  type: 'success' | 'error' | 'warning' | 'info';
  message: string;
}

export type AppView =
  | 'chat'
  | 'skill-manager'
  | 'mcp-manager'
  | 'tool-manager'
  | 'agents-manager'
  | 'workflows'
  | 'runtime-manager'
  | 'memory-manager'
  | 'persona-manager'
  | 'intent-manager'
  | 'settings';

export interface UISlice {
  loading: boolean;
  error: string | null;
  streamingContent: string;
  isStreaming: boolean;
  currentPhase: string | null;
  activeToolCalls: Array<{
    id: string;
    name: string;
    status: string;
    result?: string;
    arguments?: unknown;
  }>;
  darkMode: boolean;
  toasts: Toast[];
  currentView: AppView;
  activeProjectId: string | null;
  sidebarOpen: boolean;
  lastSessionMessages: Array<Record<string, unknown>> | null;

  setError: (error: string | null) => void;
  toggleDarkMode: () => void;
  setDarkMode: (dark: boolean) => void;
  addToast: (type: Toast['type'], message: string) => void;
  removeToast: (id: string) => void;
  setActiveToolCalls: (calls: UISlice['activeToolCalls']) => void;
  setStreamingContent: (content: string) => void;
  appendStreamingContent: (content: string) => void;
  setLoading: (loading: boolean) => void;
  setCurrentView: (view: AppView) => void;
  setActiveProjectId: (id: string | null) => void;
  setSidebarOpen: (open: boolean) => void;
  setSessionMessages: (messages: Array<Record<string, unknown>> | null) => void;
}

export const createUISlice: StateCreator<UISlice, [], [], UISlice> = (set, get) => ({
  loading: false,
  error: null,
  streamingContent: '',
  isStreaming: false,
  currentPhase: null,
  activeToolCalls: [],
  darkMode: localStorage.getItem('darkMode') === 'true',
  toasts: [],
  currentView: 'chat',
  activeProjectId: null,
  sidebarOpen: true,
  lastSessionMessages: null,

  setError: (error) => set({ error }),

  toggleDarkMode: () => {
    set((state) => {
      const next = !state.darkMode;
      localStorage.setItem('darkMode', String(next));
      if (next) {
        document.documentElement.classList.add('dark');
      } else {
        document.documentElement.classList.remove('dark');
      }
      return { darkMode: next };
    });
  },

  setDarkMode: (dark) => {
    localStorage.setItem('darkMode', String(dark));
    if (dark) {
      document.documentElement.classList.add('dark');
    } else {
      document.documentElement.classList.remove('dark');
    }
    set({ darkMode: dark });
  },

  addToast: (type, message) => {
    const id = Date.now().toString() + Math.random().toString(36).slice(2);
    set((state) => ({
      toasts: [...state.toasts, { id, type, message }],
    }));
    setTimeout(() => {
      get().removeToast(id);
    }, 4000);
  },

  removeToast: (id) => {
    set((state) => ({
      toasts: state.toasts.filter((t) => t.id !== id),
    }));
  },

  setActiveToolCalls: (calls) => set({ activeToolCalls: calls }),
  setStreamingContent: (content) => set({ streamingContent: content }),
  appendStreamingContent: (content) =>
    set((state) => ({ streamingContent: state.streamingContent + content })),
  setLoading: (loading) => set({ loading }),
  setCurrentView: (view) => set({ currentView: view }),
  setActiveProjectId: (id) => set({ activeProjectId: id }),
  setSidebarOpen: (open) => set({ sidebarOpen: open }),
  setSessionMessages: (messages) => set({ lastSessionMessages: messages }),
});
