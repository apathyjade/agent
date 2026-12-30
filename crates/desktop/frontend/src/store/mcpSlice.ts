import type { StateCreator } from 'zustand';
import type {
  McpConnectionInfo,
  McpEnvValue,
  McpAuditLogRecord,
  McpAuditLogFilter,
  McpTrustInfo,
  McpTemplate,
  ParsedMcpCommand,
  ConnectionStats,
  RuntimeSuggestion,
  McpMarketItem,
  McpMarketSource,
  McpTestResult,
  UpdateMcpServerRequest,
} from '../types';
import * as api from '../api/tauri';

export interface McpSlice {
  mcpConnections: McpConnectionInfo[];
  mcpLoading: boolean;
  mcpError: string | null;
  addMcpDialogOpen: boolean;
  newMcpName: string;
  newMcpCommand: string;
  newMcpArgs: string;
  mcpRuntimeSuggestion: RuntimeSuggestion | null;
  mcpRuntimeChecking: boolean;

  logViewerServerId: string | null;
  logViewerOpen: boolean;
  logEntries: string[];
  logLoading: boolean;

  mcpTrustDialogServerId: string | null;
  mcpTrustInfo: McpTrustInfo | null;
  mcpTrustLoading: boolean;
  mcpAuditLogs: McpAuditLogRecord[];
  mcpAuditLoading: boolean;
  mcpAuditError: string | null;
  mcpEnvEditorServerId: string | null;
  mcpEnvSaving: boolean;
  mcpTemplates: McpTemplate[];
  mcpTemplatesLoading: boolean;
  mcpParsedCommand: ParsedMcpCommand | null;
  mcpParseLoading: boolean;
  mcpParseError: string | null;
  mcpMarketItems: McpMarketItem[];
  mcpMarketQuery: string;
  mcpMarketSource: McpMarketSource;
  mcpMarketPage: number;
  mcpMarketTotal: number;
  mcpMarketDegraded: boolean;
  mcpMarketLoading: boolean;
  mcpMarketError: string | null;
  mcpMarketDetail: McpMarketItem | null;
  mcpMarketDetailLoading: boolean;
  mcpMarketInstalling: boolean;

  searchMcpMarket: (options?: {
    query?: string;
    source?: McpMarketSource;
    page?: number;
  }) => Promise<void>;
  setMcpMarketQuery: (query: string) => void;
  openMcpMarketDetail: (serverId: string, source?: McpMarketSource) => Promise<void>;
  closeMcpMarketDetail: () => void;
  installMcpFromMarket: (
    serverId: string,
    name: string,
    env: McpEnvValue[],
    headers?: McpEnvValue[],
  ) => Promise<boolean>;
  updateMcpServer: (
    id: string,
    request: UpdateMcpServerRequest,
  ) => Promise<McpConnectionInfo | null>;
  testMcpConnection: (id: string) => Promise<McpTestResult | null>;

  fetchMcpConnections: () => Promise<void>;
  addMcpServer: () => Promise<void>;
  fetchMcpTemplates: () => Promise<void>;
  parseMcpCommand: (input: string) => Promise<ParsedMcpCommand | null>;
  installMcpTemplate: (templateId: string, name: string, env: McpEnvValue[]) => Promise<void>;
  addMcpServerFromCommand: (input: string, name: string, env: McpEnvValue[]) => Promise<void>;
  clearMcpParsedCommand: () => void;
  removeMcpServer: (id: string) => Promise<void>;
  connectMcpServer: (id: string) => Promise<void>;
  disconnectMcpServer: (id: string) => Promise<void>;
  restartMcpServer: (id: string) => Promise<void>;
  updateToolConfig: (
    connectionId: string,
    toolName: string,
    enabled: boolean,
    confirmation: string,
  ) => Promise<void>;
  fetchConnectionStats: (id: string) => Promise<ConnectionStats | null>;
  fetchMcpLogs: (id: string) => Promise<void>;
  updateStartupPolicy: (
    id: string,
    options: {
      launchOnStartup?: boolean;
      launchOnDemand?: boolean;
      priority?: number;
      maxRetries?: number;
      healthCheckIntervalMs?: number;
    },
  ) => Promise<void>;
  openLogViewer: (serverId: string) => Promise<void>;
  closeLogViewer: () => void;
  openMcpTrustDialog: (id: string) => Promise<void>;
  closeMcpTrustDialog: () => void;
  confirmMcpTrust: (id: string, trustLevel?: number) => Promise<void>;
  revokeMcpTrust: (serverHash: string) => Promise<void>;
  fetchMcpAuditLogs: (filter: McpAuditLogFilter) => Promise<void>;
  exportMcpAuditLogs: (filter: McpAuditLogFilter, format: 'csv' | 'json') => Promise<string>;
  clearMcpAuditLogs: (olderThanDays?: number) => Promise<number>;
  openMcpEnvEditor: (id: string) => void;
  closeMcpEnvEditor: () => void;
  updateMcpEnv: (id: string, env: McpEnvValue[], remove: string[]) => Promise<McpEnvValue[] | null>;
  setNewMcpName: (name: string) => void;
  setNewMcpCommand: (cmd: string) => void;
  setNewMcpArgs: (args: string) => void;
  setAddMcpDialogOpen: (open: boolean) => void;
  clearMcpError: () => void;
  checkMcpCommandRuntime: (command: string) => Promise<void>;
}

export const createMcpSlice: StateCreator<McpSlice, [], [], McpSlice> = (set, get) => ({
  mcpConnections: [],
  mcpLoading: false,
  mcpError: null,
  addMcpDialogOpen: false,
  newMcpName: '',
  newMcpCommand: 'npx',
  newMcpArgs: '-y @anthropic/mcp-server-filesystem',
  mcpRuntimeSuggestion: null,
  mcpRuntimeChecking: false,

  logViewerServerId: null,
  logViewerOpen: false,
  logEntries: [],
  logLoading: false,

  mcpTrustDialogServerId: null,
  mcpTrustInfo: null,
  mcpTrustLoading: false,
  mcpAuditLogs: [],
  mcpAuditLoading: false,
  mcpAuditError: null,
  mcpEnvEditorServerId: null,
  mcpEnvSaving: false,
  mcpTemplates: [],
  mcpTemplatesLoading: false,
  mcpParsedCommand: null,
  mcpParseLoading: false,
  mcpParseError: null,
  mcpMarketItems: [],
  mcpMarketQuery: '',
  mcpMarketSource: 'builtin',
  mcpMarketPage: 1,
  mcpMarketTotal: 0,
  mcpMarketDegraded: false,
  mcpMarketLoading: false,
  mcpMarketError: null,
  mcpMarketDetail: null,
  mcpMarketDetailLoading: false,
  mcpMarketInstalling: false,

  searchMcpMarket: async (options) => {
    const query = options?.query ?? get().mcpMarketQuery;
    const source = options?.source ?? get().mcpMarketSource;
    const page = options?.page ?? get().mcpMarketPage;
    set({
      mcpMarketQuery: query,
      mcpMarketSource: source,
      mcpMarketPage: page,
      mcpMarketLoading: true,
      mcpMarketError: null,
    });
    try {
      const result = await api.searchMcpMarket(query, source, page, 20);
      set({
        mcpMarketItems: result.items,
        mcpMarketTotal: result.total,
        mcpMarketDegraded: result.degraded,
        mcpMarketSource: result.source as McpMarketSource,
        mcpMarketPage: result.page,
        mcpMarketLoading: false,
      });
    } catch (err) {
      set({
        mcpMarketItems: [],
        mcpMarketDegraded: false,
        mcpMarketError: String(err),
        mcpMarketLoading: false,
      });
    }
  },

  setMcpMarketQuery: (query) => set({ mcpMarketQuery: query }),

  openMcpMarketDetail: async (serverId, source) => {
    const resolvedSource = source ?? get().mcpMarketSource;
    set({ mcpMarketDetailLoading: true, mcpMarketError: null });
    try {
      const detail = await api.getMcpMarketDetail(serverId, resolvedSource);
      set({ mcpMarketDetail: detail, mcpMarketDetailLoading: false });
    } catch (err) {
      const fallback = get().mcpMarketItems.find((item) => item.id === serverId) ?? null;
      if (fallback) {
        set({ mcpMarketDetail: fallback, mcpMarketDetailLoading: false });
      } else {
        set({
          mcpMarketDetail: null,
          mcpMarketError: String(err),
          mcpMarketDetailLoading: false,
        });
      }
    }
  },

  closeMcpMarketDetail: () => set({ mcpMarketDetail: null }),

  installMcpFromMarket: async (serverId, name, env, headers = []) => {
    set({ mcpMarketInstalling: true, mcpError: null, mcpMarketError: null });
    try {
      await api.installMcpFromMarket(serverId, name.trim() || undefined, env, headers);
      await get().fetchMcpConnections();
      set({
        mcpMarketInstalling: false,
        mcpMarketDetail: null,
        addMcpDialogOpen: false,
      });
      return true;
    } catch (err) {
      set({ mcpError: String(err), mcpMarketError: String(err), mcpMarketInstalling: false });
      return false;
    }
  },

  updateMcpServer: async (id, request) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      const view = await api.updateMcpServer(id, request);
      await get().fetchMcpConnections();
      set({ mcpLoading: false });
      return view;
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
      return null;
    }
  },

  testMcpConnection: async (id) => {
    try {
      return await api.testMcpConnection(id);
    } catch (err) {
      set({ mcpError: String(err) });
      return null;
    }
  },

  fetchMcpConnections: async () => {
    set({ mcpLoading: true, mcpError: null });
    try {
      const connections = await api.listMcpConnections();
      set({ mcpConnections: connections, mcpLoading: false });
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  addMcpServer: async () => {
    const { newMcpName, newMcpCommand, newMcpArgs } = get();
    if (!newMcpName.trim() || !newMcpCommand.trim()) return;

    set({ mcpLoading: true, mcpError: null });
    try {
      const args = newMcpArgs
        .split(' ')
        .map((a) => a.trim())
        .filter((a) => a.length > 0);
      const rtSuggestion = await api.suggestRuntimeForCommand(newMcpCommand.trim());
      const rt = rtSuggestion.runtime_type ?? undefined;
      await api.addMcpServer(newMcpName.trim(), newMcpCommand.trim(), args, rt);
      await get().fetchMcpConnections();
      set({
        mcpLoading: false,
        addMcpDialogOpen: false,
        newMcpName: '',
        newMcpCommand: 'npx',
        newMcpArgs: '-y @anthropic/mcp-server-filesystem',
      });
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  fetchMcpTemplates: async () => {
    set({ mcpTemplatesLoading: true });
    try {
      const templates = await api.listMcpTemplates();
      set({ mcpTemplates: templates, mcpTemplatesLoading: false });
    } catch (err) {
      set({ mcpError: String(err), mcpTemplatesLoading: false });
    }
  },

  parseMcpCommand: async (input) => {
    if (!input.trim()) {
      set({ mcpParsedCommand: null, mcpParseError: null });
      return null;
    }
    set({ mcpParseLoading: true, mcpParseError: null });
    try {
      const parsed = await api.parseMcpCommand(input.trim());
      set({ mcpParsedCommand: parsed, mcpParseLoading: false });
      return parsed;
    } catch (err) {
      set({
        mcpParsedCommand: null,
        mcpParseError: String(err),
        mcpParseLoading: false,
      });
      return null;
    }
  },

  installMcpTemplate: async (templateId, name, env) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.installMcpTemplate(templateId, name.trim() || undefined, env);
      await get().fetchMcpConnections();
      set({
        mcpLoading: false,
        addMcpDialogOpen: false,
        mcpParsedCommand: null,
        mcpParseError: null,
      });
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  addMcpServerFromCommand: async (input, name, env) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.addMcpServerFromCommand(input.trim(), name.trim() || undefined, env);
      await get().fetchMcpConnections();
      set({
        mcpLoading: false,
        addMcpDialogOpen: false,
        mcpParsedCommand: null,
        mcpParseError: null,
      });
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  clearMcpParsedCommand: () => set({ mcpParsedCommand: null, mcpParseError: null }),

  removeMcpServer: async (id) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.removeMcpServer(id);
      await get().fetchMcpConnections();
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  connectMcpServer: async (id) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.connectMcpServer(id);
      await get().fetchMcpConnections();
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  disconnectMcpServer: async (id) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.disconnectMcpServer(id);
      await get().fetchMcpConnections();
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  restartMcpServer: async (id) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.restartMcpServer(id);
      await get().fetchMcpConnections();
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  updateToolConfig: async (connectionId, toolName, enabled, confirmation) => {
    set({ mcpLoading: true, mcpError: null });
    try {
      await api.updateMcpToolConfig(connectionId, toolName, enabled, confirmation);
      await get().fetchMcpConnections();
      set({ mcpLoading: false });
    } catch (err) {
      set({ mcpError: String(err), mcpLoading: false });
    }
  },

  fetchConnectionStats: async (id) => {
    try {
      return await api.getMcpConnectionStats(id);
    } catch (err) {
      console.error('mcpSlice error:', err);
      return null;
    }
  },

  fetchMcpLogs: async (id) => {
    set({ logLoading: true });
    try {
      const entries = await api.getMcpServerLogs(id);
      set({ logEntries: entries, logLoading: false });
    } catch (err) {
      console.error('mcpSlice error:', err);
      set({ logLoading: false });
    }
  },

  updateStartupPolicy: async (id, options) => {
    try {
      await api.updateMcpStartupPolicy(id, options);
      await get().fetchMcpConnections();
    } catch (err) {
      set({ mcpError: String(err) });
    }
  },

  openLogViewer: async (serverId) => {
    set({ logViewerServerId: serverId, logViewerOpen: true, logEntries: [] });
    await get().fetchMcpLogs(serverId);
  },

  closeLogViewer: () => {
    set({ logViewerServerId: null, logViewerOpen: false, logEntries: [] });
  },

  openMcpTrustDialog: async (id) => {
    set({
      mcpTrustDialogServerId: id,
      mcpTrustInfo: null,
      mcpTrustLoading: true,
      mcpError: null,
    });
    try {
      const info = await api.getMcpTrustInfo(id);
      set({ mcpTrustInfo: info, mcpTrustLoading: false });
    } catch (err) {
      set({ mcpError: String(err), mcpTrustLoading: false });
    }
  },

  closeMcpTrustDialog: () => {
    set({
      mcpTrustDialogServerId: null,
      mcpTrustInfo: null,
      mcpTrustLoading: false,
    });
  },

  confirmMcpTrust: async (id, trustLevel) => {
    set({ mcpTrustLoading: true, mcpError: null });
    try {
      await api.trustMcpServer(id, trustLevel ?? 1);
      await get().fetchMcpConnections();
      set({
        mcpTrustDialogServerId: null,
        mcpTrustInfo: null,
        mcpTrustLoading: false,
      });
    } catch (err) {
      set({ mcpError: String(err), mcpTrustLoading: false });
    }
  },

  revokeMcpTrust: async (serverHash) => {
    set({ mcpTrustLoading: true, mcpError: null });
    try {
      await api.revokeMcpTrust(serverHash);
      await get().fetchMcpConnections();
      set({
        mcpTrustDialogServerId: null,
        mcpTrustInfo: null,
        mcpTrustLoading: false,
      });
    } catch (err) {
      set({ mcpError: String(err), mcpTrustLoading: false });
    }
  },

  fetchMcpAuditLogs: async (filter) => {
    set({ mcpAuditLoading: true, mcpAuditError: null });
    try {
      const logs = await api.getMcpAuditLogs(filter);
      set({ mcpAuditLogs: logs, mcpAuditLoading: false });
    } catch (err) {
      set({ mcpAuditError: String(err), mcpAuditLoading: false });
    }
  },

  exportMcpAuditLogs: async (filter, format) => {
    set({ mcpAuditError: null });
    try {
      return await api.exportMcpAuditLogs(filter, format);
    } catch (err) {
      set({ mcpAuditError: String(err) });
      return '';
    }
  },

  clearMcpAuditLogs: async (olderThanDays) => {
    set({ mcpAuditError: null });
    try {
      const cleared = await api.clearMcpAuditLogs(olderThanDays);
      await get().fetchMcpAuditLogs({});
      return cleared;
    } catch (err) {
      set({ mcpAuditError: String(err) });
      return 0;
    }
  },

  openMcpEnvEditor: (id) => set({ mcpEnvEditorServerId: id }),
  closeMcpEnvEditor: () => set({ mcpEnvEditorServerId: null }),

  updateMcpEnv: async (id, env, remove) => {
    set({ mcpEnvSaving: true, mcpError: null });
    try {
      const masked = await api.updateMcpEnv(id, env, remove);
      await get().fetchMcpConnections();
      set({ mcpEnvSaving: false });
      return masked;
    } catch (err) {
      set({ mcpError: String(err), mcpEnvSaving: false });
      return null;
    }
  },

  setNewMcpName: (name) => set({ newMcpName: name }),
  setNewMcpCommand: (cmd) => {
    set({ newMcpCommand: cmd });
    get().checkMcpCommandRuntime(cmd);
  },
  setNewMcpArgs: (args) => set({ newMcpArgs: args }),
  setAddMcpDialogOpen: (open) => {
    set({ addMcpDialogOpen: open });
    if (!open) {
      set({ mcpRuntimeSuggestion: null });
    } else {
      const { newMcpCommand } = get();
      if (newMcpCommand.trim()) {
        get().checkMcpCommandRuntime(newMcpCommand);
      }
    }
  },
  clearMcpError: () => set({ mcpError: null }),

  checkMcpCommandRuntime: async (command) => {
    if (!command.trim()) {
      set({ mcpRuntimeSuggestion: null, mcpRuntimeChecking: false });
      return;
    }
    set({ mcpRuntimeChecking: true });
    try {
      const suggestion = await api.suggestRuntimeForCommand(command);
      set({ mcpRuntimeSuggestion: suggestion, mcpRuntimeChecking: false });
    } catch (err) {
      console.error('mcpSlice error:', err);
      set({ mcpRuntimeSuggestion: null, mcpRuntimeChecking: false });
    }
  },
});
